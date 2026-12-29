//! 支持 USB+BLE、纯 USB 与纯 BLE（iOS / 无线模式）三拓扑的能力探测实现。

use std::time::Duration;

use mm3a_protocol::constants::HID_SNAPSHOT_PAGE_STATUS;
use mm3a_protocol::{DeviceCapabilities, FirmwareTrack, HidCommand, ProtocolError, gaia, hid};
use mm3a_transport::{BleTransport, HidTransport};

use crate::error::CoreError;
use crate::session::{ControllerTiming, ble_gaia_exchange_locked, hid_exchange_locked};

/// 通过 USB HID 探测 MM3A 固件轨道（`Stock125` / `V2Lite` / `V2Full` / `V2Debug`）。
///
/// 若遇到 `WebHID` 串包（`CoreError::HidCommandCollision`）或物理身份校验失败，立即透传报错，
/// 绝不以 `if let Ok` 静默吞错降级。
pub(crate) async fn probe_via_usb(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<DeviceCapabilities, CoreError> {
    let fw_req = hid::encode_hid_read(HidCommand::FirmwareVersion, &[])?;
    let fw_version = match hid_exchange_locked(hid, &fw_req, timing.hid_read_timeout_ms).await? {
        Some(buf) => hid::decode_firmware_version_response(&buf)?,
        None => "unknown".to_owned(),
    };

    if timing.query_gap_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
    }

    // 1. 优先探测 HID 0x26 原子快照（可精确区分 V2Lite / V2Full / V2Debug）。
    let snap_req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_STATUS)?;
    if let Some(snap_buf) = hid_exchange_locked(hid, &snap_req, timing.hid_read_timeout_ms).await? {
        match hid::decode_status_snapshot_response(&snap_buf, &fw_version) {
            Ok(snapshot) => return Ok(DeviceCapabilities::for_track(snapshot.track)),
            Err(ProtocolError::HidResponseMismatch {
                expected_cmd,
                actual_cmd,
                ..
            }) if expected_cmd == actual_cmd => {}
            Err(err) => return Err(CoreError::Protocol(err)),
        }
    }

    if timing.query_gap_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
    }

    // 2. 其次探测 HID 0x39 AUTO_SLEEP（兼容 Hub Gu() 的 v2-full 信号）。
    let sleep_req = hid::encode_hid_read(HidCommand::AutoSleep, &[])?;
    if let Some(sleep_buf) =
        hid_exchange_locked(hid, &sleep_req, timing.hid_read_timeout_ms).await?
    {
        match hid::decode_auto_sleep_response(&sleep_buf) {
            Ok(_) => return Ok(DeviceCapabilities::for_track(FirmwareTrack::V2Full)),
            Err(ProtocolError::HidResponseMismatch {
                expected_cmd,
                actual_cmd,
                ..
            }) if expected_cmd == actual_cmd => {}
            Err(err) => return Err(CoreError::Protocol(err)),
        }
    }

    if timing.query_gap_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
    }

    // 3. 最后探测 HID 0x30 LR_REVERSE 是否修复为 LEN==1（原厂 1.2.5 返回 LEN==0）。
    let lr_req = hid::encode_hid_read(HidCommand::LrReverse, &[])?;
    if let Some(lr_buf) = hid_exchange_locked(hid, &lr_req, timing.hid_read_timeout_ms).await? {
        match hid::decode_lr_reverse_v2_response(&lr_buf) {
            Ok(_) => return Ok(DeviceCapabilities::for_track(FirmwareTrack::V2Lite)),
            Err(ProtocolError::HidResponseMismatch {
                expected_cmd,
                actual_cmd,
                expected_len: 1,
                actual_len: 0,
                ..
            }) if expected_cmd == actual_cmd => {}
            Err(err) => return Err(CoreError::Protocol(err)),
        }
    }

    Ok(DeviceCapabilities::for_track(FirmwareTrack::Stock125))
}

/// 纯 BLE 通道能力探测（面向 iOS 及蓝牙无线模式）：
/// 依次校验 `F0 CORE`（型号必须为 `"MOONDROP MM3A"` 与版本）、探测 `F31`（`V2Full`/`V2Debug`）、
/// `F23`（`V2Lite`）与 `F30`（`Stock125`）。
pub(crate) async fn probe_via_ble(
    ble: &dyn BleTransport,
    timing: ControllerTiming,
) -> Result<DeviceCapabilities, CoreError> {
    let timeout_ms = timing.hid_read_timeout_ms;

    // 1. F0 CORE 型号与固件版本核验。
    let name_req = gaia::f0_get_device_name();
    let name_rsp = ble_gaia_exchange_locked(ble, &name_req, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F0 CORE 设备型号查询",
            timeout_ms,
        })?;
    let model_name = gaia::decode_f0_device_name_response(&name_rsp)?;
    if model_name != "MOONDROP MM3A" {
        return Err(CoreError::Protocol(ProtocolError::InvalidParameter {
            field: "gaia_f0_device_name",
            reason: format!("期望 `MOONDROP MM3A`，实际为 `{model_name}`"),
        }));
    }

    let ver_req = gaia::f0_get_firmware_version();
    let fw_version = match ble_gaia_exchange_locked(ble, &ver_req, timeout_ms).await? {
        Some(rsp) => gaia::decode_f0_firmware_version_response(&rsp)?,
        None => "unknown".to_owned(),
    };

    // 2. 探测 F31 op 0x07 紧凑快照（可精确区分 V2Full / V2Debug）。
    let snap_req = gaia::f31_get_compact_snapshot();
    if let Some(snap_rsp) = ble_gaia_exchange_locked(ble, &snap_req, timeout_ms).await?
        && let Ok(snapshot) = gaia::decode_f31_compact_snapshot_response(&snap_rsp, &fw_version)
    {
        return Ok(DeviceCapabilities::for_track(snapshot.track));
    }

    // 3. 备选探测 F31 op 0x01 自动休眠。
    let sleep_req = gaia::f31_get_auto_sleep();
    if let Some(sleep_rsp) = ble_gaia_exchange_locked(ble, &sleep_req, timeout_ms).await?
        && gaia::decode_f31_auto_sleep_response(&sleep_rsp).is_ok()
    {
        return Ok(DeviceCapabilities::for_track(FirmwareTrack::V2Full));
    }

    // 4. 探测 F23 输入源直切（v2-lite 决定性特征）。
    let src_req = gaia::f23_get_input_source();
    if let Some(src_rsp) = ble_gaia_exchange_locked(ble, &src_req, timeout_ms).await? {
        match gaia::decode_f23_input_source_response(&src_rsp) {
            Ok(_) | Err(ProtocolError::GaiaOperationInProgress { .. }) => {
                return Ok(DeviceCapabilities::for_track(FirmwareTrack::V2Lite));
            }
            Err(_) => {}
        }
    }

    // 5. 验证原厂 F30 存在性，归类为 Stock125。
    let lr_req = gaia::f30_get_lr_reverse();
    let lr_rsp = ble_gaia_exchange_locked(ble, &lr_req, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F30 探测",
            timeout_ms,
        })?;
    let _ = gaia::decode_f30_lr_reverse_response(&lr_rsp)?;
    Ok(DeviceCapabilities::for_track(FirmwareTrack::Stock125))
}
