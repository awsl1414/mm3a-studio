//! 支持 USB+BLE、纯 USB 与纯 BLE（iOS / 无线模式）三拓扑的能力探测实现。

use std::time::Duration;

use mm3a_protocol::constants::{
    HID_CAP_PEQ_18BAND, HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU, PEQ_BAND_COUNT,
    PEQ_BAND_COUNT_MAX,
};
use mm3a_protocol::{
    DeviceCapabilities, DeviceSnapshot, FirmwareTrack, HidCommand, InputSource, ProtocolError,
    gaia, hid,
};
use mm3a_transport::{BleTransport, HidTransport, TransportError};
use tokio::time::Instant;

use crate::error::{CoreError, TransportChannel};
use crate::session::{
    ControllerTiming, DEFAULT_HID_READ_TIMEOUT_MS, ble_gaia_exchange_locked, hid_exchange_locked,
};

/// 真实 BLE 链路上对 GAIA 只读探针与必回包指令放宽的最小读超时（ms）。
///
/// 实机反汇编实证：切源黑洞叠加 `CoreBluetooth`/A2DP 并发时，响应延迟常跨越 500 ms；
/// 提升至 `1,000 ms` 防止单次抖动导致 `probe_via_ble` 误将 `V2Full` 静默降级为 `V2Lite`。
/// 离线单测使用 `ControllerTiming::fast_for_tests()`（50 ms < 250 ms）时原样保留以维持测试零延迟。
const BLE_MANDATORY_GAIA_READ_TIMEOUT_MS: u64 = 1_000;
/// `probe_via_ble` 中 `F31 op 0x07` 首次超时抖动时的短退避复探等待时长（ms）。
const BLE_F31_PROBE_RETRY_BACKOFF_MS: u64 = 250;

/// 能力探测阶段顺带获取的初始快照一次性缓存有效期（ms）。
pub(crate) const PROBED_SNAPSHOT_FRESHNESS_MS: u64 = 1_500;

/// 能力探测阶段顺带解码的一次性快照缓存（USB 场景同步附带 `0x26 page=1` 初始 VU 遥测），
/// 避免启动紧接探测后的重复硬件往返。
#[derive(Debug, Clone)]
pub(crate) struct ProbedSnapshotCache {
    pub generation: u64,
    pub snapshot: DeviceSnapshot,
    pub probed_at: Instant,
    /// `true` 表示来源于 BLE `F31 op 0x07` 紧凑快照，消费时仍需补齐 `op 0x01`/`op 0x08` 静态配置。
    pub from_ble_compact: bool,
}

impl ProbedSnapshotCache {
    pub fn is_fresh(&self, generation: u64, expected_track: FirmwareTrack) -> bool {
        self.generation == generation
            && self.snapshot.track == expected_track
            && self.probed_at.elapsed() <= Duration::from_millis(PROBED_SNAPSHOT_FRESHNESS_MS)
    }
}

/// 能力探测结构化结果（同时保留探测过程中实测读取到的设备型号、固件版本与初始快照）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProbeOutcome {
    pub capabilities: DeviceCapabilities,
    pub model_name: Option<String>,
    pub firmware_version: Option<String>,
    pub initial_snapshot: Option<DeviceSnapshot>,
    pub initial_snapshot_from_ble_compact: bool,
}

/// 计算 BLE 必回包只读查询超时：生产时序（`>= 250 ms`）下至少保证 `1,000 ms`，单测快时序原样保留。
pub(crate) const fn ble_mandatory_read_timeout_ms(base_timeout_ms: u64) -> u64 {
    if base_timeout_ms >= DEFAULT_HID_READ_TIMEOUT_MS
        && base_timeout_ms < BLE_MANDATORY_GAIA_READ_TIMEOUT_MS
    {
        BLE_MANDATORY_GAIA_READ_TIMEOUT_MS
    } else {
        base_timeout_ms
    }
}

const fn ble_f31_probe_retry_delay_ms(timing: ControllerTiming) -> u64 {
    if timing.query_gap_ms == 0 {
        0
    } else {
        BLE_F31_PROBE_RETRY_BACKOFF_MS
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
    let mut any_hid_response = false;
    let fw_req = hid::encode_hid_read(HidCommand::FirmwareVersion, &[])?;
    let fw_version = match hid_exchange_locked(hid, &fw_req, timing.hid_read_timeout_ms).await? {
        Some(buf) => {
            any_hid_response = true;
            hid::decode_firmware_version_response(&buf)?
        }
        None => "unknown".to_owned(),
    };
    let probed_fw = (fw_version != "unknown").then(|| fw_version.clone());
    let model_name = hid.identity().and_then(|id| id.advertised_name.clone());
    tracing::debug!(fw_version = %fw_version, "开始 USB HID 固件轨道探测");

    if timing.query_gap_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
    }

    // 1. 优先探测 HID 0x26 原子快照（可精确区分 V2Lite / V2Full / V2Debug）。
    let snap_req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_STATUS)?;
    if let Some(snap_buf) = hid_exchange_locked(hid, &snap_req, timing.hid_read_timeout_ms).await? {
        any_hid_response = true;
        match hid::decode_status_snapshot_response(&snap_buf, &fw_version) {
            Ok(mut snapshot) => {
                let mut capabilities = DeviceCapabilities::for_track(snapshot.track);
                let mut initial_vu = None;
                if matches!(
                    snapshot.track,
                    FirmwareTrack::V2Full | FirmwareTrack::V2Debug
                ) {
                    if timing.query_gap_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
                    }
                    let vu_req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_VU)?;
                    let (verified_18band, probed_vol_max, probed_build_rev) =
                        match hid_exchange_locked(hid, &vu_req, timing.hid_read_timeout_ms).await? {
                            Some(vu_buf) => match hid::decode_vu_telemetry_response(&vu_buf) {
                                Ok(vu) => {
                                    #[allow(clippy::cast_possible_truncation)]
                                    let max_expected = PEQ_BAND_COUNT_MAX as u8;
                                    let has_18band = vu.max_peq_bands == Some(max_expected)
                                        && (vu.ext_cap_bits.unwrap_or(0) & HID_CAP_PEQ_18BAND) != 0;
                                    let max_vol = vu.reported_master_vol_max();
                                    // 0 额外 RTT：直接从已读取的 HID 0x26 page=1 帧尾部解码构建修订号。
                                    let build_rev = match hid::decode_hid26_p1_build_info(&vu_buf) {
                                        Ok(Some(info)) => Some(info.build_revision),
                                        Ok(None) | Err(_) => Some(0),
                                    };
                                    initial_vu = Some(vu);
                                    (has_18band, max_vol, build_rev)
                                }
                                Err(ProtocolError::HidResponseMismatch {
                                    expected_cmd,
                                    actual_cmd,
                                    ..
                                }) if expected_cmd == actual_cmd => (false, None, Some(0)),
                                Err(err) => return Err(CoreError::Protocol(err)),
                            },
                            None => (false, None, Some(0)),
                        };
                    capabilities.firmware_build_rev = probed_build_rev;
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        capabilities.max_peq_bands = if verified_18band {
                            PEQ_BAND_COUNT_MAX as u8
                        } else {
                            PEQ_BAND_COUNT as u8
                        };
                    }
                    if let Some(max_vol) = probed_vol_max {
                        capabilities.master_vol_max = max_vol;
                    } else {
                        // 即使当前音量 <= 16，0x26 page=1 超时时仍须显式读 HID 0x24，
                        // 防止 v2.2+ 设备被误钳位至 16 档上限。
                        let vol_req = hid::encode_hid_read(HidCommand::MasterVol, &[])?;
                        if let Some(vol_buf) =
                            hid_exchange_locked(hid, &vol_req, timing.hid_read_timeout_ms).await?
                            && let Ok((_, _, max_vol)) = hid::decode_master_vol_response(&vol_buf)
                        {
                            capabilities.master_vol_max = max_vol;
                        }
                    }
                }
                snapshot.master_volume_max = capabilities.master_vol_max;
                snapshot.max_peq_bands = Some(capabilities.max_peq_bands);
                snapshot.vu = initial_vu;
                return Ok(ProbeOutcome {
                    capabilities,
                    model_name,
                    firmware_version: probed_fw,
                    initial_snapshot: Some(snapshot),
                    initial_snapshot_from_ble_compact: false,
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
        any_hid_response = true;
        match hid::decode_auto_sleep_response(&sleep_buf) {
            Ok(_) => {
                let mut capabilities = DeviceCapabilities::for_track(FirmwareTrack::V2Full);
                capabilities.firmware_build_rev = Some(0);
                #[allow(clippy::cast_possible_truncation)]
                {
                    capabilities.max_peq_bands = PEQ_BAND_COUNT as u8;
                }
                let vol_req = hid::encode_hid_read(HidCommand::MasterVol, &[])?;
                if let Some(vol_buf) =
                    hid_exchange_locked(hid, &vol_req, timing.hid_read_timeout_ms).await?
                    && let Ok((_, _, max_vol)) = hid::decode_master_vol_response(&vol_buf)
                {
                    capabilities.master_vol_max = max_vol;
                }
                return Ok(ProbeOutcome {
                    capabilities,
                    model_name,
                    firmware_version: probed_fw,
                    initial_snapshot: None,
                    initial_snapshot_from_ble_compact: false,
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
        any_hid_response = true;
        match hid::decode_lr_reverse_v2_response(&lr_buf) {
            Ok(_) => {
                let mut capabilities = DeviceCapabilities::for_track(FirmwareTrack::V2Lite);
                capabilities.firmware_build_rev = probe_usb_v2_lite_build_rev(hid, timing).await?;
                return Ok(ProbeOutcome {
                    capabilities,
                    model_name,
                    firmware_version: probed_fw,
                    initial_snapshot: None,
                    initial_snapshot_from_ble_compact: false,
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

    if !any_hid_response {
        return Err(CoreError::transport_on(
            TransportChannel::Hid,
            TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            },
        ));
    }

    Ok(ProbeOutcome {
        capabilities: DeviceCapabilities::for_track(FirmwareTrack::Stock125),
        model_name,
        firmware_version: probed_fw,
        initial_snapshot: None,
        initial_snapshot_from_ble_compact: false,
    })
}

pub(crate) async fn probe_usb_v2_build_rev_once(
    hid: &dyn HidTransport,
    timeout_ms: u64,
) -> Result<Option<u16>, CoreError> {
    let p1_req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_VU)?;
    match hid_exchange_locked(hid, &p1_req, timeout_ms).await {
        Ok(Some(p1_buf)) => match hid::decode_hid26_p1_build_info(&p1_buf) {
            Ok(Some(info)) => Ok(Some(info.build_revision)),
            Ok(None) | Err(_) => Ok(Some(0)),
        },
        Ok(None) => Ok(Some(0)),
        Err(err) => Err(err),
    }
}

async fn probe_usb_v2_lite_build_rev(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<Option<u16>, CoreError> {
    if timing.query_gap_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
    }
    match probe_usb_v2_build_rev_once(hid, timing.hid_read_timeout_ms).await {
        Ok(rev) => Ok(rev),
        Err(err @ CoreError::HidCommandCollision { .. }) => Err(err),
        Err(err) if err.is_identity_rejected() => Err(err),
        Err(_) => Ok(Some(0)),
    }
}

pub(crate) async fn probe_ble_v2_build_rev(
    ble: &dyn BleTransport,
    timeout_ms: u64,
) -> Result<Option<u16>, CoreError> {
    let req = gaia::f23_get_build_info();
    match ble_gaia_exchange_locked(ble, &req, timeout_ms).await {
        Ok(Some(rsp)) => {
            if let Ok(info) = gaia::decode_f23_build_info_response(&rsp) {
                Ok(Some(info.build_revision))
            } else {
                if !ble.is_connected() {
                    return Err(CoreError::Transport(TransportError::Disconnected));
                }
                Ok(Some(0))
            }
        }
        Ok(None) => {
            if !ble.is_connected() {
                return Err(CoreError::Transport(TransportError::Disconnected));
            }
            Ok(Some(0))
        }
        Err(err) => {
            if matches!(err, CoreError::Transport(TransportError::Disconnected))
                || err.is_identity_rejected()
                || !ble.is_connected()
            {
                return Err(err);
            }
            // 防御性兜底：若链路仍存活但收到非蓝牙背景态 ATT 0x08 等写拒绝，绝不误判为旧版 r0。
            Ok(None)
        }
    }
}

struct BleF0CoreProbe {
    model_name: Option<String>,
    fw_version: String,
    guard_rejected_err: Option<CoreError>,
}

async fn probe_ble_f0_core(
    ble: &dyn BleTransport,
    mandatory_timeout_ms: u64,
) -> Result<BleF0CoreProbe, CoreError> {
    let mut model_name = ble.identity().and_then(|id| id.advertised_name.clone());
    let mut fw_version = "unknown".to_owned();
    let mut guard_rejected_err = None;

    let name_req = gaia::f0_get_device_name();
    match ble_gaia_exchange_locked(ble, &name_req, mandatory_timeout_ms).await {
        Ok(Some(name_rsp)) => {
            let decoded_name = gaia::decode_f0_device_name_response(&name_rsp)?;
            if decoded_name != "MOONDROP MM3A" {
                return Err(CoreError::Protocol(ProtocolError::InvalidParameter {
                    field: "gaia_f0_device_name",
                    reason: format!("期望 `MOONDROP MM3A`，实际为 `{decoded_name}`"),
                }));
            }
            model_name = Some(decoded_name);

            let ver_req = gaia::f0_get_firmware_version();
            match ble_gaia_exchange_locked(ble, &ver_req, mandatory_timeout_ms).await {
                Ok(Some(rsp)) => {
                    fw_version = gaia::decode_f0_firmware_version_response(&rsp)?;
                }
                Ok(None) => {}
                Err(err) if err.is_ble_guard_non_bt_rejected() => {
                    guard_rejected_err = Some(err);
                }
                Err(err) => return Err(err),
            }
        }
        Ok(None) => {
            return Err(CoreError::BleResponseTimeout {
                operation: "GAIA F0 CORE 设备型号查询",
                timeout_ms: mandatory_timeout_ms,
            });
        }
        Err(err) if err.is_ble_guard_non_bt_rejected() => {
            guard_rejected_err = Some(err);
        }
        Err(err) => return Err(err),
    }

    Ok(BleF0CoreProbe {
        model_name,
        fw_version,
        guard_rejected_err,
    })
}

async fn try_probe_f31_compact_snapshot(
    ble: &dyn BleTransport,
    timeout_ms: u64,
    fw_version: &str,
    model_name: Option<&str>,
    probed_fw: Option<&str>,
) -> Result<Option<ProbeOutcome>, CoreError> {
    let snap_req = gaia::f31_get_compact_snapshot();
    if let Some(snap_rsp) = ble_gaia_exchange_locked(ble, &snap_req, timeout_ms).await?
        && let Ok(snapshot) = gaia::decode_f31_compact_snapshot_response(&snap_rsp, fw_version)
    {
        let mut capabilities = DeviceCapabilities::for_track(snapshot.track);
        if let Some(max_bands) = snapshot.max_peq_bands {
            capabilities.max_peq_bands = max_bands;
        }
        capabilities.master_vol_max = snapshot.master_volume_max;
        return Ok(Some(ProbeOutcome {
            capabilities,
            model_name: model_name.map(str::to_owned),
            firmware_version: probed_fw.map(str::to_owned),
            initial_snapshot: Some(snapshot),
            initial_snapshot_from_ble_compact: true,
        }));
    }
    Ok(None)
}

async fn try_probe_f31_compact_snapshot_with_retry(
    ble: &dyn BleTransport,
    timeout_ms: u64,
    timing: ControllerTiming,
    fw_version: &str,
    model_name: Option<&str>,
    probed_fw: Option<&str>,
) -> Result<Option<ProbeOutcome>, CoreError> {
    if let Some(outcome) =
        try_probe_f31_compact_snapshot(ble, timeout_ms, fw_version, model_name, probed_fw).await?
    {
        return Ok(Some(outcome));
    }
    if !ble.is_connected() {
        return Err(CoreError::Transport(
            mm3a_transport::TransportError::Disconnected,
        ));
    }
    let backoff_ms = ble_f31_probe_retry_delay_ms(timing);
    tracing::debug!(
        backoff_ms,
        timeout_ms,
        "BLE F31 紧凑快照首次探测未命中，退避后重试一次"
    );
    if backoff_ms > 0 {
        tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
    }
    try_probe_f31_compact_snapshot(ble, timeout_ms, fw_version, model_name, probed_fw).await
}

async fn try_probe_ble_f31_auto_sleep(
    ble: &dyn BleTransport,
    mandatory_timeout_ms: u64,
    model_name: Option<&str>,
    probed_fw: Option<&str>,
) -> Result<Option<ProbeOutcome>, CoreError> {
    let sleep_req = gaia::f31_get_auto_sleep();
    if let Some(sleep_rsp) = ble_gaia_exchange_locked(ble, &sleep_req, mandatory_timeout_ms).await?
        && gaia::decode_f31_auto_sleep_response(&sleep_rsp).is_ok()
    {
        let mut capabilities = DeviceCapabilities::for_track(FirmwareTrack::V2Full);
        #[allow(clippy::cast_possible_truncation)]
        {
            capabilities.max_peq_bands = PEQ_BAND_COUNT as u8;
        }
        let vol_req = gaia::f31_get_master_vol();
        if let Some(vol_rsp) = ble_gaia_exchange_locked(ble, &vol_req, mandatory_timeout_ms).await?
            && let Ok((_, _, max_vol)) = gaia::decode_f31_master_vol_response(&vol_rsp)
        {
            capabilities.master_vol_max = max_vol;
        }
        // 先通过全版本白名单放行的 F23 op 0x01 核验输入源，仅在蓝牙模式下查询 F23 op 0x03，
        // 避免旧版 v2 固件在非蓝牙背景态返回 ATT 0x08 触发 macOS CoreBluetooth 5s 写卡死与断连。
        let src_req = gaia::f23_get_input_source();
        let in_bluetooth_mode =
            match ble_gaia_exchange_locked(ble, &src_req, mandatory_timeout_ms).await? {
                Some(src_rsp) => matches!(
                    gaia::decode_f23_input_source_response(&src_rsp),
                    Ok(InputSource::Bluetooth)
                ),
                None => false,
            };
        capabilities.firmware_build_rev = if in_bluetooth_mode {
            probe_ble_v2_build_rev(ble, mandatory_timeout_ms).await?
        } else {
            None
        };
        return Ok(Some(ProbeOutcome {
            capabilities,
            model_name: model_name.map(str::to_owned),
            firmware_version: probed_fw.map(str::to_owned),
            initial_snapshot: None,
            initial_snapshot_from_ble_compact: false,
        }));
    }
    Ok(None)
}

async fn try_probe_ble_f23_v2_lite(
    ble: &dyn BleTransport,
    mandatory_timeout_ms: u64,
    model_name: Option<&str>,
    probed_fw: Option<&str>,
) -> Result<Option<ProbeOutcome>, CoreError> {
    let src_req = gaia::f23_get_input_source();
    let Some(src_rsp) = ble_gaia_exchange_locked(ble, &src_req, mandatory_timeout_ms).await? else {
        return Ok(None);
    };
    let build_rev = match gaia::decode_f23_input_source_response(&src_rsp) {
        Ok(source) => {
            if source == InputSource::Bluetooth {
                probe_ble_v2_build_rev(ble, mandatory_timeout_ms).await?
            } else {
                None
            }
        }
        Err(ProtocolError::GaiaOperationInProgress { .. }) => None,
        Err(_) => return Ok(None),
    };
    let mut capabilities = DeviceCapabilities::for_track(FirmwareTrack::V2Lite);
    capabilities.firmware_build_rev = build_rev;
    Ok(Some(ProbeOutcome {
        capabilities,
        model_name: model_name.map(str::to_owned),
        firmware_version: probed_fw.map(str::to_owned),
        initial_snapshot: None,
        initial_snapshot_from_ble_compact: false,
    }))
}

/// 纯 BLE 通道能力探测（面向 iOS 及蓝牙无线模式）：
/// 依次校验 `F0 CORE`（型号必须为 `"MOONDROP MM3A"` 与版本）、探测 `F31`（`V2Full`/`V2Debug`）、
/// `F23`（`V2Lite`）与 `F30`（`Stock125`）。
///
/// 在 USB/AUX/光纤/同轴等非蓝牙输入源背景态下：
/// - 新版 `v2-lite`/`v2-full`/`v2-debug` 固件（W73+）白名单放行严格 4 字节只读 `F0 CORE`
///   （`op ∈ {0x01, 0x04, 0x05}`），`F0 CORE` 可直接返回型号与固件版本，随后继续探测 `F31`/`F23`；
/// - 尚未放行 `F0 CORE` 的旧版 `v2-full`/`v2-debug` 固件会对 `F0 CORE` 返回 Guard v2 ATT `0x08`
///   （`ble_guard_non_bt_rejected`），同时放行 `F31 op 0x01..0x0B`。此时自动回退至 `F31 op 0x07`
///   紧凑快照精准识别 `V2Full`/`V2Debug` 与 `max_peq_bands`；若 `F31 op 0x07` 同样不可用则严格
///   Fail-Closed 返回原始错误。
pub(crate) async fn probe_via_ble(
    ble: &dyn BleTransport,
    timing: ControllerTiming,
) -> Result<ProbeOutcome, CoreError> {
    let mandatory_timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    tracing::debug!(mandatory_timeout_ms, "开始 BLE GAIA 固件轨道探测");

    // 1. F0 CORE 型号与固件版本核验；若命中 Guard v2 非蓝牙背景态 ATT 0x08，则转入 F31 op 0x07 探测。
    let BleF0CoreProbe {
        model_name,
        fw_version,
        guard_rejected_err,
    } = probe_ble_f0_core(ble, mandatory_timeout_ms).await?;

    let probed_fw = (fw_version != "unknown").then(|| fw_version.clone());

    // 2. 探测 F31 op 0x07 紧凑快照（可精确区分 V2Full / V2Debug 与 bit4 18 段 PEQ 能力）；
    //    首次超时执行 1 次短退避复探，杜绝切源黑洞抖动将 V2Full 误降级为 V2Lite。
    if let Some(orig_guard_err) = guard_rejected_err {
        return match try_probe_f31_compact_snapshot_with_retry(
            ble,
            mandatory_timeout_ms,
            timing,
            &fw_version,
            model_name.as_deref(),
            probed_fw.as_deref(),
        )
        .await
        {
            Ok(Some(mut outcome)) => {
                // F0 CORE 已被非蓝牙背景态 Guard v2 拒绝（ATT 0x08），跳过 F23 op 0x03 防止再次触发 ATT 0x08 断连。
                outcome.capabilities.firmware_build_rev = None;
                Ok(outcome)
            }
            Err(err)
                if matches!(err, CoreError::Transport(TransportError::Disconnected))
                    || err.is_identity_rejected() =>
            {
                Err(err)
            }
            Ok(None) | Err(_) => Err(orig_guard_err),
        };
    }

    if let Some(mut outcome) = try_probe_f31_compact_snapshot_with_retry(
        ble,
        mandatory_timeout_ms,
        timing,
        &fw_version,
        model_name.as_deref(),
        probed_fw.as_deref(),
    )
    .await?
    {
        let in_bluetooth_mode = outcome
            .initial_snapshot
            .as_ref()
            .is_some_and(|s| s.source == InputSource::Bluetooth);
        outcome.capabilities.firmware_build_rev = if in_bluetooth_mode {
            probe_ble_v2_build_rev(ble, mandatory_timeout_ms).await?
        } else {
            None
        };
        return Ok(outcome);
    }

    // 3. 备选探测 F31 op 0x01 自动休眠（无 op 0x07 能力位时保守按 8 段）。
    if let Some(outcome) = try_probe_ble_f31_auto_sleep(
        ble,
        mandatory_timeout_ms,
        model_name.as_deref(),
        probed_fw.as_deref(),
    )
    .await?
    {
        return Ok(outcome);
    }

    // 4. 探测 F23 输入源直切（v2-lite 决定性特征）；原厂 1.2.5 对未知 F23 静默不回包。
    if let Some(outcome) = try_probe_ble_f23_v2_lite(
        ble,
        mandatory_timeout_ms,
        model_name.as_deref(),
        probed_fw.as_deref(),
    )
    .await?
    {
        return Ok(outcome);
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
        model_name,
        firmware_version: probed_fw,
        initial_snapshot: None,
        initial_snapshot_from_ble_compact: false,
    })
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
