//! 支持 USB+BLE、纯 USB 与纯 BLE（iOS / 无线模式）三拓扑的能力探测实现。

use std::time::Duration;

use mm3a_protocol::constants::{
    HID_CAP_PEQ_18BAND, HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU, PEQ_BAND_COUNT,
    PEQ_BAND_COUNT_MAX,
};
use mm3a_protocol::{DeviceCapabilities, FirmwareTrack, HidCommand, ProtocolError, gaia, hid};
use mm3a_transport::{BleTransport, HidTransport};

use crate::error::CoreError;
use crate::session::{
    ControllerTiming, DEFAULT_HID_READ_TIMEOUT_MS, ble_gaia_exchange_locked, hid_exchange_locked,
};

/// 真实 BLE 链路上对必然有回包的只读 GAIA 指令（`F0 CORE`、`F30`）放宽的最小读超时（ms）。
///
/// 在 `CoreBluetooth` / A2DP 并发场景下，单次 `1101` 写入后的 `1102` 通知偶尔会跨越 250 ms；
/// 离线单测使用 `ControllerTiming::fast_for_tests()`（50 ms < 250 ms）时原样保留以维持测试零延迟。
const BLE_MANDATORY_GAIA_READ_TIMEOUT_MS: u64 = 500;

/// 能力探测结构化结果（同时保留探测过程中实测读取到的设备型号与固件版本）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProbeOutcome {
    pub capabilities: DeviceCapabilities,
    pub model_name: Option<String>,
    pub firmware_version: Option<String>,
}

/// 计算 BLE 必回包只读查询超时：生产时序（`>= 250 ms`）下至少保证 `500 ms`，单测快时序原样保留。
pub(crate) const fn ble_mandatory_read_timeout_ms(base_timeout_ms: u64) -> u64 {
    if base_timeout_ms >= DEFAULT_HID_READ_TIMEOUT_MS
        && base_timeout_ms < BLE_MANDATORY_GAIA_READ_TIMEOUT_MS
    {
        BLE_MANDATORY_GAIA_READ_TIMEOUT_MS
    } else {
        base_timeout_ms
    }
}

/// 通过 USB HID 探测 MM3A 固件轨道（`Stock125` / `V2Lite` / `V2Full` / `V2Debug`）。
///
/// 若遇到 `WebHID` 串包（`CoreError::HidCommandCollision`）或物理身份校验失败，立即透传报错，
/// 绝不以 `if let Ok` 静默吞错降级。
#[allow(clippy::too_many_lines)]
pub(crate) async fn probe_via_usb(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<ProbeOutcome, CoreError> {
    let fw_req = hid::encode_hid_read(HidCommand::FirmwareVersion, &[])?;
    let fw_version = match hid_exchange_locked(hid, &fw_req, timing.hid_read_timeout_ms).await? {
        Some(buf) => hid::decode_firmware_version_response(&buf)?,
        None => "unknown".to_owned(),
    };
    let probed_fw = (fw_version != "unknown").then(|| fw_version.clone());
    let model_name = hid.identity().and_then(|id| id.advertised_name.clone());

    if timing.query_gap_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
    }

    // 1. 优先探测 HID 0x26 原子快照（可精确区分 V2Lite / V2Full / V2Debug）。
    let snap_req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_STATUS)?;
    if let Some(snap_buf) = hid_exchange_locked(hid, &snap_req, timing.hid_read_timeout_ms).await? {
        match hid::decode_status_snapshot_response(&snap_buf, &fw_version) {
            Ok(snapshot) => {
                let mut capabilities = DeviceCapabilities::for_track(snapshot.track);
                if matches!(
                    snapshot.track,
                    FirmwareTrack::V2Full | FirmwareTrack::V2Debug
                ) {
                    if timing.query_gap_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
                    }
                    let vu_req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_VU)?;
                    let verified_18band = match hid_exchange_locked(
                        hid,
                        &vu_req,
                        timing.hid_read_timeout_ms,
                    )
                    .await?
                    {
                        Some(vu_buf) => match hid::decode_vu_telemetry_response(&vu_buf) {
                            Ok(vu) => {
                                #[allow(clippy::cast_possible_truncation)]
                                let max_expected = PEQ_BAND_COUNT_MAX as u8;
                                vu.max_peq_bands == Some(max_expected)
                                    && (vu.ext_cap_bits.unwrap_or(0) & HID_CAP_PEQ_18BAND) != 0
                            }
                            Err(ProtocolError::HidResponseMismatch {
                                expected_cmd,
                                actual_cmd,
                                ..
                            }) if expected_cmd == actual_cmd => false,
                            Err(err) => return Err(CoreError::Protocol(err)),
                        },
                        None => false,
                    };
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        capabilities.max_peq_bands = if verified_18band {
                            PEQ_BAND_COUNT_MAX as u8
                        } else {
                            PEQ_BAND_COUNT as u8
                        };
                    }
                }
                return Ok(ProbeOutcome {
                    capabilities,
                    model_name,
                    firmware_version: probed_fw,
                });
            }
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

    // 2. 其次探测 HID 0x39 AUTO_SLEEP（兼容 Hub Gu() 的 v2-full 信号；无 0x26 page=1 核验时保守按 8 段）。
    let sleep_req = hid::encode_hid_read(HidCommand::AutoSleep, &[])?;
    if let Some(sleep_buf) =
        hid_exchange_locked(hid, &sleep_req, timing.hid_read_timeout_ms).await?
    {
        match hid::decode_auto_sleep_response(&sleep_buf) {
            Ok(_) => {
                let mut capabilities = DeviceCapabilities::for_track(FirmwareTrack::V2Full);
                #[allow(clippy::cast_possible_truncation)]
                {
                    capabilities.max_peq_bands = PEQ_BAND_COUNT as u8;
                }
                return Ok(ProbeOutcome {
                    capabilities,
                    model_name,
                    firmware_version: probed_fw,
                });
            }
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
            Ok(_) => {
                return Ok(ProbeOutcome {
                    capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Lite),
                    model_name,
                    firmware_version: probed_fw,
                });
            }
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

    Ok(ProbeOutcome {
        capabilities: DeviceCapabilities::for_track(FirmwareTrack::Stock125),
        model_name,
        firmware_version: probed_fw,
    })
}

/// 纯 BLE 通道能力探测（面向 iOS 及蓝牙无线模式）：
/// 依次校验 `F0 CORE`（型号必须为 `"MOONDROP MM3A"` 与版本）、探测 `F31`（`V2Full`/`V2Debug`）、
/// `F23`（`V2Lite`）与 `F30`（`Stock125`）。
pub(crate) async fn probe_via_ble(
    ble: &dyn BleTransport,
    timing: ControllerTiming,
) -> Result<ProbeOutcome, CoreError> {
    let probe_timeout_ms = timing.hid_read_timeout_ms;
    let mandatory_timeout_ms = ble_mandatory_read_timeout_ms(probe_timeout_ms);

    // 1. F0 CORE 型号与固件版本核验。
    let name_req = gaia::f0_get_device_name();
    let name_rsp = ble_gaia_exchange_locked(ble, &name_req, mandatory_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F0 CORE 设备型号查询",
            timeout_ms: mandatory_timeout_ms,
        })?;
    let model_name = gaia::decode_f0_device_name_response(&name_rsp)?;
    if model_name != "MOONDROP MM3A" {
        return Err(CoreError::Protocol(ProtocolError::InvalidParameter {
            field: "gaia_f0_device_name",
            reason: format!("期望 `MOONDROP MM3A`，实际为 `{model_name}`"),
        }));
    }

    let ver_req = gaia::f0_get_firmware_version();
    let fw_version = match ble_gaia_exchange_locked(ble, &ver_req, mandatory_timeout_ms).await? {
        Some(rsp) => gaia::decode_f0_firmware_version_response(&rsp)?,
        None => "unknown".to_owned(),
    };
    let probed_fw = (fw_version != "unknown").then(|| fw_version.clone());

    // 2. 探测 F31 op 0x07 紧凑快照（可精确区分 V2Full / V2Debug 与 bit4 18 段 PEQ 能力）；原厂 1.2.5 对未知 F31 静默不回包。
    let snap_req = gaia::f31_get_compact_snapshot();
    if let Some(snap_rsp) = ble_gaia_exchange_locked(ble, &snap_req, probe_timeout_ms).await?
        && let Ok(snapshot) = gaia::decode_f31_compact_snapshot_response(&snap_rsp, &fw_version)
    {
        let mut capabilities = DeviceCapabilities::for_track(snapshot.track);
        if let Some(max_bands) = snapshot.max_peq_bands {
            capabilities.max_peq_bands = max_bands;
        }
        return Ok(ProbeOutcome {
            capabilities,
            model_name: Some(model_name),
            firmware_version: probed_fw,
        });
    }

    // 3. 备选探测 F31 op 0x01 自动休眠（无 op 0x07 能力位时保守按 8 段）。
    let sleep_req = gaia::f31_get_auto_sleep();
    if let Some(sleep_rsp) = ble_gaia_exchange_locked(ble, &sleep_req, probe_timeout_ms).await?
        && gaia::decode_f31_auto_sleep_response(&sleep_rsp).is_ok()
    {
        let mut capabilities = DeviceCapabilities::for_track(FirmwareTrack::V2Full);
        #[allow(clippy::cast_possible_truncation)]
        {
            capabilities.max_peq_bands = PEQ_BAND_COUNT as u8;
        }
        return Ok(ProbeOutcome {
            capabilities,
            model_name: Some(model_name),
            firmware_version: probed_fw,
        });
    }

    // 4. 探测 F23 输入源直切（v2-lite 决定性特征）；原厂 1.2.5 对未知 F23 静默不回包。
    let src_req = gaia::f23_get_input_source();
    if let Some(src_rsp) = ble_gaia_exchange_locked(ble, &src_req, probe_timeout_ms).await? {
        match gaia::decode_f23_input_source_response(&src_rsp) {
            Ok(_) | Err(ProtocolError::GaiaOperationInProgress { .. }) => {
                return Ok(ProbeOutcome {
                    capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Lite),
                    model_name: Some(model_name),
                    firmware_version: probed_fw,
                });
            }
            Err(_) => {}
        }
    }

    // 5. 验证原厂 F30 存在性，归类为 Stock125。
    let lr_req = gaia::f30_get_lr_reverse();
    let lr_rsp = ble_gaia_exchange_locked(ble, &lr_req, mandatory_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F30 探测",
            timeout_ms: mandatory_timeout_ms,
        })?;
    let _ = gaia::decode_f30_lr_reverse_response(&lr_rsp)?;
    Ok(ProbeOutcome {
        capabilities: DeviceCapabilities::for_track(FirmwareTrack::Stock125),
        model_name: Some(model_name),
        firmware_version: probed_fw,
    })
}
