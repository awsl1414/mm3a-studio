//! 设备控制命令实现：含原厂 Flash 磨损防护、写后读回对账、PEQ 防爆音自动恢复与纯 BLE 路由。

use std::time::Duration;

use mm3a_protocol::constants::{
    HID_OP_READ, HID_REPORT_LEN, HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU, PEQ_BAND_COUNT,
    PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{
    ApoPeqDocument, AutoEqOptions, AutoEqSolution, BootConfig, DangerousActionConfirm,
    DebugCommand, DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, FrPoint, HidCommand,
    InputSource, LedConfig, PeqBand, ProtocolError, StereoVuTelemetry, TargetCurveProfile,
    clamp_pre_gain_db, encode_pre_gain_q88_strict, format_apo_text, gaia, hid, parse_apo_text,
    pre_gain_readback_matches, q88_to_db, recommended_pre_gain_db, solve_autoeq,
};
use mm3a_transport::{HidTransport, TransportError};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::time::Instant;

use crate::debug_guard::{
    AcmI2cReadRequest, AcmI2cReadResult, AcmI2cWriteRequest, AcmI2cWriteResult,
    HID_DEBUG_SUBOP_ACM_I2C_READ, HID_DEBUG_SUBOP_ACM_I2C_WRITE, RamSnapshotEntry,
    RamSnapshotRegion, RamSnapshotResult, normalize_ram_snapshot_regions, validate_acm_i2c_read,
    validate_acm_i2c_write_request,
};
use crate::error::CoreError;
use crate::session::{
    ControllerTiming, SessionState, ble_gaia_exchange_locked, ble_gaia_write_locked,
    hid_exchange_locked, hid_write_locked,
};

/// Sony LDAC A2DP 编码 SEID 标识（与 `mm3a-protocol` / 固件 `0x3B` 一致）。
const BT_CODEC_LDAC_SEID: u8 = 5;

/// 原厂 `HID 0x05`（清空蓝牙配对表并立即关机，勘误 E-11）显式二次确认凭证。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearBtPairConfirmation {
    /// 未确认：控制器硬性拒绝执行 `HID 0x05`。
    Unconfirmed,
    /// 调用方已显式确认清配对并立即关机。
    Confirmed,
}

impl ClearBtPairConfirmation {
    pub const fn from_bool(confirmed: bool) -> Self {
        if confirmed {
            Self::Confirmed
        } else {
            Self::Unconfirmed
        }
    }
}

/// APO / REW 导入并经 MM3A 安全钳位后的 8 段配置结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ImportedApoPeq {
    pub original_preamp_db: Option<f32>,
    pub safe_pre_gain_db: f32,
    pub bands: [PeqBand; PEQ_BAND_COUNT],
}

/// 标记 `HID 0x23`（`PRE_GAIN`）写入意图，供 Flash 磨损防护门控执行 ADR-002 策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreGainWritePurpose {
    /// 交互式音量滑块或媒体键连按（原厂 `1.2.5` 上硬性阻断）。
    InteractiveVolume,
    /// 低频 `PEQ` 防削波余量更新（原厂 `1.2.5` 上严格限频）。
    PeqHeadroom,
}

fn check_and_record_stock_wear_guard(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    purpose: PreGainWritePurpose,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    if !caps.has_stock_pre_gain_flash_wear_bug {
        return Ok(());
    }
    if purpose == PreGainWritePurpose::InteractiveVolume {
        return Err(CoreError::FlashWearGuardBlocked {
            reason: "原厂 1.2.5 通过 HID 0x23 交互调音会立即触发 cm_save_page 擦写 SPI NOR Flash",
        });
    }
    let min_interval = Duration::from_millis(timing.stock_pre_gain_min_interval_ms);
    let now = Instant::now();
    if let Some(prev) = state.last_stock_pre_gain_write
        && now.saturating_duration_since(prev) < min_interval
    {
        return Err(CoreError::FlashWearGuardBlocked {
            reason: "原厂 1.2.5 SPI NOR 限频器已拦截高频 HID 0x23 写入",
        });
    }
    state.last_stock_pre_gain_write = Some(now);
    Ok(())
}

/// 写入 `HID 0x23 PRE_GAIN` 并执行写后读回对账（允许 `1/60 dB` 量化容差，勘误 E-02）。
pub(crate) async fn write_pre_gain_and_reconcile(
    hid: &dyn HidTransport,
    db: f32,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    let requested_q88 = encode_pre_gain_q88_strict(db)?;
    let write_frame = hid::encode_pre_gain_write(db)?;
    hid_write_locked(hid, &write_frame).await?;

    let read_req = hid::encode_hid_read(HidCommand::PreGain, &[])?;
    let rsp = hid_exchange_locked(hid, &read_req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let actual_q88 = hid::decode_pre_gain_response(&rsp)?;
    if !pre_gain_readback_matches(requested_q88, actual_q88) {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "HID 0x23 PRE_GAIN",
            expected: format!("{requested_q88} ({:.2} dB)", q88_to_db(requested_q88)),
            actual: format!("{actual_q88} ({:.2} dB)", q88_to_db(actual_q88)),
        });
    }
    Ok(())
}

pub(crate) async fn set_pre_gain_db_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    db: f32,
    purpose: PreGainWritePurpose,
) -> Result<(), CoreError> {
    // 前置校验 dB 合法性，避免非法参数消耗限频窗口。
    let _ = encode_pre_gain_q88_strict(db)?;
    check_and_record_stock_wear_guard(state, caps, purpose, timing)?;
    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;
    write_pre_gain_and_reconcile(hid, db, timing).await
}

/// 按官方 `duckPreGainOnEqWrite` 防爆音规程写入 8 段 `PEQ`：
/// 1. 前置校验精确 8 段且索引唯一覆盖 `0..=7`（顺序校验），并预编码全部帧；
/// 2. 在 `Stock125` 下强守磨损限频；
/// 3. 读取原 `PRE_GAIN` → 压低至 `-128.0 dB` → 逐段写入；若任一段失败则自动恢复原 `PRE_GAIN`；
/// 4. 写入计算后的防削波余量并读回对账；
/// 5. 若 `persist && supports_explicit_flash_save`，仅发送**单次** `HID 0x01`。
pub(crate) async fn apply_peq_bands_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    bands: &[PeqBand],
    sample_rate_hz: f64,
    persist: bool,
) -> Result<f32, CoreError> {
    if bands.len() != PEQ_BAND_COUNT {
        return Err(CoreError::InvalidPeqBandCount {
            actual: bands.len(),
        });
    }

    // 严格校验索引精确覆盖 0..=7、无重复且按顺序排列，并在发包前预编码全部帧。
    let mut seen = [false; PEQ_BAND_COUNT];
    let mut encoded_bands = Vec::with_capacity(PEQ_BAND_COUNT);
    for (pos, band) in bands.iter().enumerate() {
        let idx = usize::from(band.index);
        if idx >= PEQ_BAND_COUNT {
            return Err(CoreError::InvalidPeqBands {
                reason: format!("频段索引 {idx} 越界（必须位于 0..=7）"),
            });
        }
        if seen[idx] {
            return Err(CoreError::InvalidPeqBands {
                reason: format!("频段索引 {idx} 重复"),
            });
        }
        if idx != pos {
            return Err(CoreError::InvalidPeqBands {
                reason: format!("频段未按 0..=7 顺序排列：位置 {pos} 出现索引 {idx}"),
            });
        }
        seen[idx] = true;
        encoded_bands.push(hid::encode_peq_band_write(band)?);
    }

    check_and_record_stock_wear_guard(state, caps, PreGainWritePurpose::PeqHeadroom, timing)?;
    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;

    // 进入闪避前读取当前 PRE_GAIN，确保任一段失败都能可靠恢复而非遗留 -128 dB 静音。
    let prev_pre_gain_db = {
        let read_req = hid::encode_hid_read(HidCommand::PreGain, &[])?;
        match hid_exchange_locked(hid, &read_req, timing.hid_read_timeout_ms).await? {
            Some(buf) => {
                let q88 = hid::decode_pre_gain_response(&buf)?;
                q88_to_db(q88).clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB)
            }
            None => PRE_GAIN_MAX_DB,
        }
    };

    let duck_frame = hid::encode_pre_gain_write(PRE_GAIN_MIN_DB)?;
    hid_write_locked(hid, &duck_frame).await?;

    let mut write_err: Option<CoreError> = None;
    for band_frame in &encoded_bands {
        if let Err(err) = hid_write_locked(hid, band_frame).await {
            write_err = Some(err);
            break;
        }
        if timing.peq_band_delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.peq_band_delay_ms)).await;
        }
    }

    if let Some(err) = write_err {
        // 中途失败：尽力恢复进入前的 PRE_GAIN，绝不将音箱留在 -128 dB 永久静音态。
        if let Ok(restore_prev) = hid::encode_pre_gain_write(prev_pre_gain_db) {
            let _ = hid_write_locked(hid, &restore_prev).await;
        }
        return Err(err);
    }

    let headroom_db = recommended_pre_gain_db(bands, sample_rate_hz);
    write_pre_gain_and_reconcile(hid, headroom_db, timing).await?;

    if persist && caps.supports_explicit_flash_save {
        let save_eq = hid::encode_hid_write(HidCommand::EqSaveFlash, &[])?;
        hid_write_locked(hid, &save_eq).await?;
        if timing.flash_commit_settle_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.flash_commit_settle_ms)).await;
        }
    }

    Ok(headroom_db)
}

pub(crate) async fn set_lr_reverse_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    reversed: bool,
) -> Result<(), CoreError> {
    if caps.supports_hid_lr_reverse
        && let Some(hid) = state.hid.as_deref()
    {
        let frame = hid::encode_lr_reverse_write(reversed)?;
        hid_write_locked(hid, &frame).await?;
        let read_req = hid::encode_hid_read(HidCommand::LrReverse, &[])?;
        let rsp = hid_exchange_locked(hid, &read_req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        let actual = hid::decode_lr_reverse_v2_response(&rsp)?;
        if actual != reversed {
            return Err(CoreError::ReadbackVerificationFailed {
                field: "HID 0x30 LR_REVERSE",
                expected: reversed.to_string(),
                actual: actual.to_string(),
            });
        }
        return Ok(());
    }

    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f30_set_lr_reverse(reversed);
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F30 LR_REVERSE",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    let actual = gaia::decode_f30_lr_reverse_response(&rsp)?;
    if actual != reversed {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "GAIA F30 LR_REVERSE",
            expected: reversed.to_string(),
            actual: actual.to_string(),
        });
    }
    Ok(())
}

pub(crate) async fn set_input_source_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    source: InputSource,
) -> Result<(), CoreError> {
    if caps.supports_hid_input_switch
        && let Some(hid) = state.hid.as_deref()
    {
        let frame = hid::encode_input_source_write(source)?;
        hid_write_locked(hid, &frame).await?;
        return Ok(());
    }
    if caps.supports_ble_gaia_f23
        && let Some(ble) = state.ble.as_deref()
    {
        let pdu = gaia::f23_set_input_source(source);
        let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F23 INPUT_SOURCE",
                timeout_ms: timing.hid_read_timeout_ms,
            })?;
        let _ = gaia::decode_f23_input_source_response(&rsp)?;
        return Ok(());
    }
    Err(CoreError::UnsupportedByFirmwareTrack {
        feature: "输入源直切（HID 0x2D / GAIA F23）",
        required: FirmwareTrack::V2Lite,
        current: caps.track,
    })
}

pub(crate) async fn set_eq_preset_locked(
    state: &SessionState,
    timing: ControllerTiming,
    preset: EqPreset,
) -> Result<(), CoreError> {
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_eq_active_write(preset)?;
        hid_write_locked(hid, &frame).await?;
        if timing.eq_preset_settle_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.eq_preset_settle_ms)).await;
        }
        return Ok(());
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f5_set_eq_preset(preset);
    let _ = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F5 EQ_PRESET",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(())
}

pub(crate) async fn read_v2_snapshot_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    fw_version: &str,
) -> Result<DeviceSnapshot, CoreError> {
    if !caps.supports_hid_snapshot && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "v2 原子状态快照（HID 0x26 / GAIA F31 op 0x07）",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        let req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_STATUS)?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        return Ok(hid::decode_status_snapshot_response(&rsp, fw_version)?);
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let req = gaia::f31_get_compact_snapshot();
    let rsp = ble_gaia_exchange_locked(ble, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x07 紧凑快照",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(gaia::decode_f31_compact_snapshot_response(
        &rsp, fw_version,
    )?)
}

pub(crate) async fn read_vu_telemetry_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<StereoVuTelemetry, CoreError> {
    if !caps.supports_hid_snapshot && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "实时立体声 VU 与蓝牙遥测（HID 0x3B / HID 0x26 / GAIA F31 op 0x0A）",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        // 优先查询 v2.1 HID 0x3B（含 bt_codec / bt_latency_ms / bt_game_mode / bt_link_count）。
        let v21_req = hid::encode_vu_telemetry_v21_read()?;
        if let Some(v21_rsp) =
            hid_exchange_locked(hid, &v21_req, timing.hid_read_timeout_ms).await?
        {
            match hid::decode_vu_telemetry_v21_response(&v21_rsp) {
                Ok(vu) => {
                    if let Some(codec) = vu.bt_codec {
                        state.ldac_enabled = Some(codec == BT_CODEC_LDAC_SEID);
                    }
                    if let Some(links) = vu.bt_link_count {
                        state.multipoint_labs_enabled = links >= 2;
                    }
                    return Ok(vu);
                }
                Err(ProtocolError::HidResponseMismatch {
                    expected_cmd,
                    actual_cmd,
                    ..
                }) if expected_cmd == actual_cmd => {}
                Err(err) => return Err(CoreError::Protocol(err)),
            }
        }

        // 回退至 v2.0 HID 0x26 page=1 立体声 VU 遥测。
        let req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_VU)?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        return Ok(hid::decode_vu_telemetry_response(&rsp)?);
    }

    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let req = gaia::f31_get_vu_telemetry();
    let rsp = ble_gaia_exchange_locked(ble, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0A VU 遥测",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    let vu = gaia::decode_f31_vu_telemetry_response(&rsp)?;
    if let Some(codec) = vu.bt_codec {
        state.ldac_enabled = Some(codec == BT_CODEC_LDAC_SEID);
    }
    if let Some(links) = vu.bt_link_count {
        state.multipoint_labs_enabled = links >= 2;
    }
    Ok(vu)
}

pub(crate) async fn read_boot_config_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<BootConfig, CoreError> {
    if !caps.supports_hid_boot_config && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "开机配置（HID 0x29 / GAIA F31）",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        let req = hid::encode_boot_config_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        return Ok(hid::decode_boot_config_response(&rsp)?);
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_get_boot_config();
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 BOOT_CONFIG",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(gaia::decode_f31_boot_config_response(&rsp)?)
}

pub(crate) async fn set_master_volume_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    volume: u8,
    mute: Option<bool>,
) -> Result<(), CoreError> {
    if !caps.supports_hid_master_vol && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "易失硬件主音量（HID 0x24 / GAIA F31）",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_master_vol_write(volume, mute)?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_set_master_vol(volume, mute)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 MASTER_VOL",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    let _ = gaia::decode_f31_master_vol_response(&rsp)?;
    Ok(())
}

pub(crate) async fn set_led_config_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    cfg: &LedConfig,
) -> Result<(), CoreError> {
    if !caps.supports_hid_led_rgb && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "WS2812B 调光与自定义 RGB（HID 0x25 / GAIA F31）",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_led_ctrl_write(cfg)?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_set_led_ctrl(cfg)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 LED_CTRL",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    let _ = gaia::decode_f31_led_ctrl_response(&rsp)?;
    Ok(())
}

pub(crate) async fn set_auto_sleep_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
) -> Result<(), CoreError> {
    if !caps.supports_hid_auto_sleep && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "动态自动休眠（HID 0x39 / GAIA F31）",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_auto_sleep_write(enabled)?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_set_auto_sleep(enabled, None)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 AUTO_SLEEP",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    let _ = gaia::decode_f31_auto_sleep_response(&rsp)?;
    Ok(())
}

pub(crate) async fn execute_debug_hid_locked(
    state: &SessionState,
    timing: ControllerTiming,
    cmd: &DebugCommand,
) -> Result<Option<[u8; HID_REPORT_LEN]>, CoreError> {
    let frame = hid::encode_debug_hid_command(cmd)?;
    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;
    hid_exchange_locked(hid, &frame, timing.hid_read_timeout_ms).await
}

pub(crate) async fn set_boot_config_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    boot_default_source: Option<InputSource>,
    flags_mask: u8,
    flags_val: u8,
) -> Result<BootConfig, CoreError> {
    if !caps.supports_hid_boot_config && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "开机默认输入源与持久化标志位（HID 0x29 / GAIA F31 op 0x09）",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_boot_config_write(boot_default_source, flags_mask, flags_val)?;
        hid_write_locked(hid, &frame).await?;
        let req = hid::encode_boot_config_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        return Ok(hid::decode_boot_config_response(&rsp)?);
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_set_boot_config(boot_default_source, Some(flags_mask), Some(flags_val))?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x09 BOOT_CONFIG",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(gaia::decode_f31_boot_config_response(&rsp)?)
}

pub(crate) async fn set_prompt_tone_locked(
    state: &SessionState,
    muted: bool,
    volume: u8,
) -> Result<(), CoreError> {
    if let Some(hid) = state.hid.as_deref() {
        // 勘误 E-12：原厂 HID 0x2B 极性为 muted=true 写 1、muted=false 写 0。
        let frame = hid::encode_prompt_tone_write_stock_hid(muted, volume)?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    // 勘误 E-12：BLE GAIA F14 极性与 HID 0x2B 相反（enabled = !muted）。
    let pdu = gaia::f14_set_prompt_tone(!muted, volume, 0)?;
    ble_gaia_write_locked(ble, &pdu).await
}

pub(crate) async fn set_off_timer_locked(
    state: &SessionState,
    enabled: bool,
    minutes: u8,
) -> Result<(), CoreError> {
    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;
    let frame = hid::encode_off_timer_write(enabled, minutes)?;
    hid_write_locked(hid, &frame).await
}

pub(crate) async fn set_ldac_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    enabled: bool,
) -> Result<(), CoreError> {
    if enabled && state.multipoint_labs_enabled {
        return Err(CoreError::multipoint_ldac_conflict(
            "蓝牙一拖二 Labs 处于开启状态，严禁同时开启 Sony LDAC（防止双 A2DP 缓冲溢出）；请先关闭一拖二后再开启 LDAC",
        ));
    }
    if !caps.supports_ble_gaia_f16 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "Sony LDAC 96 kHz 开关（GAIA F16）",
            required: FirmwareTrack::Stock125,
            current: caps.track,
        });
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f16_set_ldac(enabled);
    ble_gaia_write_locked(ble, &pdu).await?;
    state.ldac_enabled = Some(enabled);
    Ok(())
}

pub(crate) async fn power_off_locked(state: &SessionState) -> Result<(), CoreError> {
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_power_off_write()?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f24_power_off();
    ble_gaia_write_locked(ble, &pdu).await
}

pub(crate) async fn clear_bt_pair_and_power_off_locked(
    state: &SessionState,
    confirm: ClearBtPairConfirmation,
) -> Result<(), CoreError> {
    if confirm != ClearBtPairConfirmation::Confirmed {
        return Err(CoreError::Protocol(
            ProtocolError::DangerousActionUnconfirmed {
                action: "HID 0x05 清空蓝牙配对表并立即关机",
            },
        ));
    }
    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;
    let frame = hid::encode_bt_clear_poweroff(DangerousActionConfirm::Confirmed);
    hid_write_locked(hid, &frame).await
}

fn require_v2_full_capability(
    caps: &DeviceCapabilities,
    feature: &'static str,
) -> Result<(), CoreError> {
    if !caps.supports_hid_snapshot && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature,
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    Ok(())
}

pub(crate) async fn read_lr_balance_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(f32, f32), CoreError> {
    require_v2_full_capability(
        caps,
        "0.05 dB L/R 声道平衡衰减（HID 0x3D / GAIA F31 op 0x0F）",
    )?;
    if let Some(hid) = state.hid.as_deref() {
        let req = hid::encode_lr_balance_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        return Ok(hid::decode_lr_balance_response(&rsp)?);
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let req = gaia::f31_get_lr_balance();
    let rsp = ble_gaia_exchange_locked(ble, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0F L/R 平衡读取",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(gaia::decode_f31_lr_balance_response(&rsp)?)
}

pub(crate) async fn set_lr_balance_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    left_db: f32,
    right_db: f32,
    persist: bool,
) -> Result<(f32, f32), CoreError> {
    require_v2_full_capability(
        caps,
        "0.05 dB L/R 声道平衡衰减（HID 0x3D / GAIA F31 op 0x0F）",
    )?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_lr_balance_write(left_db, right_db, persist)?;
        hid_write_locked(hid, &frame).await?;
        let req = hid::encode_lr_balance_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        return Ok(hid::decode_lr_balance_response(&rsp)?);
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_set_lr_balance(left_db, right_db, persist)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0F L/R 平衡写入",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(gaia::decode_f31_lr_balance_response(&rsp)?)
}

pub(crate) async fn set_mono_downmix_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
) -> Result<bool, CoreError> {
    require_v2_full_capability(caps, "一键单声道 -3 dB 下混（HID 0x3D / GAIA F31 op 0x0F）")?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_mono_downmix_write(enabled)?;
        hid_write_locked(hid, &frame).await?;
        let req = hid::encode_mono_downmix_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        let actual = hid::decode_mono_downmix_response(&rsp)?;
        if actual != enabled {
            return Err(CoreError::ReadbackVerificationFailed {
                field: "HID 0x3D MONO_DOWNMIX",
                expected: enabled.to_string(),
                actual: actual.to_string(),
            });
        }
        return Ok(actual);
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_set_mono_downmix(enabled)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0F 一键单声道下混",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(gaia::decode_f31_mono_downmix_response(&rsp)?)
}

pub(crate) async fn set_bt_game_mode_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
) -> Result<(bool, u16), CoreError> {
    require_v2_full_capability(caps, "蓝牙低延迟游戏模式（HID 0x3C / GAIA F31 op 0x0B）")?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_game_mode_write(enabled)?;
        hid_write_locked(hid, &frame).await?;
        let req = hid::encode_bt_game_mode_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        let (actual, latency_ms) = hid::decode_bt_game_mode_response(&rsp)?;
        if actual != enabled {
            return Err(CoreError::ReadbackVerificationFailed {
                field: "HID 0x3C BT_GAME_MODE",
                expected: enabled.to_string(),
                actual: actual.to_string(),
            });
        }
        return Ok((actual, latency_ms));
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_set_bt_game_mode(enabled)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0B 蓝牙游戏模式",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(gaia::decode_f31_bt_game_mode_response(&rsp)?)
}

pub(crate) async fn bt_enter_pairing_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    require_v2_full_capability(caps, "远程进入蓝牙配对（HID 0x3C / GAIA F31 op 0x0C）")?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_enter_pairing()?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_bt_enter_pairing()?;
    let _ = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0C 远程进入蓝牙配对",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(())
}

pub(crate) async fn bt_clear_pdl_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    require_v2_full_capability(
        caps,
        "不关机清除蓝牙配对表 PDL（HID 0x3C / GAIA F31 op 0x0D）",
    )?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_clear_pdl()?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_bt_clear_pdl()?;
    let _ = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0D 清除蓝牙配对表 PDL",
            timeout_ms: timing.hid_read_timeout_ms,
        })?;
    Ok(())
}

async fn resolve_ldac_enabled_fail_closed(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<bool, CoreError> {
    if let Some(known) = state.ldac_enabled {
        return Ok(known);
    }
    // 尝试从实时遥测或快照探测 LDAC 状态；无法确认时按 Fail-Closed 默认视为已开启。
    if let Ok(vu) = read_vu_telemetry_locked(state, caps, timing).await
        && let Some(codec) = vu.bt_codec
    {
        let on = codec == BT_CODEC_LDAC_SEID;
        state.ldac_enabled = Some(on);
        return Ok(on);
    }
    if let Ok(snap) = read_v2_snapshot_locked(state, caps, timing, "unknown").await {
        state.ldac_enabled = Some(snap.ldac_hires);
        return Ok(snap.ldac_hires);
    }
    Ok(true)
}

pub(crate) async fn set_multipoint_labs_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
    acknowledge_labs_risk: bool,
    disable_ldac_automatically: bool,
) -> Result<(bool, bool), CoreError> {
    require_v2_full_capability(caps, "蓝牙一拖二 Labs（HID 0x3C / GAIA F31 op 0x0E）")?;

    if enabled {
        if !acknowledge_labs_risk {
            return Err(CoreError::invalid_input(
                "acknowledge_labs_risk",
                "开启蓝牙一拖二 Labs 实验模式前必须显式设置 acknowledge_labs_risk=true",
            ));
        }

        if !disable_ldac_automatically {
            let ldac_on = resolve_ldac_enabled_fail_closed(state, caps, timing).await?;
            if ldac_on {
                return Err(CoreError::multipoint_ldac_conflict(
                    "当前 Sony LDAC 已开启：开启蓝牙一拖二 Labs 会导致双 A2DP 内存缓冲冲突，请先关闭 LDAC 或设置 disable_ldac_automatically=true",
                ));
            }
        }
    }

    // 线协议要求：启用一拖二时必须传 force_disable_ldac=true 守住固件侧内存保护红线。
    let force_disable_ldac = enabled;

    let result = if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_multipoint_labs_write(enabled, force_disable_ldac)?;
        hid_write_locked(hid, &frame).await?;
        let req = hid::encode_bt_multipoint_labs_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        hid::decode_bt_multipoint_labs_response(&rsp)?
    } else {
        let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
        let pdu = gaia::f31_set_bt_multipoint_labs(enabled, force_disable_ldac)?;
        let rsp = ble_gaia_exchange_locked(ble, &pdu, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F31 op 0x0E 蓝牙一拖二 Labs",
                timeout_ms: timing.hid_read_timeout_ms,
            })?;
        gaia::decode_f31_bt_multipoint_labs_response(&rsp)?
    };

    state.multipoint_labs_enabled = result.0;
    if result.0 {
        state.ldac_enabled = Some(false);
    }
    Ok(result)
}

/// 委托 `mm3a_protocol::autoeq` 求解安全 8 段 PEQ，并二次确保 `PRE_GAIN <= 0.0 dB`。
pub(crate) fn solve_autoeq_safe(
    measured: &[FrPoint],
    target: TargetCurveProfile,
    options: &AutoEqOptions,
) -> Result<AutoEqSolution, CoreError> {
    let mut solution = solve_autoeq(measured, target, options)?;
    solution.recommended_pre_gain_db =
        clamp_pre_gain_db(solution.recommended_pre_gain_db).clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);
    if solution.recommended_pre_gain_db == 0.0 {
        solution.recommended_pre_gain_db = 0.0;
    }
    Ok(solution)
}

/// 委托 `mm3a_protocol::apo` 导入 Equalizer APO / REW 文本，输出严格钳位 `PRE_GAIN <= 0.0 dB` 的 8 段配置。
pub(crate) fn import_apo_safe(text: &str) -> Result<ImportedApoPeq, CoreError> {
    if text.trim().is_empty() {
        return Err(CoreError::invalid_input(
            "apo.text",
            "Equalizer APO / REW 文本不能为空",
        ));
    }
    let doc = parse_apo_text(text)?;
    let (bands, safe_pre_gain_db) = doc.to_safe_mm3a_peq()?;
    Ok(ImportedApoPeq {
        original_preamp_db: doc.preamp_db,
        safe_pre_gain_db: clamp_pre_gain_db(safe_pre_gain_db),
        bands,
    })
}

/// 委托 `mm3a_protocol::apo` 导出 Equalizer APO / REW 兼容文本，并对前置增益执行 `<= 0.0 dB` 安全钳位。
pub(crate) fn export_apo_safe(
    bands: &[PeqBand],
    preamp_db: Option<f32>,
) -> Result<String, CoreError> {
    if bands.len() > PEQ_BAND_COUNT {
        return Err(CoreError::InvalidPeqBandCount {
            actual: bands.len(),
        });
    }
    for band in bands {
        hid::validate_peq_band(band)?;
    }
    let safe_preamp = match preamp_db {
        Some(v) if !v.is_finite() => {
            return Err(CoreError::Protocol(ProtocolError::NonFiniteValue {
                field: "preamp_db",
            }));
        }
        Some(v) => Some(clamp_pre_gain_db(v)),
        None => None,
    };
    let doc = ApoPeqDocument {
        preamp_db: safe_preamp,
        bands: bands.to_vec(),
    };
    Ok(format_apo_text(&doc))
}

fn require_v2_debug_capability(
    caps: &DeviceCapabilities,
    feature: &'static str,
) -> Result<(), CoreError> {
    if caps.track != FirmwareTrack::V2Debug {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature,
            required: FirmwareTrack::V2Debug,
            current: caps.track,
        });
    }
    Ok(())
}

pub(crate) async fn debug_acm_i2c_read_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    req: AcmI2cReadRequest,
) -> Result<AcmI2cReadResult, CoreError> {
    require_v2_debug_capability(caps, "免拆机调试台受控 ACM8625S I2C 读取")?;
    validate_acm_i2c_read(req.chip_addr, req.page, req.reg, usize::from(req.len))?;

    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;
    let frame = hid::encode_hid_read(
        HidCommand::AcousticCalib,
        &[
            HID_DEBUG_SUBOP_ACM_I2C_READ,
            req.chip_addr,
            req.page,
            req.reg,
            req.len,
        ],
    )?;
    let rsp = hid_exchange_locked(hid, &frame, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let expected_len = req.len.saturating_add(1);
    let parsed = hid::decode_hid_response_strict(
        &rsp,
        HID_OP_READ,
        HidCommand::AcousticCalib,
        expected_len,
    )?;
    let payload = parsed.payload();
    if payload.first().copied() != Some(HID_DEBUG_SUBOP_ACM_I2C_READ) {
        return Err(CoreError::invalid_input(
            "debug_acm_i2c_read",
            "固件返回的 ACM8625S I2C 读取子操作码不匹配",
        ));
    }
    Ok(AcmI2cReadResult {
        chip_addr: req.chip_addr,
        page: req.page,
        reg: req.reg,
        data: payload[1..].to_vec(),
    })
}

pub(crate) async fn debug_acm_i2c_write_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    req: &AcmI2cWriteRequest,
) -> Result<AcmI2cWriteResult, CoreError> {
    require_v2_debug_capability(caps, "免拆机调试台受控 ACM8625S I2C 写入")?;
    validate_acm_i2c_write_request(req)?;

    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;
    let mut payload = Vec::with_capacity(5 + req.data.len());
    payload.push(HID_DEBUG_SUBOP_ACM_I2C_WRITE);
    payload.push(req.chip_addr);
    payload.push(req.page);
    payload.push(req.reg);
    #[allow(clippy::cast_possible_truncation)]
    payload.push(req.data.len() as u8);
    payload.extend_from_slice(&req.data);

    let frame = hid::encode_hid_write(HidCommand::AcousticCalib, &payload)?;
    hid_write_locked(hid, &frame).await?;

    Ok(AcmI2cWriteResult {
        chip_addr: req.chip_addr,
        page: req.page,
        reg: req.reg,
        bytes_written: req.data.len(),
        audited: true,
    })
}

pub(crate) async fn debug_ram_snapshot_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    regions: &[RamSnapshotRegion],
) -> Result<RamSnapshotResult, CoreError> {
    require_v2_debug_capability(caps, "免拆机调试台只读白名单 RAM 快照")?;
    if state.hid.is_none() && state.ble.is_none() {
        return Err(CoreError::NoTransportConnected);
    }

    let selected = normalize_ram_snapshot_regions(regions);
    let snapshot = read_v2_snapshot_locked(state, caps, timing, "v2-debug").await?;
    let vu = read_vu_telemetry_locked(state, caps, timing).await?;

    let entries = selected
        .into_iter()
        .map(|region| {
            let (base_addr, size_bytes) = region.memory_window();
            let summary = match region {
                RamSnapshotRegion::V2CfgRam => json!({
                    "autoSleepEnabled": snapshot.sleep.auto_sleep_enabled,
                    "sleepTimeoutSec": snapshot.sleep.timeout_sec,
                    "lrReverse": snapshot.lr_reverse,
                    "ledBrightness": snapshot.led.brightness,
                    "ledCustomRgbEnabled": snapshot.led.custom_rgb_enabled,
                    "usbKeepaliveEnabled": snapshot.usb_keepalive_enabled,
                }),
                RamSnapshotRegion::SysState => json!({
                    "source": snapshot.source,
                    "internalMode": snapshot.internal_mode,
                    "masterVolume": snapshot.master_volume,
                    "muted": snapshot.muted,
                    "eqPreset": snapshot.eq_preset,
                    "preGainDb": snapshot.pre_gain_db,
                    "sampleRateHz": snapshot.sample_rate_hz,
                    "awake": snapshot.awake,
                }),
                RamSnapshotRegion::VuMeters => json!({
                    "leftPeak": vu.left_peak,
                    "rightPeak": vu.right_peak,
                    "averagePeak": vu.average_peak,
                    "clipping": vu.clipping,
                    "sampleRateHz": vu.sample_rate_hz,
                }),
                RamSnapshotRegion::BtTelemetry => json!({
                    "btState": vu.bt_state,
                    "btCodec": vu.bt_codec,
                    "btLatencyMs": vu.bt_latency_ms,
                    "btGameMode": vu.bt_game_mode,
                    "btLinkCount": vu.bt_link_count,
                    "ldacHires": snapshot.ldac_hires,
                    "multipointLabsEnabled": state.multipoint_labs_enabled,
                }),
                RamSnapshotRegion::RingLog => json!({
                    "activeBootSlot": snapshot.active_boot_slot,
                    "ledState": snapshot.led_state,
                    "track": snapshot.track,
                }),
            };
            RamSnapshotEntry {
                region,
                base_addr,
                size_bytes,
                summary,
            }
        })
        .collect();

    Ok(RamSnapshotResult {
        track: caps.track,
        regions: entries,
    })
}
