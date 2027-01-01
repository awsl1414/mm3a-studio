//! 设备控制命令实现：含原厂 Flash 磨损防护、写后读回对账、PEQ 防爆音自动恢复与纯 BLE 路由。

use std::fmt::Write as _;
use std::time::Duration;

use mm3a_protocol::constants::{
    HID_DEBUG_AGENT_PEEK_MAX_LEN, HID_DEBUG_AGENT_RING_LOG_LEN, HID_OP_READ, HID_REPORT_LEN,
    HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX,
    PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB, V2_DBG_EVT_I2C_BLOCK, V2_DBG_EVT_I2C_NACK,
    V2_DBG_EVT_I2C_WRITE,
};
use mm3a_protocol::{
    ApoPeqDocument, AutoEqOptions, AutoEqSolution, BootConfig, DangerousActionConfirm,
    DebugAgentStatus, DebugCommand, DebugRingLog, DeviceCapabilities, DeviceSnapshot, EqPreset,
    FirmwareTrack, FrPoint, HidCommand, InputSource, LedConfig, MuteAction, PeqBand,
    PersistenceMode, ProtocolError, StereoVuTelemetry, SwitchFeature, TargetCurveProfile,
    V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE, VolumeCommand, clamp_pre_gain_db,
    encode_pre_gain_q88_strict, format_apo_text, gaia, gaia_ops, hid, parse_apo_peq_with_limit,
    pre_gain_readback_matches, q88_to_db, recommended_pre_gain_db, solve_autoeq,
    switch_persistence_policy, switch_persistence_policy_for_track,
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
use crate::probe::ble_mandatory_read_timeout_ms;
use crate::session::{
    ControllerTiming, DEFAULT_BT_INPUT_SWITCH_SETTLE_MS, DEFAULT_FLASH_COMMIT_SETTLE_MS,
    DEFAULT_HID_READ_TIMEOUT_MS, DEFAULT_INPUT_SWITCH_SETTLE_MS,
    DEFAULT_NON_BT_INPUT_SWITCH_SETTLE_MS, SessionState, ble_gaia_exchange_locked,
    ble_gaia_write_locked, hid_exchange_locked, hid_write_locked, record_input_switch_op,
    record_user_control_op,
};

/// 纯 BLE 切源路径（`F31 op 0x08`/`op 0x09`/`F23 SET`）最小读超时（ms），覆盖真实固件切源主循环黑洞。
const BLE_INPUT_SWITCH_READ_TIMEOUT_MS: u64 = 1_200;
/// 纯 BLE 切源路径遇到 `BleResponseTimeout` 或 `0x07 IN_PROGRESS` 时的有界退避重试窗口（ms，最多 3 次）。
const BLE_INPUT_SWITCH_RETRY_BACKOFFS_MS: [u64; 3] = [250, 400, 600];

const fn ble_input_switch_read_timeout_ms(timing: ControllerTiming) -> u64 {
    if timing.hid_read_timeout_ms >= DEFAULT_HID_READ_TIMEOUT_MS
        && timing.hid_read_timeout_ms < BLE_INPUT_SWITCH_READ_TIMEOUT_MS
    {
        BLE_INPUT_SWITCH_READ_TIMEOUT_MS
    } else {
        timing.hid_read_timeout_ms
    }
}

fn ble_input_switch_retry_delay_ms(timing: ControllerTiming, retry_idx: usize) -> u64 {
    if timing.flash_commit_settle_ms == 0 {
        return 0;
    }
    let base_ms = BLE_INPUT_SWITCH_RETRY_BACKOFFS_MS[retry_idx];
    if timing.flash_commit_settle_ms == DEFAULT_FLASH_COMMIT_SETTLE_MS {
        base_ms
    } else {
        base_ms.saturating_mul(timing.flash_commit_settle_ms) / DEFAULT_FLASH_COMMIT_SETTLE_MS
    }
}

fn ble_input_switch_settle_ms(timing: ControllerTiming, last_target: Option<InputSource>) -> u64 {
    if timing.input_switch_settle_ms == 0 {
        return 0;
    }
    if timing.input_switch_settle_ms == DEFAULT_INPUT_SWITCH_SETTLE_MS {
        return match last_target {
            Some(InputSource::Bluetooth) => DEFAULT_BT_INPUT_SWITCH_SETTLE_MS,
            _ => DEFAULT_NON_BT_INPUT_SWITCH_SETTLE_MS,
        };
    }
    timing.input_switch_settle_ms
}

async fn ble_input_switch_exchange_with_retry<T, F>(
    ble: &dyn mm3a_transport::BleTransport,
    pdu: &[u8],
    operation: &'static str,
    timing: ControllerTiming,
    mut decode: F,
) -> Result<T, CoreError>
where
    F: FnMut(&[u8]) -> Result<T, ProtocolError>,
{
    let timeout_ms = ble_input_switch_read_timeout_ms(timing);
    let max_retries = BLE_INPUT_SWITCH_RETRY_BACKOFFS_MS.len();

    for attempt in 0..=max_retries {
        if !ble.is_connected() {
            return Err(CoreError::Transport(TransportError::Disconnected));
        }
        record_user_control_op();
        let retryable_err = if let Some(rsp) =
            ble_gaia_exchange_locked(ble, pdu, timeout_ms).await?
        {
            match decode(&rsp) {
                Ok(value) => return Ok(value),
                Err(err @ ProtocolError::GaiaOperationInProgress { .. }) => CoreError::from(err),
                Err(err) => return Err(err.into()),
            }
        } else {
            if !ble.is_connected() {
                return Err(CoreError::Transport(TransportError::Disconnected));
            }
            CoreError::BleResponseTimeout {
                operation,
                timeout_ms,
            }
        };

        if attempt >= max_retries {
            return Err(retryable_err);
        }
        if !ble.is_connected() {
            return Err(CoreError::Transport(TransportError::Disconnected));
        }
        let delay_ms = ble_input_switch_retry_delay_ms(timing, attempt);
        if delay_ms > 0 {
            record_user_control_op();
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            record_user_control_op();
        }
    }

    Err(CoreError::BleResponseTimeout {
        operation,
        timeout_ms,
    })
}

/// 纯 BLE 多段 PEQ 写入中间帧（含越过触发 `stock_eq_apply` 的第 8 段 `index=7`）的防削波预闪避基线（dB）。
const BLE_PEQ_DUCK_PRE_GAIN_DB: f32 = -24.0;

fn hid_i2c_reinit_timeout_ms(timing: ControllerTiming) -> u64 {
    timing
        .hid_i2c_reinit_timeout_ms
        .max(timing.hid_read_timeout_ms)
}

fn ble_i2c_reinit_timeout_ms(timing: ControllerTiming) -> u64 {
    timing
        .ble_i2c_reinit_timeout_ms
        .max(ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms))
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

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

/// APO / REW 导入并经 MM3A 安全钳位后的配置结果（长度与设备能力 `8` 或 `18` 对齐）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ImportedApoPeq {
    pub original_preamp_db: Option<f32>,
    pub safe_pre_gain_db: f32,
    pub bands: Vec<PeqBand>,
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

/// 相对步进 `HID 0x23 PRE_GAIN`（原厂 `1.2.5` 严格守住 Flash 磨损防护，`v2` 零磨损且钳位 `[-128.0, 0.0] dB`）。
pub(crate) async fn step_pre_gain_db_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    delta_db: f32,
    purpose: PreGainWritePurpose,
) -> Result<f32, CoreError> {
    if !delta_db.is_finite() {
        return Err(CoreError::Protocol(ProtocolError::NonFiniteValue {
            field: "delta_db",
        }));
    }
    check_and_record_stock_wear_guard(state, caps, purpose, timing)?;
    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;

    let read_req = hid::encode_hid_read(HidCommand::PreGain, &[])?;
    let rsp = hid_exchange_locked(hid, &read_req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let current_db = q88_to_db(hid::decode_pre_gain_response(&rsp)?);
    let next_db = clamp_pre_gain_db(current_db + delta_db).clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);
    write_pre_gain_and_reconcile(hid, next_db, timing).await?;
    Ok(next_db)
}

/// 按设备真实 `caps.max_peq_bands`（`8` 或 `18`）读取全部硬件 `PEQ` 频段（支持 USB `HID 0x09` 与 BLE `F5 0x0A05 page=0/1`）。
pub(crate) async fn read_all_peq_bands_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<Vec<PeqBand>, CoreError> {
    let max_bands = usize::from(caps.max_peq_bands).clamp(PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX);
    if let Some(hid) = state.hid.as_deref() {
        let mut bands = Vec::with_capacity(max_bands);
        for idx in 0..max_bands {
            #[allow(clippy::cast_possible_truncation)]
            let req = hid::encode_peq_band_read(idx as u8)?;
            let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
                .await?
                .ok_or(CoreError::Transport(TransportError::Timeout {
                    timeout_ms: timing.hid_read_timeout_ms,
                }))?;
            bands.push(hid::decode_peq_band_response(&rsp)?);
        }
        return Ok(bands);
    }

    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let p0_req = if max_bands > PEQ_BAND_COUNT {
        gaia::f5_get_peq_page(0)?
    } else {
        gaia::f5_get_peq_all()
    };
    let p0_rsp = ble_gaia_exchange_locked(ble, &p0_req, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F5 0x0A05 page=0 PEQ 读取",
            timeout_ms,
        })?;
    let (_pg0, bands0) = gaia::decode_f5_peq_all_response(&p0_rsp)?;
    let mut all = Vec::with_capacity(max_bands);
    all.extend_from_slice(&bands0);

    if max_bands > PEQ_BAND_COUNT {
        let p1_req = gaia::f5_get_peq_page(1)?;
        let p1_rsp = ble_gaia_exchange_locked(ble, &p1_req, timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F5 0x0A05 page=1 扩展 PEQ 读取",
                timeout_ms,
            })?;
        let (_pg1, bands1) = gaia::decode_f5_peq_ext_response(&p1_rsp)?;
        all.extend_from_slice(&bands1);
    }
    Ok(all)
}

/// 按官方 `duckPreGainOnEqWrite` 防爆音规程与真实设备能力 `caps.max_peq_bands`（`8` 或 `18`）写入 `PEQ`：
/// 1. 接受 `1..=max_peq_bands` 段顺序频段，并确定性补齐未用槽位为 `PeqBand::off(idx)` 至 `max_peq_bands`（彻底清除旧 18 段残留）；
/// 2. 统一计算最终防削波余量 `final_pre_gain = auto_headroom_db.min(override_pre_gain_db).clamp(-128.0, 0.0)`；
/// 3. USB 路径：在 `Stock125` 下强守磨损限频，读原 `PRE_GAIN` → 压低至 `-128.0 dB` → 写入全量 `0..max_peq_bands`（任一段失败自动恢复）→ 在单次 `HID 0x01` 刷盘**之前**写入并回读对账 `final_pre_gain`；
/// 4. BLE 路径：前 `max_bands - 1` 段（尤其越过触发固件 `stock_eq_apply` 的第 8 段 `index=7` 期间）携带保守防削波预闪避值，末段恢复最终 `final_pre_gain`，`persist` 时发送单次 `F31 op 0x10` 刷盘。
#[allow(clippy::too_many_lines)]
pub(crate) async fn apply_peq_bands_with_pre_gain_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    bands: &[PeqBand],
    sample_rate_hz: f64,
    override_pre_gain_db: Option<f32>,
    persist: bool,
) -> Result<f32, CoreError> {
    if let Some(user_pg) = override_pre_gain_db {
        let _ = encode_pre_gain_q88_strict(user_pg)?;
    }

    let max_bands = usize::from(caps.max_peq_bands).clamp(PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX);
    #[allow(clippy::cast_possible_truncation)]
    let max_bands_u8 = max_bands as u8;
    if bands.is_empty() || bands.len() > max_bands {
        return Err(CoreError::InvalidPeqBandCount {
            expected: max_bands,
            actual: bands.len(),
        });
    }

    // 校验索引无重复、严格顺序覆盖 0..bands.len()，再确定性补齐未用槽位至 max_bands。
    let mut seen = [false; PEQ_BAND_COUNT_MAX];
    let mut full_bands = Vec::with_capacity(max_bands);
    for (pos, band) in bands.iter().enumerate() {
        let idx = usize::from(band.index);
        if idx >= max_bands {
            return Err(CoreError::InvalidPeqBands {
                reason: format!("频段索引 {idx} 越界（必须位于 0..={}）", max_bands - 1),
            });
        }
        if seen[idx] {
            return Err(CoreError::InvalidPeqBands {
                reason: format!("频段索引 {idx} 重复"),
            });
        }
        if idx != pos {
            return Err(CoreError::InvalidPeqBands {
                reason: format!(
                    "频段未按 0..={} 顺序排列：位置 {pos} 出现索引 {idx}",
                    bands.len() - 1
                ),
            });
        }
        seen[idx] = true;
        hid::validate_peq_band_with_limit(band, max_bands_u8)?;
        full_bands.push(*band);
    }
    for idx in full_bands.len()..max_bands {
        #[allow(clippy::cast_possible_truncation)]
        full_bands.push(PeqBand::off(idx as u8));
    }

    let auto_headroom_db = recommended_pre_gain_db(&full_bands, sample_rate_hz)
        .clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);
    let raw_final_pre_gain = match override_pre_gain_db {
        Some(user_pg) => auto_headroom_db.min(user_pg),
        None => auto_headroom_db,
    }
    .clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);
    let final_pre_gain_db = if raw_final_pre_gain == 0.0 {
        0.0
    } else {
        raw_final_pre_gain
    };

    if state.hid.is_some() {
        let mut encoded_bands = Vec::with_capacity(max_bands);
        for band in &full_bands {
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

        if let Err(err) = write_pre_gain_and_reconcile(hid, final_pre_gain_db, timing).await {
            // 写回余量或读回对账失败时同样恢复进入前的 PRE_GAIN，绝不遗留 -128 dB 静音态。
            if let Ok(restore_prev) = hid::encode_pre_gain_write(prev_pre_gain_db) {
                let _ = hid_write_locked(hid, &restore_prev).await;
            }
            return Err(err);
        }

        if persist && caps.supports_explicit_flash_save {
            let save_eq = hid::encode_hid_write(HidCommand::EqSaveFlash, &[])?;
            hid_write_locked(hid, &save_eq).await?;
            if timing.flash_commit_settle_ms > 0 {
                tokio::time::sleep(Duration::from_millis(timing.flash_commit_settle_ms)).await;
            }
        }

        return Ok(final_pre_gain_db);
    }

    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    // 纯 BLE 多段写入前防削波预闪避：前 N-1 段（特别是越过触发 stock_eq_apply 的 index=7 时）
    // 压低至安全闪避余量，仅在最后一段写入时恢复最终 final_pre_gain_db，消除新旧曲线混叠削波。
    let ble_duck_pre_gain_db = (final_pre_gain_db - 12.0)
        .min(BLE_PEQ_DUCK_PRE_GAIN_DB)
        .clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);
    let last_idx = full_bands.len().saturating_sub(1);
    let mut encoded_pdus = Vec::with_capacity(max_bands);
    for (idx, band) in full_bands.iter().enumerate() {
        let frame_pre_gain_db = if idx == last_idx {
            final_pre_gain_db
        } else {
            ble_duck_pre_gain_db
        };
        encoded_pdus.push(gaia::f5_set_peq_band_ext(band, frame_pre_gain_db, false)?);
    }
    for pdu in &encoded_pdus {
        ble_gaia_write_locked(ble, pdu).await?;
        if timing.peq_band_delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.peq_band_delay_ms)).await;
        }
    }
    if persist && caps.supports_ble_gaia_f31 && caps.supports_explicit_flash_save {
        let save_pdu = gaia::f31_eq_save_flash();
        let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
        let rsp = ble_gaia_exchange_locked(ble, &save_pdu, timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F31 op 0x10 EQ_SAVE_FLASH",
                timeout_ms,
            })?;
        gaia::decode_f31_eq_save_flash_response(&rsp)?;
        if timing.flash_commit_settle_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.flash_commit_settle_ms)).await;
        }
    }
    Ok(final_pre_gain_db)
}

pub(crate) async fn set_lr_reverse_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    reversed: bool,
    persistence: PersistenceMode,
) -> Result<(), CoreError> {
    let track_policy = switch_persistence_policy_for_track(SwitchFeature::LrReverse, caps.track);
    if !track_policy.supports(persistence) {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "lr_reverse_temporary",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    let resolved = track_policy.resolve(Some(persistence))?;
    if caps.supports_hid_lr_reverse
        && let Some(hid) = state.hid.as_deref()
    {
        let frame = hid::encode_lr_reverse_write_with_persistence(reversed, resolved)?;
        hid_write_locked(hid, &frame).await?;
        // HID 0x30 会触发双 ACM8625S I2C 寄存器重刷，读回必须使用专用长超时（>= 1,200 ms）。
        let timeout_ms = hid_i2c_reinit_timeout_ms(timing);
        let read_req = hid::encode_hid_read(HidCommand::LrReverse, &[])?;
        let rsp = hid_exchange_locked(hid, &read_req, timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout { timeout_ms }))?;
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
    // 固件真相源（module_b_shared.S::v2_gaia_f30_lr_hook）：纯 BLE GAIA F30 硬编码 persist=1 写 NVRAM，
    // 不存在临时 L/R 反转原语，严禁静默落入持久写盘。
    if resolved == PersistenceMode::Temporary {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "lr_reverse_temporary (纯 BLE GAIA F30 仅支持持久模式，临时模式需 USB HID 0x30)",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    let pdu = gaia::f30_set_lr_reverse(reversed);
    // F30 SET 会触发双 ACM8625S 1,845 对 I2C 寄存器重刷，物理耗时常超过 250 ms。
    let timeout_ms = ble_i2c_reinit_timeout_ms(timing);
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F30 LR_REVERSE",
            timeout_ms,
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

pub(crate) async fn set_lr_reverse_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    reversed: bool,
) -> Result<(), CoreError> {
    set_lr_reverse_with_persistence_locked(
        state,
        caps,
        timing,
        reversed,
        switch_persistence_policy(SwitchFeature::LrReverse).default_mode(),
    )
    .await
}

pub(crate) async fn set_input_source_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    source: InputSource,
) -> Result<(), CoreError> {
    if caps.supports_hid_input_switch
        && let Some(hid) = state.hid.as_deref()
    {
        let frame = hid::encode_input_source_write(source)?;
        hid_write_locked(hid, &frame).await?;
        record_input_switch_op();
        return Ok(());
    }
    if caps.supports_ble_gaia_f23 && state.ble.is_some() {
        // 连续 BLE F23 切源强制遵守硬件稳定冷却间隔（切 BT 1,150 ms / 其余源 850 ms），
        // 匹配固件 cm_sync + mp3_res_play + 1,845 对 ACM8625S I2C 重初始化真实耗时。
        let settle_ms = ble_input_switch_settle_ms(timing, state.last_ble_input_switch_target);
        if settle_ms > 0
            && let Some(last_switch) = state.last_ble_input_switch_at
        {
            let min_gap = Duration::from_millis(settle_ms);
            let elapsed = last_switch.elapsed();
            if elapsed < min_gap {
                record_user_control_op();
                tokio::time::sleep(min_gap.saturating_sub(elapsed)).await;
                record_user_control_op();
            }
        }

        // 纯 BLE 首次切至 USB DAC 前，在 v2-full+ 上确保 RAM 中的 V2_FLAG_USB_KEEPALIVE (0x20) 激活；
        // 本连接代际一旦确认或成功武装即缓存 usb_keepalive_ram_armed = true，后续快速切回 USB
        // 免去重复的 F31 op 0x08 + 0x09 两次串行往返，直接单包 F23 SET 与 AUX/OPT/COAX 同速。
        if source == InputSource::Usb
            && state.hid.is_none()
            && caps.supports_ble_gaia_f31
            && !state.usb_keepalive_ram_armed
        {
            let Some(ble) = state.ble.as_deref() else {
                return Err(CoreError::BleNotConnected);
            };
            let boot_cfg = ble_input_switch_exchange_with_retry(
                ble,
                &gaia::f31_get_boot_config(),
                "GAIA F31 op 0x08 BOOT_CONFIG",
                timing,
                gaia::decode_f31_boot_config_response,
            )
            .await?;
            if boot_cfg.usb_keepalive_enabled() {
                state.usb_keepalive_ram_armed = true;
            } else {
                let arm_pdu = gaia::f31_set_boot_config_with_persistence(
                    boot_cfg.boot_default_source,
                    V2_FLAG_USB_KEEPALIVE,
                    V2_FLAG_USB_KEEPALIVE,
                    PersistenceMode::Temporary,
                )?;
                let _ = ble_input_switch_exchange_with_retry(
                    ble,
                    &arm_pdu,
                    "GAIA F31 op 0x09 BOOT_CONFIG",
                    timing,
                    gaia::decode_f31_boot_config_response,
                )
                .await?;
                state.usb_keepalive_ram_armed = true;
            }
        }

        let Some(ble) = state.ble.as_deref() else {
            return Err(CoreError::BleNotConnected);
        };
        let pdu = gaia::f23_set_input_source(source);
        ble_input_switch_exchange_with_retry(
            ble,
            &pdu,
            "GAIA F23 INPUT_SOURCE",
            timing,
            gaia::decode_f23_set_input_source_response,
        )
        .await?;
        state.last_ble_input_switch_at = Some(Instant::now());
        state.last_ble_input_switch_target = Some(source);
        // 切源完成后激活 >= 2,000 ms 后台轮询静默保护窗，防止后台快照/VU 刷新灌满固件 4 槽 RX 队列。
        record_input_switch_op();
        return Ok(());
    }
    Err(CoreError::UnsupportedByFirmwareTrack {
        feature: "input_source",
        required: FirmwareTrack::V2Lite,
        current: caps.track,
    })
}

/// 单包轻探活：在连续 BLE 超时后校验底层 GATT 链路与固件主循环是否仍能响应。
pub(crate) async fn probe_ble_liveness_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<bool, CoreError> {
    let Some(ble) = state.ble.as_deref() else {
        return Ok(false);
    };
    if !ble.is_connected() {
        return Ok(false);
    }
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    if caps.supports_ble_gaia_f31 {
        let req = gaia::f31_get_compact_snapshot();
        return Ok(ble_gaia_exchange_locked(ble, &req, timeout_ms)
            .await?
            .is_some());
    }
    if caps.supports_ble_gaia_f23 {
        let req = gaia::f23_get_input_source();
        return Ok(ble_gaia_exchange_locked(ble, &req, timeout_ms)
            .await?
            .is_some());
    }
    let req = gaia::f0_get_device_name();
    Ok(ble_gaia_exchange_locked(ble, &req, timeout_ms)
        .await?
        .is_some())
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
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F5 EQ_PRESET",
            timeout_ms,
        })?;
    gaia::decode_f5_set_eq_preset_ack_response(&rsp)?;
    // 固件切 EQ 预设后需短暂窗口完成 DSP 系数重装，避免紧随其后的快照读回落入旧值或超时。
    if timing.eq_preset_settle_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.eq_preset_settle_ms)).await;
    }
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
            feature: "status_snapshot",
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
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let req = gaia::f31_get_compact_snapshot();
    let rsp = ble_gaia_exchange_locked(ble, &req, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x07 紧凑快照",
            timeout_ms,
        })?;
    let mut snap = gaia::decode_f31_compact_snapshot_response(&rsp, fw_version)?;
    // BLE ATT 20 B 紧凑快照无法容纳 sleep_timeout_sec 与 boot_default_source，
    // 顺序追加 F31 op 0x01（自动休眠超时）与 op 0x08（开机默认输入源/提示音静音）真机回读。
    let sleep_req = gaia::f31_get_auto_sleep();
    if let Ok(Some(sleep_rsp)) = ble_gaia_exchange_locked(ble, &sleep_req, timeout_ms).await
        && let Ok((auto_sleep_enabled, timeout_sec)) =
            gaia::decode_f31_auto_sleep_response(&sleep_rsp)
    {
        snap.sleep.auto_sleep_enabled = auto_sleep_enabled;
        snap.sleep.timeout_sec = timeout_sec;
    }
    let boot_req = gaia::f31_get_boot_config();
    if let Ok(Some(boot_rsp)) = ble_gaia_exchange_locked(ble, &boot_req, timeout_ms).await
        && let Ok(boot_cfg) = gaia::decode_f31_boot_config_response(&boot_rsp)
    {
        snap.boot_default_source = boot_cfg.boot_default_source;
        snap.prompt_tone_muted = boot_cfg.prompt_tone_muted;
        snap.usb_keepalive_enabled = boot_cfg.usb_keepalive_enabled();
    }
    Ok(snap)
}

async fn populate_stock_or_lite_ble_snapshot(
    ble: &dyn mm3a_transport::BleTransport,
    caps: &DeviceCapabilities,
    timeout_ms: u64,
    snap: &mut DeviceSnapshot,
) -> Result<bool, CoreError> {
    let mut ble_read_lr_reverse = false;
    let mut lite_non_bt_bg = false;

    if caps.supports_ble_gaia_f23
        && let Some(rsp) =
            ble_gaia_exchange_locked(ble, &gaia::f23_get_input_source(), timeout_ms).await?
    {
        match gaia::decode_f23_input_source_response(&rsp) {
            Ok(src) => {
                snap.source = src;
                snap.internal_mode = src.internal_mode();
                if caps.track == FirmwareTrack::V2Lite && src != InputSource::Bluetooth {
                    lite_non_bt_bg = true;
                }
            }
            Err(ProtocolError::GaiaOperationInProgress { .. })
                if caps.track == FirmwareTrack::V2Lite =>
            {
                // 切源过渡窗口中固件 M1 同样拦截非 F23 指令，避免触发级联失败。
                lite_non_bt_bg = true;
            }
            Err(_) => {}
        }
    }

    if lite_non_bt_bg {
        return Ok(false);
    }

    let allow_guard_grace = caps.track == FirmwareTrack::V2Lite;
    let queries: [(bool, Vec<u8>); 5] = [
        (
            snap.firmware_version.is_empty() || snap.firmware_version == "unknown",
            gaia::f0_get_firmware_version(),
        ),
        (true, gaia::f5_get_eq_preset()),
        (true, gaia::f30_get_lr_reverse()),
        (true, gaia::f14_get_prompt_tone()),
        (true, gaia::f16_get_ldac()),
    ];

    for (idx, (should_run, req)) in queries.into_iter().enumerate() {
        if !should_run {
            continue;
        }
        let rsp = match ble_gaia_exchange_locked(ble, &req, timeout_ms).await {
            Ok(Some(rsp)) => rsp,
            Ok(None) => continue,
            Err(err) if allow_guard_grace && err.is_ble_guard_non_bt_rejected() => break,
            Err(err) => return Err(err),
        };
        match idx {
            0 => {
                if let Ok(ver) = gaia::decode_f0_firmware_version_response(&rsp) {
                    snap.firmware_version = ver;
                }
            }
            1 => {
                if let Ok(preset) = gaia::decode_f5_eq_preset_response(&rsp) {
                    snap.eq_preset = preset;
                }
            }
            2 => {
                if let Ok(lr) = gaia::decode_f30_lr_reverse_response(&rsp) {
                    snap.lr_reverse = lr;
                    ble_read_lr_reverse = true;
                }
            }
            3 => {
                if let Ok((enabled, _, _)) = gaia::decode_f14_prompt_tone_response(&rsp) {
                    snap.prompt_tone_muted = !enabled;
                }
            }
            4 => {
                if let Ok(ldac) = gaia::decode_f16_ldac_response(&rsp) {
                    snap.ldac_hires = ldac;
                }
            }
            _ => {}
        }
    }

    Ok(ble_read_lr_reverse)
}

/// 在不支持 `HID 0x26` / `GAIA F31` 原子快照的固件轨道（`Stock125` / `V2Lite`）上，
/// 仅使用 100% 只读指令（BLE `F0`/`F5`/`F14`/`F16`/`F30` 及 `v2-lite` `F23`/`HID 0x30`）组合采集真实设备快照。
///
/// 在 `v2-lite` 非蓝牙背景态（AUX/光纤/同轴）下，固件 `M1 + C1` 守卫放行 `F23` 与严格 4 字节只读 `F0 CORE`
/// （`op ∈ {0x01, 0x04, 0x05}`）并拦截其余 GAIA 指令（`F5`/`F14`/`F16`/`F30` 等回 ATT `0x08`）；
/// 因此优先读取 `F23` 判定真实输入源，一旦确认处于非蓝牙背景态或收到守卫拒绝即优雅跳过非 `F23` 查询，
/// 避免级联快照硬失败。
pub(crate) async fn read_stock_or_lite_snapshot_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    fw_version: &str,
) -> Result<DeviceSnapshot, CoreError> {
    let has_hid = state.hid.is_some();
    let has_ble = state.ble.as_ref().is_some_and(|ble| ble.is_connected());
    if !has_hid && !has_ble {
        return Err(CoreError::NoTransportConnected);
    }

    let default_source = if has_hid {
        InputSource::Usb
    } else {
        InputSource::Bluetooth
    };
    let mut snap = DeviceSnapshot {
        track: caps.track,
        firmware_version: fw_version.to_owned(),
        source: default_source,
        internal_mode: default_source.internal_mode(),
        master_volume: 10,
        muted: false,
        eq_preset: EqPreset::Monitor,
        pre_gain_db: 0.0,
        lr_reverse: false,
        led: LedConfig::default(),
        led_state: None,
        sleep: mm3a_protocol::SleepConfig {
            auto_sleep_enabled: false,
            timeout_sec: 0,
            off_timer_enabled: false,
            off_timer_minutes: 0,
        },
        sample_rate_hz: None,
        ldac_hires: false,
        prompt_tone_muted: false,
        boot_default_source: None,
        usb_keepalive_enabled: false,
        awake: true,
        active_boot_slot: None,
        max_peq_bands: Some(caps.max_peq_bands),
        vu: None,
    };

    let ble_read_lr_reverse =
        if let Some(ble) = state.ble.as_deref().filter(|ble| ble.is_connected()) {
            let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
            populate_stock_or_lite_ble_snapshot(ble, caps, timeout_ms, &mut snap).await?
        } else {
            false
        };

    if !ble_read_lr_reverse
        && let Some(hid) = state.hid.as_deref()
        && caps.supports_hid_lr_reverse
        && let Ok(lr_req) = hid::encode_hid_read(HidCommand::LrReverse, &[])
        && let Some(lr_rsp) = hid_exchange_locked(hid, &lr_req, timing.hid_read_timeout_ms).await?
        && let Ok(lr) = hid::decode_lr_reverse_v2_response(&lr_rsp)
    {
        snap.lr_reverse = lr;
    }

    Ok(snap)
}

pub(crate) async fn read_vu_telemetry_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<StereoVuTelemetry, CoreError> {
    if !caps.supports_hid_snapshot && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "vu_telemetry",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        // 优先查询 v2.1 HID 0x3B（只读遥测，严禁用活跃流 bt_codec 或 bt_link_count 污染配置态开关）。
        let v21_req = hid::encode_vu_telemetry_v21_read()?;
        if let Some(v21_rsp) =
            hid_exchange_locked(hid, &v21_req, timing.hid_read_timeout_ms).await?
        {
            match hid::decode_vu_telemetry_v21_response(&v21_rsp) {
                Ok(vu) => return Ok(vu),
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

    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let req = gaia::f31_get_vu_telemetry();
    let rsp = ble_gaia_exchange_locked(ble, &req, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0A VU_TELEMETRY",
            timeout_ms,
        })?;
    Ok(gaia::decode_f31_vu_telemetry_response(&rsp)?)
}

pub(crate) async fn read_boot_config_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<BootConfig, CoreError> {
    if !caps.supports_hid_boot_config && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "boot_config",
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
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_get_boot_config();
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 BOOT_CONFIG",
            timeout_ms,
        })?;
    Ok(gaia::decode_f31_boot_config_response(&rsp)?)
}

fn check_master_volume_capability(caps: &DeviceCapabilities) -> Result<(), CoreError> {
    if !caps.supports_hid_master_vol && !caps.supports_ble_gaia_f31 {
        if caps.has_stock_pre_gain_flash_wear_bug && !caps.supports_uac_master_vol {
            return Err(CoreError::FlashWearGuardBlocked {
                reason: "原厂 1.2.5 无易失硬件主音量（HID 0x24 / UAC FU2），经 HID 0x23 调音会立即触发 cm_save_page 擦写内置 SPI NOR Flash（ADR-002 / E-06）",
            });
        }
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "master_vol",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    Ok(())
}

/// 通过强类型 [`VolumeCommand`] 统一执行绝对设定、相对步进（`-16..=16`）或仅静音翻转（USB `HID 0x24` / BLE `F31 op 0x04`）。
pub(crate) async fn apply_volume_command_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    cmd: VolumeCommand,
) -> Result<(u8, bool), CoreError> {
    cmd.validate()?;
    check_master_volume_capability(caps)?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_master_vol_command(cmd)?;
        hid_write_locked(hid, &frame).await?;
        let req = hid::encode_hid_read(HidCommand::MasterVol, &[])?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        let (vol, muted, _max) = hid::decode_master_vol_response(&rsp)?;
        return Ok((vol, muted));
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_set_master_vol_command(cmd)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x04 MASTER_VOL",
            timeout_ms,
        })?;
    let (vol, muted, _max) = gaia::decode_f31_master_vol_response(&rsp)?;
    Ok((vol, muted))
}

pub(crate) async fn set_master_volume_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    volume: u8,
    mute: Option<bool>,
) -> Result<(), CoreError> {
    let cmd = VolumeCommand::Absolute {
        level: volume,
        mute: MuteAction::from_opt_bool(mute),
        persistence: switch_persistence_policy(SwitchFeature::MasterVolume).default_mode(),
    };
    let _ = apply_volume_command_locked(state, caps, timing, cmd).await?;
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
            feature: "led_rgb",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_led_ctrl_write(cfg)?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_set_led_ctrl(cfg)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 LED_CTRL",
            timeout_ms,
        })?;
    let _ = gaia::decode_f31_led_ctrl_response(&rsp)?;
    Ok(())
}

pub(crate) async fn set_auto_sleep_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
    persistence: PersistenceMode,
) -> Result<(), CoreError> {
    let resolved =
        switch_persistence_policy(SwitchFeature::AutoSleep).resolve(Some(persistence))?;
    if !caps.supports_hid_auto_sleep && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "auto_sleep",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_auto_sleep_write_with_persistence(enabled, resolved)?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let get_pdu = gaia::f31_get_auto_sleep();
    let get_rsp = ble_gaia_exchange_locked(ble, &get_pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x01 AUTO_SLEEP",
            timeout_ms,
        })?;
    let (_, current_timeout) = gaia::decode_f31_auto_sleep_response(&get_rsp)?;
    let pdu = gaia::f31_set_auto_sleep_with_persistence(enabled, current_timeout, resolved)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 AUTO_SLEEP",
            timeout_ms,
        })?;
    let _ = gaia::decode_f31_auto_sleep_response(&rsp)?;
    Ok(())
}

pub(crate) async fn set_auto_sleep_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
) -> Result<(), CoreError> {
    set_auto_sleep_with_persistence_locked(
        state,
        caps,
        timing,
        enabled,
        switch_persistence_policy(SwitchFeature::AutoSleep).default_mode(),
    )
    .await
}

/// 设置 `v2-full` 自动休眠超时秒数并显式指定持久性模式（USB `HID 0x2A`，纯 BLE `GAIA F31 op 0x02`）。
pub(crate) async fn set_sleep_timeout_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    timeout_sec: u16,
    persistence: PersistenceMode,
) -> Result<(), CoreError> {
    let resolved =
        switch_persistence_policy(SwitchFeature::SleepTimeout).resolve(Some(persistence))?;
    if !caps.supports_hid_auto_sleep && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "auto_sleep",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    let frame = hid::encode_sleep_timeout_write_with_persistence(timeout_sec, resolved)?;
    if let Some(hid) = state.hid.as_deref() {
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    // 纯 BLE 路径先读取当前开关状态，避免 GAIA F31 op 0x02 意外改写 auto_sleep_enabled。
    let get_pdu = gaia::f31_get_auto_sleep();
    let get_rsp = ble_gaia_exchange_locked(ble, &get_pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x01 AUTO_SLEEP",
            timeout_ms,
        })?;
    let (current_enabled, _) = gaia::decode_f31_auto_sleep_response(&get_rsp)?;

    let set_pdu =
        gaia::f31_set_auto_sleep_with_persistence(current_enabled, timeout_sec, resolved)?;
    let set_rsp = ble_gaia_exchange_locked(ble, &set_pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x02 SLEEP_TIMEOUT",
            timeout_ms,
        })?;
    let _ = gaia::decode_f31_auto_sleep_response(&set_rsp)?;
    Ok(())
}

/// 设置 `v2-full` 自动休眠超时秒数（默认持久）。
pub(crate) async fn set_sleep_timeout_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    timeout_sec: u16,
) -> Result<(), CoreError> {
    set_sleep_timeout_with_persistence_locked(
        state,
        caps,
        timing,
        timeout_sec,
        switch_persistence_policy(SwitchFeature::SleepTimeout).default_mode(),
    )
    .await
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

pub(crate) async fn set_boot_config_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    boot_default_source: Option<InputSource>,
    flags_mask: u8,
    flags_val: u8,
    persistence: PersistenceMode,
) -> Result<BootConfig, CoreError> {
    let resolved =
        switch_persistence_policy(SwitchFeature::BootConfig).resolve(Some(persistence))?;
    if !caps.supports_hid_boot_config && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "boot_config",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_boot_config_write_with_persistence(
            boot_default_source,
            flags_mask,
            flags_val,
            resolved,
        )?;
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
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_set_boot_config_with_persistence(
        boot_default_source,
        flags_mask,
        flags_val,
        resolved,
    )?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x09 BOOT_CONFIG",
            timeout_ms,
        })?;
    Ok(gaia::decode_f31_boot_config_response(&rsp)?)
}

pub(crate) async fn set_boot_config_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    boot_default_source: Option<InputSource>,
    flags_mask: u8,
    flags_val: u8,
) -> Result<BootConfig, CoreError> {
    set_boot_config_with_persistence_locked(
        state,
        caps,
        timing,
        boot_default_source,
        flags_mask,
        flags_val,
        switch_persistence_policy(SwitchFeature::BootConfig).default_mode(),
    )
    .await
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

/// 按固件真实能力设置提示音静音与持久性：
/// - `v2-full+`：通过 `boot_config`（`V2_FLAG_PROMPT_TONE_MUTED`, `persist = 0|1`）同步更新 `SYS+0x60` 与 NVRAM，
///   USB 路径额外同步 `HID 0x2B` 运行态音量（零 Flash 磨损），纯 BLE 仅在 `Persistent` 时同步 `F14` 音量；
/// - `Stock125` / `V2Lite`：无 `boot_config` 双模式，USB `HID 0x2B` 仅临时、BLE `F14` 仅持久，不匹配时返回 `UnsupportedByFirmwareTrack`。
pub(crate) async fn set_prompt_tone_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    muted: bool,
    volume: u8,
    persistence: PersistenceMode,
) -> Result<(), CoreError> {
    if state.hid.is_none() && state.ble.is_none() {
        return Err(CoreError::NoTransportConnected);
    }
    if caps.supports_hid_boot_config || caps.supports_ble_gaia_f31 {
        let cur_boot = read_boot_config_locked(state, caps, timing).await?;
        let flag_val = if muted { V2_FLAG_PROMPT_TONE_MUTED } else { 0 };
        let _ = set_boot_config_with_persistence_locked(
            state,
            caps,
            timing,
            cur_boot.boot_default_source,
            V2_FLAG_PROMPT_TONE_MUTED,
            flag_val,
            persistence,
        )
        .await?;
        if let Some(hid) = state.hid.as_deref() {
            // HID 0x2B 仅改运行态 RAM 音量，零 Flash 磨损。
            let frame = hid::encode_prompt_tone_write_stock_hid(muted, volume)?;
            hid_write_locked(hid, &frame).await?;
        } else if persistence == PersistenceMode::Persistent
            && let Some(ble) = state.ble.as_deref()
        {
            let pdu = gaia::f14_set_prompt_tone(!muted, volume, 0)?;
            ble_gaia_write_locked(ble, &pdu).await?;
        }
        return Ok(());
    }

    match persistence {
        PersistenceMode::Temporary => {
            if let Some(hid) = state.hid.as_deref() {
                let frame = hid::encode_prompt_tone_write_stock_hid(muted, volume)?;
                hid_write_locked(hid, &frame).await
            } else {
                Err(CoreError::UnsupportedByFirmwareTrack {
                    feature: "prompt_tone_temporary",
                    required: FirmwareTrack::V2Full,
                    current: caps.track,
                })
            }
        }
        PersistenceMode::Persistent => {
            if let Some(ble) = state.ble.as_deref() {
                let pdu = gaia::f14_set_prompt_tone(!muted, volume, 0)?;
                ble_gaia_write_locked(ble, &pdu).await
            } else {
                Err(CoreError::UnsupportedByFirmwareTrack {
                    feature: "prompt_tone_persistent",
                    required: FirmwareTrack::V2Full,
                    current: caps.track,
                })
            }
        }
    }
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
            feature: "ldac",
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

fn require_hid_for_debug<'a>(
    state: &'a SessionState,
    caps: &DeviceCapabilities,
) -> Result<&'a dyn HidTransport, CoreError> {
    if let Some(hid) = state.hid.as_deref() {
        return Ok(hid);
    }
    if state.ble.is_some() {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "hid_debug_only",
            required: FirmwareTrack::V2Debug,
            current: caps.track,
        });
    }
    Err(CoreError::HidNotConnected)
}

pub(crate) async fn read_lr_balance_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(f32, f32), CoreError> {
    require_v2_full_capability(caps, "lr_balance")?;
    if let Some(hid) = state.hid.as_deref() {
        let req = hid::encode_lr_balance_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        return Ok(hid::decode_lr_balance_response(&rsp)?);
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let req = gaia::f31_get_lr_balance();
    let rsp = ble_gaia_exchange_locked(ble, &req, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0F LR_BALANCE",
            timeout_ms,
        })?;
    Ok(gaia::decode_f31_lr_balance_response(&rsp)?)
}

pub(crate) async fn set_lr_balance_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    left_db: f32,
    right_db: f32,
    persistence: PersistenceMode,
) -> Result<(f32, f32), CoreError> {
    require_v2_full_capability(caps, "lr_balance")?;
    let resolved =
        switch_persistence_policy(SwitchFeature::LrBalance).resolve(Some(persistence))?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_lr_balance_write_with_persistence(left_db, right_db, resolved)?;
        hid_write_locked(hid, &frame).await?;
        // HID 0x3D sub 1 会经 I2C 重写双片 ACM8625S 衰减寄存器，使用专用长超时。
        let timeout_ms = hid_i2c_reinit_timeout_ms(timing);
        let req = hid::encode_lr_balance_read()?;
        let rsp = hid_exchange_locked(hid, &req, timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout { timeout_ms }))?;
        return Ok(hid::decode_lr_balance_response(&rsp)?);
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    // F31 op 0x0F LR_BALANCE 写后会经 I2C 重写双片 ACM8625S 衰减寄存器，配置专用长超时。
    let timeout_ms = ble_i2c_reinit_timeout_ms(timing);
    let pdu = gaia::f31_set_lr_balance_with_persistence(left_db, right_db, resolved)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0F LR_BALANCE",
            timeout_ms,
        })?;
    Ok(gaia::decode_f31_lr_balance_response(&rsp)?)
}

pub(crate) async fn set_mono_downmix_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
) -> Result<bool, CoreError> {
    require_v2_full_capability(caps, "mono_downmix")?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_mono_downmix_write(enabled)?;
        hid_write_locked(hid, &frame).await?;
        // HID 0x3D sub 2 会触发双 ACM8625S I2C 重初始化，读回必须使用专用长超时（>= 1,200 ms）。
        let timeout_ms = hid_i2c_reinit_timeout_ms(timing);
        let req = hid::encode_mono_downmix_read()?;
        let rsp = hid_exchange_locked(hid, &req, timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout { timeout_ms }))?;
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
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    // 关闭单声道下混会触发 v2_acm_reinit_with_bal 重刷双片 ACM8625S 全部 1,845 对 I2C 寄存器。
    let timeout_ms = ble_i2c_reinit_timeout_ms(timing);
    let pdu = gaia::f31_set_mono_downmix(enabled)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0F MONO_DOWNMIX",
            timeout_ms,
        })?;
    let actual = gaia::decode_f31_mono_downmix_response(&rsp)?;
    if actual != enabled {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "GAIA F31 op 0x0F MONO_DOWNMIX",
            expected: enabled.to_string(),
            actual: actual.to_string(),
        });
    }
    Ok(actual)
}

pub(crate) async fn set_bt_game_mode_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
    persistence: PersistenceMode,
) -> Result<(bool, u16), CoreError> {
    require_v2_full_capability(caps, "bt_game_mode")?;
    let resolved =
        switch_persistence_policy(SwitchFeature::BtGameMode).resolve(Some(persistence))?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_game_mode_write_with_persistence(enabled, resolved)?;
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
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_set_bt_game_mode_with_persistence(enabled, resolved)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0B BT_GAME_MODE",
            timeout_ms,
        })?;
    let (actual, latency_ms) = gaia::decode_f31_bt_game_mode_response(&rsp)?;
    if actual != enabled {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "GAIA F31 op 0x0B BT_GAME_MODE",
            expected: enabled.to_string(),
            actual: actual.to_string(),
        });
    }
    Ok((actual, latency_ms))
}

pub(crate) async fn set_bt_game_mode_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
) -> Result<(bool, u16), CoreError> {
    set_bt_game_mode_with_persistence_locked(
        state,
        caps,
        timing,
        enabled,
        switch_persistence_policy(SwitchFeature::BtGameMode).default_mode(),
    )
    .await
}

/// 远程进入蓝牙配对模式（USB `HID 0x3C sub 2` / 纯 BLE `GAIA F31 op 0x0C`）。
///
/// 注意（Guard v2 约束）：在非蓝牙输入源背景态下，纯 BLE `F31 op 0x0C` 会被固件 Guard v2
/// 拒绝（ATT `0x08`）；调用方需先切换至蓝牙输入源，或改经 USB `HID 0x3C` 执行。
pub(crate) async fn bt_enter_pairing_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    require_v2_full_capability(caps, "bt_advanced_ctrl")?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_enter_pairing()?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_bt_enter_pairing()?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0C BT_ENTER_PAIRING",
            timeout_ms,
        })?;
    gaia::decode_f31_ack_response(&rsp, gaia_ops::F31_BT_ENTER_PAIRING)?;
    Ok(())
}

/// 不关机清除蓝牙配对表 PDL（USB `HID 0x3C sub 3` / 纯 BLE `GAIA F31 op 0x0D`）。
///
/// 注意（Guard v2 约束）：在非蓝牙输入源背景态下，纯 BLE `F31 op 0x0D` 会被固件 Guard v2
/// 拒绝（ATT `0x08`）；调用方需先切换至蓝牙输入源，或改经 USB `HID 0x3C` 执行。
pub(crate) async fn bt_clear_pdl_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    require_v2_full_capability(caps, "bt_advanced_ctrl")?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_clear_pdl()?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_bt_clear_pdl()?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0D BT_CLEAR_PDL",
            timeout_ms,
        })?;
    gaia::decode_f31_ack_response(&rsp, gaia_ops::F31_BT_CLEAR_PDL)?;
    Ok(())
}

/// Fail-Closed 查询设备真实 LDAC 配置开关状态：
/// 严禁根据活跃音频流 `vu.bt_codec` 推断，依次优先查询 `HID 0x3C sub 4`、`GAIA F31 op 0x0E`、
/// `HID 0x26` / `GAIA F31 op 0x07` 的 `ldac_hires` 及 `GAIA F16 GET`，无法确认时 Fail-Closed 返回 `true`。
///
/// 注意（Guard v2 约束）：若纯 BLE 路径查询 `F31 op 0x0E` 收到 Guard v2 非蓝牙背景态拒绝
/// （ATT `0x08`），绝不静默吞错，直接向上透传强类型错误提示切换至蓝牙输入源或改走 USB `HID 0x3C`。
async fn resolve_ldac_enabled_fail_closed(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<bool, CoreError> {
    if let Some(known) = state.ldac_enabled {
        return Ok(known);
    }
    // 1. 优先查 USB HID 0x3C sub 4 ([0x04, multipoint_en, ldac_en])。
    if let Some(hid) = state.hid.as_deref()
        && let Ok(req) = hid::encode_bt_multipoint_labs_read()
        && let Ok(Some(rsp)) = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms).await
        && let Ok((_mp, ldac_forced_off)) = hid::decode_bt_multipoint_labs_response(&rsp)
    {
        let ldac_on = !ldac_forced_off;
        state.ldac_enabled = Some(ldac_on);
        return Ok(ldac_on);
    }
    // 2. 其次查 BLE GAIA F31 op 0x0E ([multipoint_en, ldac_forced_off])；
    //    若遇 Guard v2 非蓝牙背景态拒绝（ATT 0x08），严禁静默吞错。
    let ble_timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    if let Some(ble) = state.ble.as_deref()
        && caps.supports_ble_gaia_f31
    {
        let req = gaia::f31_get_bt_multipoint_labs();
        match ble_gaia_exchange_locked(ble, &req, ble_timeout_ms).await {
            Ok(Some(rsp)) => {
                if let Ok((_mp, ldac_forced_off)) =
                    gaia::decode_f31_bt_multipoint_labs_response(&rsp)
                {
                    let ldac_on = !ldac_forced_off;
                    state.ldac_enabled = Some(ldac_on);
                    return Ok(ldac_on);
                }
            }
            Err(err) if err.is_ble_guard_non_bt_rejected() => return Err(err),
            _ => {}
        }
    }
    // 3. 再次查 HID 0x26 / BLE F31 op 0x07 原子快照的 ldac_hires 字段。
    if let Ok(snap) = read_v2_snapshot_locked(state, caps, timing, "unknown").await {
        state.ldac_enabled = Some(snap.ldac_hires);
        return Ok(snap.ldac_hires);
    }
    // 4. 若仅 BLE 在线且支持 F16，尝试读取 F16 LDAC 配置态。
    if let Some(ble) = state.ble.as_deref()
        && caps.supports_ble_gaia_f16
    {
        let req = gaia::f16_get_ldac();
        if let Ok(Some(rsp)) = ble_gaia_exchange_locked(ble, &req, ble_timeout_ms).await
            && let Ok(on) = gaia::decode_f16_ldac_response(&rsp)
        {
            state.ldac_enabled = Some(on);
            return Ok(on);
        }
    }
    // 无法确认时按 Fail-Closed 默认视为 LDAC 已开启。
    Ok(true)
}

pub(crate) async fn set_multipoint_labs_with_persistence_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
    acknowledge_labs_risk: bool,
    disable_ldac_automatically: bool,
    persistence: PersistenceMode,
) -> Result<(bool, bool), CoreError> {
    require_v2_full_capability(caps, "bt_multipoint_labs")?;
    let resolved =
        switch_persistence_policy(SwitchFeature::MultipointLabs).resolve(Some(persistence))?;
    if state.hid.is_none() && state.ble.is_none() {
        return Err(CoreError::NoTransportConnected);
    }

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
        let frame = hid::encode_bt_multipoint_labs_write_with_persistence(
            enabled,
            force_disable_ldac,
            resolved,
        )?;
        hid_write_locked(hid, &frame).await?;
        let req = hid::encode_bt_multipoint_labs_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        hid::decode_bt_multipoint_labs_response(&rsp)?
    } else {
        let ble = state
            .ble
            .as_deref()
            .ok_or(CoreError::NoTransportConnected)?;
        let pdu = gaia::f31_set_bt_multipoint_labs_with_persistence(
            enabled,
            force_disable_ldac,
            resolved,
        )?;
        let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
        let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F31 op 0x0E BT_MULTIPOINT_LABS",
                timeout_ms,
            })?;
        gaia::decode_f31_bt_multipoint_labs_response(&rsp)?
    };

    state.multipoint_labs_enabled = result.0;
    if result.0 {
        state.ldac_enabled = Some(false);
    }
    Ok(result)
}

pub(crate) async fn set_multipoint_labs_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
    acknowledge_labs_risk: bool,
    disable_ldac_automatically: bool,
) -> Result<(bool, bool), CoreError> {
    set_multipoint_labs_with_persistence_locked(
        state,
        caps,
        timing,
        enabled,
        acknowledge_labs_risk,
        disable_ldac_automatically,
        switch_persistence_policy(SwitchFeature::MultipointLabs).default_mode(),
    )
    .await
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

/// 委托 `mm3a_protocol::apo` 按设备段数上限（`1..=18`）导入 Equalizer APO / REW 文本，输出严格钳位 `PRE_GAIN <= 0.0 dB` 的配置。
pub(crate) fn import_apo_safe_with_limit(
    text: &str,
    max_bands: usize,
) -> Result<ImportedApoPeq, CoreError> {
    if text.trim().is_empty() {
        return Err(CoreError::invalid_input(
            "apo.text",
            "Equalizer APO / REW 文本不能为空",
        ));
    }
    let doc = parse_apo_peq_with_limit(text, max_bands)?;
    let (bands, safe_pre_gain_db) = doc.to_safe_mm3a_peq_with_limit(max_bands)?;
    Ok(ImportedApoPeq {
        original_preamp_db: doc.preamp_db,
        safe_pre_gain_db: clamp_pre_gain_db(safe_pre_gain_db),
        bands,
    })
}

/// 委托 `mm3a_protocol::apo` 导出 Equalizer APO / REW 兼容文本（支持 `1..=18` 段），并对前置增益执行 `<= 0.0 dB` 安全钳位。
pub(crate) fn export_apo_safe(
    bands: &[PeqBand],
    preamp_db: Option<f32>,
) -> Result<String, CoreError> {
    if bands.is_empty() || bands.len() > PEQ_BAND_COUNT_MAX {
        return Err(CoreError::InvalidPeqBandCount {
            expected: PEQ_BAND_COUNT_MAX,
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

async fn read_debug_agent_status_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<DebugAgentStatus, CoreError> {
    let req = hid::encode_debug_agent_arm_read()?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    Ok(hid::decode_debug_agent_arm_response(&rsp)?)
}

async fn ensure_debug_agent_armed_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<DebugAgentStatus, CoreError> {
    let status = read_debug_agent_status_hid(hid, timing).await?;
    if status.armed {
        return Ok(status);
    }
    let arm_frame = hid::encode_debug_agent_arm_write(true)?;
    hid_write_locked(hid, &arm_frame).await?;
    let after = read_debug_agent_status_hid(hid, timing).await?;
    if !after.armed {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "HID 0x3E DEBUG_AGENT_ARM",
            expected: "true".to_owned(),
            actual: "false".to_owned(),
        });
    }
    Ok(after)
}

pub(crate) async fn debug_agent_status_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<DebugAgentStatus, CoreError> {
    require_v2_debug_capability(caps, "debug_agent")?;
    let hid = require_hid_for_debug(state, caps)?;
    read_debug_agent_status_hid(hid, timing).await
}

pub(crate) async fn debug_agent_arm_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    armed: bool,
) -> Result<DebugAgentStatus, CoreError> {
    require_v2_debug_capability(caps, "debug_agent")?;
    let hid = require_hid_for_debug(state, caps)?;
    let frame = hid::encode_debug_agent_arm_write(armed)?;
    hid_write_locked(hid, &frame).await?;
    let status = read_debug_agent_status_hid(hid, timing).await?;
    if status.armed != armed {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "HID 0x3E DEBUG_AGENT_ARM",
            expected: armed.to_string(),
            actual: status.armed.to_string(),
        });
    }
    Ok(status)
}

pub(crate) async fn debug_agent_ring_log_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<DebugRingLog, CoreError> {
    require_v2_debug_capability(caps, "debug_agent")?;
    let hid = require_hid_for_debug(state, caps)?;
    let req = hid::encode_debug_agent_ring_log_read()?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::debug_guard_violation(
            "HID 0x3E 调试代理处于休眠态（未武装）或读取环形日志无响应，请先经 HID 0x3E sub 0 武装",
        ))?;
    Ok(hid::decode_debug_agent_ring_log_response(&rsp)?)
}

pub(crate) async fn debug_agent_ram_peek_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    addr: u32,
    len: u8,
) -> Result<Vec<u8>, CoreError> {
    require_v2_debug_capability(caps, "debug_agent")?;
    let hid = require_hid_for_debug(state, caps)?;
    let req = hid::encode_debug_agent_ram_peek(addr, len)?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::debug_guard_violation(
            "HID 0x3E 调试代理处于休眠态（未武装）或地址被固件白名单拒绝",
        ))?;
    Ok(hid::decode_debug_agent_ram_peek_response(&rsp, len)?)
}

async fn peek_window_bytes_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
    base_addr: u32,
    size_bytes: usize,
) -> Result<Vec<u8>, CoreError> {
    let mut out = Vec::with_capacity(size_bytes);
    let max_chunk = usize::from(HID_DEBUG_AGENT_PEEK_MAX_LEN);
    let mut offset = 0_usize;
    while offset < size_bytes {
        let remaining = size_bytes - offset;
        let chunk_len = remaining.min(max_chunk);
        #[allow(clippy::cast_possible_truncation)]
        let chunk_len_u8 = chunk_len as u8;
        #[allow(clippy::cast_possible_truncation)]
        let addr = base_addr.saturating_add(offset as u32);
        let req = hid::encode_debug_agent_ram_peek(addr, chunk_len_u8)?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        let bytes = hid::decode_debug_agent_ram_peek_response(&rsp, chunk_len_u8)?;
        out.extend_from_slice(&bytes);
        offset += chunk_len;
    }
    Ok(out)
}

pub(crate) async fn debug_acm_i2c_read_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    req: AcmI2cReadRequest,
) -> Result<AcmI2cReadResult, CoreError> {
    require_v2_debug_capability(caps, "acm_i2c_debug")?;
    validate_acm_i2c_read(req.chip_addr, req.page, req.reg, usize::from(req.len))?;

    let hid = require_hid_for_debug(state, caps)?;
    // 先经 HID 0x3E sub 0 确认/激活调试代理武装。
    let _ = ensure_debug_agent_armed_hid(hid, timing).await?;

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
    timing: ControllerTiming,
    req: &AcmI2cWriteRequest,
) -> Result<AcmI2cWriteResult, CoreError> {
    require_v2_debug_capability(caps, "acm_i2c_debug")?;
    validate_acm_i2c_write_request(req)?;

    let hid = require_hid_for_debug(state, caps)?;
    // 先经 HID 0x3E sub 0 确认/激活调试代理武装，并记录写前环日志游标。
    let arm_status = ensure_debug_agent_armed_hid(hid, timing).await?;
    let head_before = arm_status.ring_head;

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

    // 写后闭环核验：读取 HID 0x3E sub 1 校验本次写入推进的环日志窗口内出现 0xD1 且无 0xDE/0xDF，
    // 兼容并发到达的 C15 EP0 事件（0xC1..0xC4/0xCE）排在 0xD1 之后，避免误报写失败。
    let ring_req = hid::encode_debug_agent_ring_log_read()?;
    let ring_rsp = hid_exchange_locked(hid, &ring_req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let ring = hid::decode_debug_agent_ring_log_response(&ring_rsp)?;
    if ring.head == head_before {
        return Err(CoreError::debug_guard_violation(
            "ACM8625S I2C 写入未产生固件环日志记录（调试代理可能已被解除武装），拒绝上报成功",
        ));
    }
    let ring_len = HID_DEBUG_AGENT_RING_LOG_LEN;
    let start = usize::from(head_before) % ring_len;
    let end = usize::from(ring.head) % ring_len;
    let delta = (end + ring_len - start) % ring_len;
    let window_len = if delta == 0 { ring_len } else { delta };
    let mut saw_write = false;
    let mut saw_nack = false;
    let mut saw_block = false;
    for offset in 0..window_len {
        let slot = (start + offset) % ring_len;
        match ring.entries[slot] {
            V2_DBG_EVT_I2C_WRITE => saw_write = true,
            V2_DBG_EVT_I2C_NACK => saw_nack = true,
            V2_DBG_EVT_I2C_BLOCK => saw_block = true,
            _ => {}
        }
    }
    if saw_nack {
        return Err(CoreError::acm_i2c_nack(req.chip_addr, req.page, req.reg));
    }
    if saw_block {
        return Err(CoreError::debug_guard_violation(format!(
            "固件 C10 硬安全护栏拦截了 ACM8625S I2C 写入（环日志事件 0xDF，chip=0x{:02X}, page=0x{:02X}, reg=0x{:02X}）",
            req.chip_addr, req.page, req.reg
        )));
    }
    if saw_write {
        return Ok(AcmI2cWriteResult {
            chip_addr: req.chip_addr,
            page: req.page,
            reg: req.reg,
            bytes_written: req.data.len(),
            audited: true,
        });
    }
    let latest_idx = (end + ring_len - 1) % ring_len;
    Err(CoreError::ReadbackVerificationFailed {
        field: "HID 0x3E RING_LOG",
        expected: format!("0x{V2_DBG_EVT_I2C_WRITE:02X}"),
        actual: format!("0x{:02X}", ring.entries[latest_idx]),
    })
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn debug_ram_snapshot_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    regions: &[RamSnapshotRegion],
) -> Result<RamSnapshotResult, CoreError> {
    require_v2_debug_capability(caps, "debug_ram_snapshot")?;
    let hid = require_hid_for_debug(state, caps)?;

    let selected = normalize_ram_snapshot_regions(regions);
    let snapshot = read_v2_snapshot_locked(state, caps, timing, "v2-debug").await?;
    let vu = read_vu_telemetry_locked(state, caps, timing).await?;

    let _ = ensure_debug_agent_armed_hid(hid, timing).await?;

    // 关键时序保护：若请求包含 RingLog，必须在任何 HID 0x3E sub 2 RAM peek 之前优先读取，
    // 防止 sub 2 自动推入的 0xE2 冲刷掉前序 5 B 环形日志，随后再按原请求顺序回填 entries。
    let pre_read_ring_log = if selected.contains(&RamSnapshotRegion::RingLog) {
        let req = hid::encode_debug_agent_ring_log_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        let ring = hid::decode_debug_agent_ring_log_response(&rsp)?;
        let mut raw = Vec::with_capacity(1 + ring.entries.len());
        raw.push(ring.head);
        raw.extend_from_slice(&ring.entries);
        Some((bytes_to_hex(&raw), ring))
    } else {
        None
    };

    let mut entries = Vec::with_capacity(selected.len());
    for region in selected {
        let (base_addr, size_bytes) = region.memory_window();
        let (raw_hex, ring_log_opt) = if region == RamSnapshotRegion::RingLog {
            match pre_read_ring_log {
                Some((ref hex, ring)) => (Some(hex.clone()), Some(ring)),
                None => (None, None),
            }
        } else {
            let raw = peek_window_bytes_hid(hid, timing, base_addr, size_bytes).await?;
            (Some(bytes_to_hex(&raw)), None)
        };

        let summary = match region {
            RamSnapshotRegion::V2CfgRam => json!({
                "autoSleepEnabled": snapshot.sleep.auto_sleep_enabled,
                "sleepTimeoutSec": snapshot.sleep.timeout_sec,
                "lrReverse": snapshot.lr_reverse,
                "ledMode": snapshot.led.effective_mode(),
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
                "ringHead": ring_log_opt.map(|r| r.head),
                "ringEntriesHex": ring_log_opt.map(|r| bytes_to_hex(&r.entries)),
                "ringEvents": ring_log_opt.map(|r| {
                    r.chronological_entries()
                        .into_iter()
                        .map(|(slot, raw, evt)| {
                            json!({
                                "slot": slot,
                                "rawByte": raw,
                                "rawHex": format!("0x{raw:02X}"),
                                "category": evt.category(),
                                "name": evt.code_name(),
                                "event": evt,
                            })
                        })
                        .collect::<Vec<_>>()
                }),
            }),
        };

        entries.push(RamSnapshotEntry {
            region,
            base_addr,
            size_bytes,
            summary,
            raw_hex,
        });
    }

    Ok(RamSnapshotResult {
        track: caps.track,
        regions: entries,
    })
}
