//! `BLE FF15 OTA` 刷前实时输入源核验与回滚前 NVRAM 安全清洗（勘误 E-20 / FG-01 / CRIT-04）。

use std::time::Duration;

use mm3a_protocol::constants::{
    PEQ_BAND_COUNT_MAX, PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PEQ_GAIN_MAX_DB, PEQ_GAIN_MIN_DB,
    PEQ_Q_MAX, PEQ_Q_MIN, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::types::{
    STOCK_SAFE_BYPASS_FREQ_HZ, STOCK_SAFE_BYPASS_Q, sanitize_band_for_stock_shared_slot,
};
use mm3a_protocol::{
    DeviceCapabilities, DeviceSnapshot, EqPreset, FilterType, FirmwareTrack, InputSource, PeqBand,
    gaia,
};
use mm3a_transport::{BleTransport, TransportError};

use crate::error::CoreError;
use crate::ota::OtaError;
use crate::session::{
    ble_gaia_exchange_locked, ble_gaia_write_exchange_locked, ble_gaia_write_locked,
};

const OTA_LIVE_SOURCE_PROBE_MAX_TIMEOUT_MS: u64 = 1_000;
const OTA_F31_PROBE_MAX_TIMEOUT_MS: u64 = 2_000;
const OTA_F31_PROBE_RETRY_BACKOFF_MS: u64 = 250;

pub(super) fn map_ble_core_err(err: CoreError) -> OtaError {
    match err {
        CoreError::Transport(t) => OtaError::Transport(t),
        CoreError::Protocol(p) => OtaError::Protocol(p),
        other => OtaError::Transport(TransportError::Io {
            message: other.to_string(),
        }),
    }
}

/// 刷前向实时 BLE 硬件核验当前输入源必须处于 `InputSource::Bluetooth`（修复 FG-01 TOCTOU）。
///
/// - 优先查询 `GAIA F23 GET`（覆盖 `v2-lite` / `v2-full` / `v2-debug`）；
/// - 若 `F23 GET` 返回非蓝牙输入源，立即 Fail-Closed 报 `OtaError::NotInBluetoothMode`；
/// - 若 `F23 GET` 无响应，再交叉查询 `F31 op 0x07`；
/// - 若已知当前运行 `v2` 轨道而 `F23`/`F31` 均超时，同样 Fail-Closed 报超时；
/// - 仅当确认为无 `F23`/`F31` 的原厂 `Stock125`（该轨道仅在蓝牙模式开启 BLE GAIA）时放行。
pub(super) async fn verify_live_bluetooth_source_before_ota(
    ble: &dyn BleTransport,
    source_firmware_version: &str,
    known_caps: Option<&DeviceCapabilities>,
    ack_timeout_ms: u64,
) -> Result<Option<DeviceSnapshot>, OtaError> {
    let probe_timeout_ms = ack_timeout_ms.min(OTA_LIVE_SOURCE_PROBE_MAX_TIMEOUT_MS);

    let f23_req = gaia::f23_get_input_source();
    if let Some(rsp) = ble_gaia_exchange_locked(ble, &f23_req, probe_timeout_ms)
        .await
        .map_err(map_ble_core_err)?
    {
        let live_source = gaia::decode_f23_input_source_response(&rsp)?;
        if live_source != InputSource::Bluetooth {
            return Err(OtaError::NotInBluetoothMode {
                actual: live_source,
            });
        }
        return Ok(None);
    }

    let snap_req = gaia::f31_get_compact_snapshot();
    if let Some(rsp) = ble_gaia_exchange_locked(ble, &snap_req, probe_timeout_ms)
        .await
        .map_err(map_ble_core_err)?
    {
        let snap = gaia::decode_f31_compact_snapshot_response(&rsp, source_firmware_version)?;
        if snap.source != InputSource::Bluetooth {
            return Err(OtaError::NotInBluetoothMode {
                actual: snap.source,
            });
        }
        return Ok(Some(snap));
    }

    if !ble.is_connected() {
        return Err(OtaError::Transport(TransportError::Disconnected));
    }

    let expects_v2_source_query = known_caps
        .is_some_and(|c| c.supports_ble_gaia_f23 || c.supports_ble_gaia_f31)
        || source_firmware_version.to_ascii_lowercase().contains("v2");
    if expects_v2_source_query {
        return Err(OtaError::Transport(TransportError::Timeout {
            timeout_ms: probe_timeout_ms,
        }));
    }

    Ok(None)
}

fn is_unsafe_stock_shared_band(band: &PeqBand) -> bool {
    band.filter_type == FilterType::Off
        || !(PEQ_FREQ_MIN_HZ..=PEQ_FREQ_MAX_HZ).contains(&band.freq_hz)
        || !band.q.is_finite()
        || !(PEQ_Q_MIN..=PEQ_Q_MAX).contains(&band.q)
        || !band.gain_db.is_finite()
        || !(PEQ_GAIN_MIN_DB..=PEQ_GAIN_MAX_DB).contains(&band.gain_db)
}

fn to_safe_rollback_band(band: &PeqBand) -> PeqBand {
    let sanitized = sanitize_band_for_stock_shared_slot(band);
    if is_unsafe_stock_shared_band(&sanitized) {
        PeqBand {
            index: band.index,
            freq_hz: STOCK_SAFE_BYPASS_FREQ_HZ,
            q: STOCK_SAFE_BYPASS_Q,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        }
    } else {
        sanitized
    }
}

fn snapshot_requires_f31_eq_save(snap: &DeviceSnapshot) -> bool {
    #[allow(clippy::cast_possible_truncation)]
    let peq_18_bands = PEQ_BAND_COUNT_MAX as u8;
    // 仅 18 段 v2-full / v2-debug 在 F5 0x0A06 写 RAM-only 后需要 F31 op 0x10 落盘；
    // 旧版 8 段 v2-full（max_peq_bands == Some(8)）不支持 F31 op 0x10，避免误发触发 GAIA 错误 0x01。
    matches!(snap.track, FirmwareTrack::V2Full | FirmwareTrack::V2Debug)
        && snap.max_peq_bands == Some(peq_18_bands)
}

async fn determine_supports_f31_eq_save_fail_closed(
    ble: &dyn BleTransport,
    source_firmware_version: &str,
    known_caps: Option<&DeviceCapabilities>,
    cached_f31_snap: Option<&DeviceSnapshot>,
    timeout_ms: u64,
    pacing_ms: u64,
) -> Result<bool, OtaError> {
    if let Some(snap) = cached_f31_snap {
        return Ok(snapshot_requires_f31_eq_save(snap));
    }

    let probe_timeout = timeout_ms.min(OTA_F31_PROBE_MAX_TIMEOUT_MS);
    let snap_req = gaia::f31_get_compact_snapshot();

    for attempt in 0..2 {
        match ble_gaia_exchange_locked(ble, &snap_req, probe_timeout).await {
            Ok(Some(rsp)) => {
                let snap =
                    gaia::decode_f31_compact_snapshot_response(&rsp, source_firmware_version)
                        .map_err(|err| OtaError::PreRollbackSanitizeFailed {
                            reason: format!("解码 F31 op 0x07 紧凑快照失败：{err}"),
                        })?;
                return Ok(snapshot_requires_f31_eq_save(&snap));
            }
            Ok(None) => {
                if !ble.is_connected() {
                    return Err(OtaError::PreRollbackSanitizeFailed {
                        reason: "探测 F31 op 0x07 期间 BLE 链路已断开".to_owned(),
                    });
                }
                if attempt == 0 && pacing_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(OTA_F31_PROBE_RETRY_BACKOFF_MS)).await;
                }
            }
            Err(err) => {
                return Err(OtaError::PreRollbackSanitizeFailed {
                    reason: format!("探测 F31 op 0x07 能力失败（Fail-Closed 拒绝跳过落盘）：{err}"),
                });
            }
        }
    }

    // 严禁把 v2-full / v2-debug 的单次 F31 op 0x07 超时静默降级为“无需 F31 op 0x10 落盘”（CRIT-04 / E-20）。
    let ver_lower = source_firmware_version.to_ascii_lowercase();
    if known_caps.is_some_and(|c| c.supports_ble_gaia_f31)
        || ver_lower.contains("v2-full")
        || ver_lower.contains("v2-debug")
    {
        return Err(OtaError::PreRollbackSanitizeFailed {
            reason: format!(
                "探测 F31 op 0x07 连续超时（{probe_timeout} ms），无法确认是否需要 F31 op 0x10 NVRAM 落盘，已 Fail-Closed 中止回滚"
            ),
        });
    }

    // 交叉探测 F31 op 0x01：若设备支持 F31，说明 op 0x07 仅发生瞬态超时，必须 Fail-Closed 中止。
    let sleep_req = gaia::f31_get_auto_sleep();
    match ble_gaia_exchange_locked(ble, &sleep_req, probe_timeout).await {
        Ok(Some(_)) => {
            return Err(OtaError::PreRollbackSanitizeFailed {
                reason: "设备响应 F31 op 0x01 但 F31 op 0x07 超时，无法确认 18 段 NVRAM 落盘需求，已 Fail-Closed 中止回滚"
                    .to_owned(),
            });
        }
        Ok(None) => {}
        Err(err) => {
            return Err(OtaError::PreRollbackSanitizeFailed {
                reason: format!("交叉探测 F31 op 0x01 失败：{err}"),
            });
        }
    }

    // 交叉核验 F0 链路存活：若连 F0 也超时，说明当前处于 BLE 黑洞/丢包而非设备不支持 F31。
    let name_req = gaia::f0_get_device_name();
    match ble_gaia_exchange_locked(ble, &name_req, probe_timeout).await {
        Ok(Some(_)) => Ok(false),
        Ok(None) => Err(OtaError::PreRollbackSanitizeFailed {
            reason: format!(
                "F31 与 F0 链路探活均超时（{probe_timeout} ms），无法安全确认 NVRAM 落盘状态，已 Fail-Closed 中止回滚"
            ),
        }),
        Err(err) => Err(OtaError::PreRollbackSanitizeFailed {
            reason: format!("回滚前 F0 链路存活复核失败：{err}"),
        }),
    }
}

pub(super) async fn sanitize_nvram_before_rollback(
    ble: &dyn BleTransport,
    source_firmware_version: &str,
    known_caps: Option<&DeviceCapabilities>,
    cached_f31_snap: Option<&DeviceSnapshot>,
    timeout_ms: u64,
    pacing_ms: u64,
) -> Result<(), OtaError> {
    let map_err = |op: &str, err: CoreError| OtaError::PreRollbackSanitizeFailed {
        reason: format!("{op}：{err}"),
    };

    let peq_req = gaia::f5_get_peq_all();
    let peq_rsp = ble_gaia_exchange_locked(ble, &peq_req, timeout_ms)
        .await
        .map_err(|err| map_err("读取当前 0..7 段 PEQ 失败", err))?
        .ok_or_else(|| OtaError::PreRollbackSanitizeFailed {
            reason: format!("读取当前 0..7 段 PEQ 超时（{timeout_ms} ms）"),
        })?;
    let (pre_gain_db, bands) = gaia::decode_f5_peq_all_response(&peq_rsp).map_err(|err| {
        OtaError::PreRollbackSanitizeFailed {
            reason: format!("解码当前 0..7 段 PEQ 响应失败：{err}"),
        }
    })?;

    let stuck_mute = pre_gain_db <= PRE_GAIN_MIN_DB + 0.5;
    let safe_pre_gain_db = if stuck_mute {
        0.0
    } else {
        pre_gain_db.clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB)
    };
    let needs_band_rewrite = stuck_mute || bands.iter().any(is_unsafe_stock_shared_band);

    if needs_band_rewrite {
        let supports_f31_save = determine_supports_f31_eq_save_fail_closed(
            ble,
            source_firmware_version,
            known_caps,
            cached_f31_snap,
            timeout_ms,
            pacing_ms,
        )
        .await?;

        for band in &bands {
            let safe_band = to_safe_rollback_band(band);
            let pdu =
                gaia::f5_set_peq_band_ext(&safe_band, safe_pre_gain_db, false).map_err(|err| {
                    OtaError::PreRollbackSanitizeFailed {
                        reason: format!("编码清洗频段 {} 失败：{err}", band.index),
                    }
                })?;
            ble_gaia_write_locked(ble, &pdu)
                .await
                .map_err(|err| map_err("写入清洗频段失败", err))?;
            if pacing_ms > 0 {
                tokio::time::sleep(Duration::from_millis(pacing_ms)).await;
            }
        }

        if supports_f31_save {
            let save_req = gaia::f31_eq_save_flash();
            let save_rsp = ble_gaia_write_exchange_locked(ble, &save_req, timeout_ms)
                .await
                .map_err(|err| map_err("执行 F31 op 0x10 落盘失败", err))?
                .ok_or_else(|| OtaError::PreRollbackSanitizeFailed {
                    reason: format!("执行 F31 op 0x10 落盘超时（{timeout_ms} ms）"),
                })?;
            gaia::decode_f31_eq_save_flash_response(&save_rsp).map_err(|err| {
                OtaError::PreRollbackSanitizeFailed {
                    reason: format!("校验 F31 op 0x10 落盘确认失败：{err}"),
                }
            })?;
        }
    }

    // 无论 0..7 段是否含脏数据，回滚前一律将 EQ_ACTIVE (0xF3) 切至 Monitor (0x00)，
    // 确保刷完冷启绝不会自动挂载旧 CustomPeq。
    let monitor_req = gaia::f5_set_eq_preset(EqPreset::Monitor);
    let monitor_rsp = ble_gaia_write_exchange_locked(ble, &monitor_req, timeout_ms)
        .await
        .map_err(|err| map_err("切换 Monitor 预设失败", err))?
        .ok_or_else(|| OtaError::PreRollbackSanitizeFailed {
            reason: format!("切换 Monitor 预设超时（{timeout_ms} ms）"),
        })?;
    gaia::decode_f5_set_eq_preset_ack_response(&monitor_rsp).map_err(|err| {
        OtaError::PreRollbackSanitizeFailed {
            reason: format!("校验 Monitor 预设 ACK 失败：{err}"),
        }
    })?;

    Ok(())
}
