//! 多段 `PEQ`、`PRE_GAIN` 磨损防护、AutoEQ 与 Equalizer APO 导入/导出命令实现。

use std::time::Duration;

use mm3a_protocol::constants::{
    PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{
    ApoPeqDocument, AutoEqOptions, AutoEqSolution, DeviceCapabilities, EqPreset, FrPoint,
    HidCommand, PeqBand, ProtocolError, TargetCurveProfile, clamp_pre_gain_db,
    encode_pre_gain_q88_strict, format_apo_text, gaia, hid, parse_apo_peq_with_limit,
    pre_gain_readback_matches, q88_to_db, recommended_pre_gain_db, solve_autoeq,
};
use mm3a_transport::{HidTransport, TransportError};
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use super::try_failover_hid_to_ble;
use crate::error::{CoreError, TransportChannel};
use crate::probe::ble_mandatory_read_timeout_ms;
use crate::session::{
    ControllerTiming, SessionState, ble_gaia_exchange_locked, ble_gaia_write_exchange_locked,
    ble_gaia_write_locked, hid_exchange_locked, hid_write_locked,
};

/// 纯 BLE 多段 PEQ 写入中间帧（含越过触发 `stock_eq_apply` 的第 8 段 `index=7`）的防削波预闪避基线（dB）。
const BLE_PEQ_DUCK_PRE_GAIN_DB: f32 = -24.0;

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
    // 前置校验 dB 合法性与传输存在性，避免非法参数或纯 BLE 报错消耗原厂磨损限频窗口。
    let _ = encode_pre_gain_q88_strict(db)?;
    if state.hid.is_none() {
        return Err(CoreError::HidNotConnected);
    }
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
    if state.hid.is_none() {
        return Err(CoreError::HidNotConnected);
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

async fn read_all_peq_bands_hid(
    hid: &dyn HidTransport,
    max_bands: usize,
    timing: ControllerTiming,
) -> Result<Vec<PeqBand>, CoreError> {
    let mut bands = Vec::with_capacity(max_bands);
    for idx in 0..max_bands {
        if idx > 0 && timing.peq_read_gap_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.peq_read_gap_ms)).await;
        }
        #[allow(clippy::cast_possible_truncation)]
        let req = hid::encode_peq_band_read(idx as u8)?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        bands.push(hid::decode_peq_band_response(&rsp)?);
    }
    Ok(bands)
}

/// 按设备真实 `caps.max_peq_bands`（`8` 或 `18`）读取全部硬件 `PEQ` 频段（支持 USB `HID 0x09` 与 BLE `F5 0x0A05 page=0/1`）。
pub(crate) async fn read_all_peq_bands_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<Vec<PeqBand>, CoreError> {
    let max_bands = usize::from(caps.max_peq_bands).clamp(PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX);
    if let Some(hid) = state.hid.as_deref() {
        match read_all_peq_bands_hid(hid, max_bands, timing).await {
            Ok(bands) => return Ok(bands),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f5,
                    &err,
                    "read_all_peq_bands",
                ) => {}
            Err(err) => return Err(err),
        }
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

/// 校验频段索引无重复、严格顺序覆盖 `0..bands.len()`，
/// 并将 `0..7` 共享槽位的 `Off` 及空槽归一化为安全平直 `Peaking 1000 Hz, Q=0.75, 0.0 dB`（勘误 E-20），
/// 仅 `8..17` 扩展槽位空槽补齐为 `PeqBand::off(idx)` 至 `max_bands`。
fn validate_and_pad_peq_bands(
    bands: &[PeqBand],
    max_bands: usize,
) -> Result<Vec<PeqBand>, CoreError> {
    #[allow(clippy::cast_possible_truncation)]
    let max_bands_u8 = max_bands as u8;
    if bands.is_empty() || bands.len() > max_bands {
        return Err(CoreError::InvalidPeqBandCount {
            expected: max_bands,
            actual: bands.len(),
        });
    }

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
        full_bands.push(mm3a_protocol::types::sanitize_band_for_stock_shared_slot(
            band,
        ));
    }
    for idx in full_bands.len()..max_bands {
        #[allow(clippy::cast_possible_truncation)]
        full_bands.push(mm3a_protocol::types::sanitize_band_for_stock_shared_slot(
            &PeqBand::off(idx as u8),
        ));
    }
    Ok(full_bands)
}

fn compute_final_pre_gain_db(
    full_bands: &[PeqBand],
    sample_rate_hz: f64,
    override_pre_gain_db: Option<f32>,
) -> f32 {
    let auto_headroom_db =
        recommended_pre_gain_db(full_bands, sample_rate_hz).clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);
    let raw_final_pre_gain = match override_pre_gain_db {
        Some(user_pg) => auto_headroom_db.min(user_pg),
        None => auto_headroom_db,
    }
    .clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);
    if raw_final_pre_gain == 0.0 {
        0.0
    } else {
        raw_final_pre_gain
    }
}

enum UsbPeqWriteOutcome {
    Done(f32),
    /// 中途频段写入失败但 HID 仍存活并已将 `PRE_GAIN` 安全回滚至写前值，不得误驱逐存活 HID。
    RolledBackOnLiveHid(CoreError),
    /// HID 通道已僵死/断连（或回滚写同样失败），允许上层透明驱逐 HID 并切至健康 BLE 完成写入。
    HidTransportFailed(CoreError),
}

async fn apply_peq_bands_usb(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    full_bands: &[PeqBand],
    final_pre_gain_db: f32,
    persist: bool,
) -> Result<UsbPeqWriteOutcome, CoreError> {
    let mut encoded_bands = Vec::with_capacity(full_bands.len());
    for band in full_bands {
        encoded_bands.push(hid::encode_peq_band_write(band)?);
    }

    check_and_record_stock_wear_guard(state, caps, PreGainWritePurpose::PeqHeadroom, timing)?;
    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;

    if caps.has_stock_pre_gain_flash_wear_bug {
        // 原厂 Stock125 收到 HID 0x23 会立即 msg 0x794 落盘 Flash，严禁写入 -128.0 dB 闪避，
        // 否则会造成 3 次 Flash 擦写并在中途拔线/超时时留下永久静音砖。
        if let Err(err) = write_pre_gain_and_reconcile(hid, final_pre_gain_db, timing).await {
            return Ok(UsbPeqWriteOutcome::HidTransportFailed(err));
        }
        for band_frame in &encoded_bands {
            if let Err(err) = hid_write_locked(hid, band_frame).await {
                return Ok(UsbPeqWriteOutcome::HidTransportFailed(err));
            }
            if timing.peq_band_delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(timing.peq_band_delay_ms)).await;
            }
        }
        return Ok(UsbPeqWriteOutcome::Done(final_pre_gain_db));
    }

    // 进入闪避前读取当前 PRE_GAIN，超时立即中止而非假定 0 dB，防止异常回滚触发突然爆响。
    let prev_pre_gain_db = {
        let read_req = hid::encode_hid_read(HidCommand::PreGain, &[])?;
        match hid_exchange_locked(hid, &read_req, timing.hid_read_timeout_ms).await {
            Ok(Some(buf)) => {
                let q88 = hid::decode_pre_gain_response(&buf)?;
                q88_to_db(q88).clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB)
            }
            Ok(None) => {
                return Ok(UsbPeqWriteOutcome::HidTransportFailed(
                    CoreError::transport_on(
                        TransportChannel::Hid,
                        TransportError::Timeout {
                            timeout_ms: timing.hid_read_timeout_ms,
                        },
                    ),
                ));
            }
            Err(err) => return Ok(UsbPeqWriteOutcome::HidTransportFailed(err)),
        }
    };

    let duck_frame = hid::encode_pre_gain_write(PRE_GAIN_MIN_DB)?;
    if let Err(err) = hid_write_locked(hid, &duck_frame).await {
        return Ok(UsbPeqWriteOutcome::HidTransportFailed(err));
    }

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
        // 中途失败：尽力恢复进入前的 PRE_GAIN，绝不将音箱留在 -128 dB 永久静音态；
        // 若恢复写成功则表明 HID 仍存活，返回 RolledBackOnLiveHid 保持回滚契约。
        let restore_ok = if let Ok(restore_prev) = hid::encode_pre_gain_write(prev_pre_gain_db) {
            hid_write_locked(hid, &restore_prev).await.is_ok()
        } else {
            false
        };
        return Ok(if restore_ok {
            UsbPeqWriteOutcome::RolledBackOnLiveHid(err)
        } else {
            UsbPeqWriteOutcome::HidTransportFailed(err)
        });
    }

    if let Err(err) = write_pre_gain_and_reconcile(hid, final_pre_gain_db, timing).await {
        // 写回余量或读回对账失败时同样恢复进入前的 PRE_GAIN，绝不遗留 -128 dB 静音态。
        let restore_ok = if let Ok(restore_prev) = hid::encode_pre_gain_write(prev_pre_gain_db) {
            hid_write_locked(hid, &restore_prev).await.is_ok()
        } else {
            false
        };
        return Ok(if restore_ok {
            UsbPeqWriteOutcome::RolledBackOnLiveHid(err)
        } else {
            UsbPeqWriteOutcome::HidTransportFailed(err)
        });
    }

    if persist && caps.supports_explicit_flash_save {
        let save_eq = hid::encode_hid_write(HidCommand::EqSaveFlash, &[])?;
        if let Err(err) = hid_write_locked(hid, &save_eq).await {
            return Ok(UsbPeqWriteOutcome::HidTransportFailed(err));
        }
        if timing.flash_commit_settle_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.flash_commit_settle_ms)).await;
        }
    }

    Ok(UsbPeqWriteOutcome::Done(final_pre_gain_db))
}

async fn apply_peq_bands_ble(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    full_bands: &[PeqBand],
    final_pre_gain_db: f32,
    persist: bool,
) -> Result<f32, CoreError> {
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
    let mut encoded_pdus = Vec::with_capacity(full_bands.len());
    for (idx, band) in full_bands.iter().enumerate() {
        let frame_pre_gain_db = if idx == last_idx {
            final_pre_gain_db
        } else {
            ble_duck_pre_gain_db
        };
        encoded_pdus.push(gaia::f5_set_peq_band_ext(band, frame_pre_gain_db, false)?);
    }
    for (idx, pdu) in encoded_pdus.iter().enumerate() {
        if let Err(err) = ble_gaia_write_locked(ble, pdu).await {
            // 18 段 V2Full/V2Debug 写至 index=7 时固件已以预闪避余量（<= -24 dB）触发 stock_eq_apply；
            // 若后续扩展段（idx > 7）遇到非断连错误且链路仍在线，尽力补发 apply_now=true 恢复 PRE_GAIN。
            if idx >= PEQ_BAND_COUNT
                && ble.is_connected()
                && let Some(anchor_band) = full_bands.get(idx - 1)
                && let Ok(restore_pdu) =
                    gaia::f5_set_peq_band_ext(anchor_band, final_pre_gain_db, true)
            {
                let _ = ble_gaia_write_locked(ble, &restore_pdu).await;
            }
            return Err(err);
        }
        if timing.peq_band_delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.peq_band_delay_ms)).await;
        }
    }
    if persist && caps.supports_ble_gaia_f31 && caps.supports_explicit_flash_save {
        let save_pdu = gaia::f31_eq_save_flash();
        let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
        let rsp = ble_gaia_write_exchange_locked(ble, &save_pdu, timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F31 op 0x10 EQ_SAVE_FLASH",
                timeout_ms,
            })?;
        gaia::decode_f31_eq_save_flash_response(&rsp)?;
        if timing.flash_commit_settle_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.flash_commit_settle_ms)).await;
        }
    } else if !caps.supports_ble_gaia_f31 {
        // 原厂 Stock125 / V2Lite 的 GAIA F5 0x0A06 写到 Band 7 后不会改写 EQ_ACTIVE (0xF3)，
        // 必须补发 F5 0x0A03 0x3F 激活 CustomPeq，确保硬件真实状态与 UI 一致。
        let activate_pdu = gaia::f5_set_eq_preset(EqPreset::CustomPeq);
        let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
        let rsp = ble_gaia_write_exchange_locked(ble, &activate_pdu, timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F5 EQ_PRESET (CustomPeq)",
                timeout_ms,
            })?;
        gaia::decode_f5_set_eq_preset_ack_response(&rsp)?;
        if timing.eq_preset_settle_ms > 0 {
            tokio::time::sleep(Duration::from_millis(timing.eq_preset_settle_ms)).await;
        }
    }
    Ok(final_pre_gain_db)
}

/// 按官方 `duckPreGainOnEqWrite` 防爆音规程与真实设备能力 `caps.max_peq_bands`（`8` 或 `18`）写入 `PEQ`：
/// 1. 接受 `1..=max_peq_bands` 段顺序频段，并确定性补齐未用槽位为 `PeqBand::off(idx)` 至 `max_peq_bands`（彻底清除旧 18 段残留）；
/// 2. 统一计算最终防削波余量 `final_pre_gain = auto_headroom_db.min(override_pre_gain_db).clamp(-128.0, 0.0)`；
/// 3. USB 路径：在 `Stock125` 下强守磨损限频，读原 `PRE_GAIN` → 压低至 `-128.0 dB` → 写入全量 `0..max_peq_bands`（任一段失败自动恢复）→ 在单次 `HID 0x01` 刷盘**之前**写入并回读对账 `final_pre_gain`；
/// 4. BLE 路径：前 `max_bands - 1` 段（尤其越过触发固件 `stock_eq_apply` 的第 8 段 `index=7` 期间）携带保守防削波预闪避值，末段恢复最终 `final_pre_gain`，`persist` 时发送单次 `F31 op 0x10` 刷盘。
pub(crate) async fn apply_peq_bands_with_pre_gain_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    bands: &[PeqBand],
    sample_rate_hz: f64,
    override_pre_gain_db: Option<f32>,
    persist: bool,
) -> Result<f32, CoreError> {
    if !sample_rate_hz.is_finite() || !(8_000.0..=384_000.0).contains(&sample_rate_hz) {
        return Err(CoreError::invalid_input(
            "sample_rate_hz",
            format!("采样率必须为有限数值且位于 [8000, 384000] Hz，实际为 {sample_rate_hz}"),
        ));
    }
    if let Some(user_pg) = override_pre_gain_db {
        let _ = encode_pre_gain_q88_strict(user_pg)?;
    }

    let max_bands = usize::from(caps.max_peq_bands).clamp(PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX);
    let full_bands = validate_and_pad_peq_bands(bands, max_bands)?;
    let final_pre_gain_db =
        compute_final_pre_gain_db(&full_bands, sample_rate_hz, override_pre_gain_db);

    if state.hid.is_some() {
        match apply_peq_bands_usb(state, caps, timing, &full_bands, final_pre_gain_db, persist)
            .await?
        {
            UsbPeqWriteOutcome::Done(pg) => return Ok(pg),
            UsbPeqWriteOutcome::HidTransportFailed(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f5,
                    &err,
                    "apply_peq_bands",
                ) => {}
            UsbPeqWriteOutcome::RolledBackOnLiveHid(err)
            | UsbPeqWriteOutcome::HidTransportFailed(err) => return Err(err),
        }
    }

    apply_peq_bands_ble(state, caps, timing, &full_bands, final_pre_gain_db, persist).await
}

pub(crate) async fn set_eq_preset_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    preset: EqPreset,
) -> Result<(), CoreError> {
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_eq_active_write(preset)?;
        match hid_write_locked(hid, &frame).await {
            Ok(()) => {
                if timing.eq_preset_settle_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(timing.eq_preset_settle_ms)).await;
                }
                return Ok(());
            }
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f5,
                    &err,
                    "set_eq_preset",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f5_set_eq_preset(preset);
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let rsp = ble_gaia_write_exchange_locked(ble, &pdu, timeout_ms)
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
