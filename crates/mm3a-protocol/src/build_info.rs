//! 自定义固件构建修订信息（`FirmwareBuildInfo`）双通道编解码器。
//!
//! 统一封装 `BLE/SPP GAIA F23 op 0x03`（`GET_BUILD_INFO`）与 `USB HID 0x26 page=1` 尾部
//! `p[14..17]` 的构建修订号解码与 `v2_profile_id -> FirmwareTrack` 映射，避免跨通道逻辑分叉。

use crate::constants::{
    GAIA_F23_BUILD_INFO_RSP_LEN, HID_OP_READ, HID_SNAPSHOT_PAGE_VU, HID_SNAPSHOT_PAYLOAD_LEN,
    V2_COMPAT_FLAG_DEBUG_AGENT, V2_COMPAT_FLAG_FINE_VOL_100, V2_COMPAT_FLAG_PEQ_18BAND,
    V2_PROFILE_ID_DEBUG, V2_PROFILE_ID_FULL, V2_PROFILE_ID_LITE, V2_SNAPSHOT_PAGE1_MAGIC,
};
use crate::error::ProtocolError;
use crate::gaia::{GaiaFeature, GaiaPdu, check_f23_error_and_header, fixed_request, gaia_ops};
use crate::hid::{HidCommand, decode_hid_response_strict};
use crate::types::{FirmwareBuildInfo, FirmwareTrack};

/// 将固件线协议 `v2_profile_id`（`1 = lite`、`2 = full`、`3 = debug`）映射为 [`FirmwareTrack`]。
pub(crate) fn decode_v2_profile_track(profile_id: u8) -> Result<FirmwareTrack, ProtocolError> {
    match profile_id {
        V2_PROFILE_ID_LITE => Ok(FirmwareTrack::V2Lite),
        V2_PROFILE_ID_FULL => Ok(FirmwareTrack::V2Full),
        V2_PROFILE_ID_DEBUG => Ok(FirmwareTrack::V2Debug),
        other => Err(ProtocolError::InvalidEnumValue {
            kind: "v2_profile_id",
            value: other,
        }),
    }
}

/// 编码 `BLE/SPP GAIA F23 op 0x03`（`GET_BUILD_INFO`，`00 1D 2E 03`，4 B）只读固件构建信息查询请求。
pub fn f23_get_build_info() -> Vec<u8> {
    fixed_request(GaiaFeature::AudioResource, gaia_ops::F23_GET_BUILD_INFO)
}

/// 解码 `BLE/SPP GAIA F23 op 0x03`（`GET_BUILD_INFO`）4 字节响应：
/// `[profile_id(1=lite,2=full,3=debug), build_rev_lo, build_rev_hi, compat_flags]`。
pub fn decode_f23_build_info_response(bytes: &[u8]) -> Result<FirmwareBuildInfo, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_f23_error_and_header(&pdu)?;
    if pdu.op != gaia_ops::F23_GET_BUILD_INFO {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!("非预期的 F23 GET_BUILD_INFO 操作码 0x{:02X}", pdu.op),
        });
    }
    if pdu.payload.len() != GAIA_F23_BUILD_INFO_RSP_LEN {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "F23 GET_BUILD_INFO 响应载荷长度非法（期望 {GAIA_F23_BUILD_INFO_RSP_LEN} 字节，实际 {} 字节）",
                pdu.payload.len()
            ),
        });
    }
    let track = decode_v2_profile_track(pdu.payload[0])?;
    let build_revision = u16::from_le_bytes([pdu.payload[1], pdu.payload[2]]);
    if build_revision == 0 {
        return Err(ProtocolError::InvalidParameter {
            field: "build_revision",
            reason: "F23 GET_BUILD_INFO 返回了非法的 build_revision=0".to_owned(),
        });
    }
    Ok(FirmwareBuildInfo {
        track,
        build_revision,
        compat_flags: pdu.payload[3],
    })
}

/// 从 `HID 0x26 page=1`（`LEN = 24`）响应尾部 `p[14..17]` 解码自定义固件构建修订信息。
///
/// - 旧版 `v2` 固件将 `p[14..24]` 留零时返回 `Ok(None)`（向后兼容，不报错）；
/// - `p[14..16]`（`build_revision: u16 LE`）非零时解析 `p[16]`（`v2_profile_id: 1/2/3`）并结合
///   `p[12]` 能力位返回 `Ok(Some(FirmwareBuildInfo))`。
pub fn decode_hid26_p1_build_info(buf: &[u8]) -> Result<Option<FirmwareBuildInfo>, ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::StatusSnapshot,
        HID_SNAPSHOT_PAYLOAD_LEN,
    )?;
    let p = rsp.payload();
    if p[0] != V2_SNAPSHOT_PAGE1_MAGIC || p[1] != HID_SNAPSHOT_PAGE_VU {
        return Err(ProtocolError::InvalidParameter {
            field: "vu_telemetry_header",
            reason: format!(
                "期望 [0x{V2_SNAPSHOT_PAGE1_MAGIC:02X}, 0x{HID_SNAPSHOT_PAGE_VU:02X}]，实际为 [0x{:02X}, 0x{:02X}]",
                p[0], p[1]
            ),
        });
    }
    let build_revision = u16::from_le_bytes([p[14], p[15]]);
    if build_revision == 0 {
        if p[16] != 0 {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_profile_id",
                reason: format!(
                    "HID 0x26 page=1 build_revision=0 时 p[16] 必须为 0，实际为 0x{:02X}",
                    p[16]
                ),
            });
        }
        return Ok(None);
    }
    let track = decode_v2_profile_track(p[16])?;
    let mut compat_flags = p[12] & (V2_COMPAT_FLAG_PEQ_18BAND | V2_COMPAT_FLAG_FINE_VOL_100);
    if track == FirmwareTrack::V2Debug {
        compat_flags |= V2_COMPAT_FLAG_DEBUG_AGENT;
    }
    Ok(Some(FirmwareBuildInfo {
        track,
        build_revision,
        compat_flags,
    }))
}
