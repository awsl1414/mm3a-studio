//! 设备原子快照、只读降级快照、立体声 VU 遥测与 BLE 轻探活查询。

use std::sync::atomic::Ordering;

use mm3a_protocol::constants::{HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU};
use mm3a_protocol::{
    DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, HidCommand, InputSource,
    LedConfig, ProtocolError, StereoVuTelemetry, gaia, hid, q88_to_db,
};
use mm3a_transport::{HidTransport, TransportError};

use super::try_failover_hid_to_ble;
use crate::error::{CoreError, TransportChannel};
use crate::probe::{ProbedSnapshotCache, ble_mandatory_read_timeout_ms};
use crate::session::{
    ControllerTiming, HID_VU_V21_SUPPORTED, HID_VU_V21_UNSUPPORTED, SessionState,
    ble_gaia_exchange_locked, hid_exchange_locked,
};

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

async fn read_v2_snapshot_hid(
    hid: &dyn HidTransport,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    fw_version: &str,
) -> Result<DeviceSnapshot, CoreError> {
    let req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_STATUS)?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let mut snap = hid::decode_status_snapshot_response(&rsp, fw_version)?;
    snap.master_volume_max = caps.master_vol_max;
    Ok(snap)
}

async fn enrich_ble_v2_snapshot_static_fields_locked(
    state: &mut SessionState,
    timeout_ms: u64,
    snap: &mut DeviceSnapshot,
) -> Result<(), CoreError> {
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    // 纯 BLE 动静分离（BUG-H2）：仅当缓存中的布尔状态与本次实时 op 0x07 标志位一致时才复用静态字段，
    // 防止外部/切配置导致 op 0x07 标志位变化后被旧缓存覆盖。
    if let Some((cached_enabled, timeout_sec)) = state.ble_static_cache.v2_auto_sleep
        && cached_enabled == snap.sleep.auto_sleep_enabled
    {
        snap.sleep.timeout_sec = timeout_sec;
    } else {
        state.ble_static_cache.v2_auto_sleep = None;
        let sleep_req = gaia::f31_get_auto_sleep();
        match ble_gaia_exchange_locked(ble, &sleep_req, timeout_ms).await {
            Ok(Some(sleep_rsp)) => {
                if let Ok((auto_sleep_enabled, timeout_sec)) =
                    gaia::decode_f31_auto_sleep_response(&sleep_rsp)
                {
                    snap.sleep.auto_sleep_enabled = auto_sleep_enabled;
                    snap.sleep.timeout_sec = timeout_sec;
                    state.ble_static_cache.v2_auto_sleep = Some((auto_sleep_enabled, timeout_sec));
                }
            }
            Err(err @ CoreError::Transport(TransportError::Disconnected)) => return Err(err),
            _ => {}
        }
    }

    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    if let Some(boot_cfg) = state.ble_static_cache.v2_boot_config.as_ref()
        && boot_cfg.prompt_tone_muted == snap.prompt_tone_muted
        && boot_cfg.usb_keepalive_enabled() == snap.usb_keepalive_enabled
    {
        snap.boot_default_source = boot_cfg.boot_default_source;
    } else {
        state.ble_static_cache.v2_boot_config = None;
        let boot_req = gaia::f31_get_boot_config();
        match ble_gaia_exchange_locked(ble, &boot_req, timeout_ms).await {
            Ok(Some(boot_rsp)) => {
                if let Ok(boot_cfg) = gaia::decode_f31_boot_config_response(&boot_rsp) {
                    snap.boot_default_source = boot_cfg.boot_default_source;
                    snap.prompt_tone_muted = boot_cfg.prompt_tone_muted;
                    snap.usb_keepalive_enabled = boot_cfg.usb_keepalive_enabled();
                    state.ble_static_cache.v2_boot_config = Some(boot_cfg);
                }
            }
            Err(err @ CoreError::Transport(TransportError::Disconnected)) => return Err(err),
            _ => {}
        }
    }
    Ok(())
}

/// 消费能力探测阶段顺带解码的一次性初始快照：
/// - USB 来源于 `0x26 page=0`（已含完整字段），直接零往返返回；
/// - BLE 来源于 `F31 op 0x07` 紧凑快照，跳过重复 `op 0x07` 并按动静缓存补齐 `op 0x01`/`op 0x08`。
pub(crate) async fn consume_probed_v2_snapshot_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    fw_version: &str,
    cached: ProbedSnapshotCache,
) -> Result<DeviceSnapshot, CoreError> {
    let mut snap = cached.snapshot;
    snap.firmware_version = fw_version.to_owned();
    snap.master_volume_max = caps.master_vol_max;
    snap.max_peq_bands = Some(caps.max_peq_bands);
    if cached.from_ble_compact && state.ble.is_some() {
        let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
        enrich_ble_v2_snapshot_static_fields_locked(state, timeout_ms, &mut snap).await?;
    }
    Ok(snap)
}

pub(crate) async fn read_v2_snapshot_locked(
    state: &mut SessionState,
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
        match read_v2_snapshot_hid(hid, caps, timing, fw_version).await {
            Ok(snap) => return Ok(snap),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "read_v2_snapshot",
                ) => {}
            Err(err) => return Err(err),
        }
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
    enrich_ble_v2_snapshot_static_fields_locked(state, timeout_ms, &mut snap).await?;
    Ok(snap)
}

fn apply_stock_or_lite_ble_query_response(
    idx: usize,
    rsp: &[u8],
    cache: Option<&mut crate::session::BleStaticConfigCache>,
    snap: &mut DeviceSnapshot,
    ble_read_lr_reverse: &mut bool,
) -> bool {
    match idx {
        0 => {
            if let Ok(ver) = gaia::decode_f0_firmware_version_response(rsp) {
                if let Some(c) = cache {
                    c.legacy_firmware_version = Some(ver.clone());
                }
                snap.firmware_version = ver;
                return true;
            }
        }
        1 => {
            if let Ok(preset) = gaia::decode_f5_eq_preset_response(rsp) {
                snap.eq_preset = preset;
                return true;
            }
        }
        2 => {
            if let Ok(lr) = gaia::decode_f30_lr_reverse_response(rsp) {
                if let Some(c) = cache {
                    c.legacy_lr_reverse = Some(lr);
                }
                snap.lr_reverse = lr;
                *ble_read_lr_reverse = true;
                return true;
            }
        }
        3 => {
            if let Ok((enabled, _, _)) = gaia::decode_f14_prompt_tone_response(rsp) {
                let muted = !enabled;
                if let Some(c) = cache {
                    c.legacy_prompt_tone_muted = Some(muted);
                }
                snap.prompt_tone_muted = muted;
                return true;
            }
        }
        4 => {
            if let Ok(ldac) = gaia::decode_f16_ldac_response(rsp) {
                if let Some(c) = cache {
                    c.legacy_ldac_hires = Some(ldac);
                }
                snap.ldac_hires = ldac;
                return true;
            }
        }
        _ => {}
    }
    false
}

fn plan_stock_or_lite_ble_queries(
    cache: Option<&crate::session::BleStaticConfigCache>,
    snap: &mut DeviceSnapshot,
    ble_read_lr_reverse: &mut bool,
) -> [(bool, Vec<u8>); 5] {
    let need_fw = if snap.firmware_version.is_empty() || snap.firmware_version == "unknown" {
        if let Some(fw) = cache.and_then(|c| c.legacy_firmware_version.as_ref()) {
            snap.firmware_version.clone_from(fw);
            false
        } else {
            true
        }
    } else {
        false
    };
    let need_lr = if let Some(lr) = cache.and_then(|c| c.legacy_lr_reverse) {
        snap.lr_reverse = lr;
        *ble_read_lr_reverse = true;
        false
    } else {
        true
    };
    let need_prompt = if let Some(muted) = cache.and_then(|c| c.legacy_prompt_tone_muted) {
        snap.prompt_tone_muted = muted;
        false
    } else {
        true
    };
    let need_ldac = if let Some(ldac) = cache.and_then(|c| c.legacy_ldac_hires) {
        snap.ldac_hires = ldac;
        false
    } else {
        true
    };
    [
        (need_fw, gaia::f0_get_firmware_version()),
        (true, gaia::f5_get_eq_preset()),
        (need_lr, gaia::f30_get_lr_reverse()),
        (need_prompt, gaia::f14_get_prompt_tone()),
        (need_ldac, gaia::f16_get_ldac()),
    ]
}

async fn populate_stock_or_lite_ble_snapshot(
    ble: &dyn mm3a_transport::BleTransport,
    caps: &DeviceCapabilities,
    timeout_ms: u64,
    has_hid: bool,
    mut cache: Option<&mut crate::session::BleStaticConfigCache>,
    snap: &mut DeviceSnapshot,
) -> Result<bool, CoreError> {
    let mut ble_read_lr_reverse = false;
    let mut lite_non_bt_bg = false;
    let mut guard_grace_skipped = false;
    let mut queries_issued = 0_usize;
    let mut queries_succeeded = 0_usize;

    if caps.supports_ble_gaia_f23 {
        queries_issued += 1;
        match ble_gaia_exchange_locked(ble, &gaia::f23_get_input_source(), timeout_ms).await {
            Ok(Some(rsp)) => match gaia::decode_f23_input_source_response(&rsp) {
                Ok(src) => {
                    queries_succeeded += 1;
                    snap.source = src;
                    snap.internal_mode = src.internal_mode();
                    if caps.track == FirmwareTrack::V2Lite && src != InputSource::Bluetooth {
                        lite_non_bt_bg = true;
                        guard_grace_skipped = true;
                    }
                }
                Err(ProtocolError::GaiaOperationInProgress { .. })
                    if caps.track == FirmwareTrack::V2Lite =>
                {
                    // 切源过渡窗口中固件 M1 同样拦截非 F23 指令，避免触发级联失败。
                    queries_succeeded += 1;
                    lite_non_bt_bg = true;
                    guard_grace_skipped = true;
                }
                Err(_) => {}
            },
            Ok(None) => {}
            Err(err)
                if caps.track == FirmwareTrack::V2Lite && err.is_ble_guard_non_bt_rejected() =>
            {
                lite_non_bt_bg = true;
                guard_grace_skipped = true;
            }
            Err(err) => return Err(err),
        }
    }

    if lite_non_bt_bg {
        return Ok(false);
    }

    let queries = plan_stock_or_lite_ble_queries(cache.as_deref(), snap, &mut ble_read_lr_reverse);
    let allow_guard_grace = caps.track == FirmwareTrack::V2Lite;

    for (idx, (should_run, req)) in queries.into_iter().enumerate() {
        if !should_run {
            continue;
        }
        queries_issued += 1;
        let rsp = match ble_gaia_exchange_locked(ble, &req, timeout_ms).await {
            Ok(Some(rsp)) => rsp,
            Ok(None) => continue,
            Err(err) if allow_guard_grace && err.is_ble_guard_non_bt_rejected() => {
                guard_grace_skipped = true;
                break;
            }
            Err(err) => return Err(err),
        };
        if apply_stock_or_lite_ble_query_response(
            idx,
            &rsp,
            cache.as_deref_mut(),
            snap,
            &mut ble_read_lr_reverse,
        ) {
            queries_succeeded += 1;
        }
    }

    if !has_hid && !guard_grace_skipped && queries_issued > 0 && queries_succeeded == 0 {
        return Err(CoreError::BleResponseTimeout {
            operation: "GAIA 只读设备快照",
            timeout_ms,
        });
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
    state: &mut SessionState,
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
        master_volume_max: caps.master_vol_max,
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

    let ble_read_lr_reverse = if let Some(ble) =
        state.ble.as_deref().filter(|ble| ble.is_connected())
    {
        let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
        let cache_opt = (!has_hid).then_some(&mut state.ble_static_cache);
        populate_stock_or_lite_ble_snapshot(ble, caps, timeout_ms, has_hid, cache_opt, &mut snap)
            .await?
    } else {
        false
    };

    if let Some(hid) = state.hid.as_deref() {
        let hid_res = populate_stock_or_lite_hid_snapshot(
            hid,
            caps,
            timing,
            has_ble,
            ble_read_lr_reverse,
            &mut snap,
        )
        .await;
        match hid_res {
            Ok(()) => {}
            Err(err)
                if try_failover_hid_to_ble(state, has_ble, &err, "read_stock_or_lite_snapshot") =>
            {
                if !caps.supports_ble_gaia_f23 && snap.source == InputSource::Usb {
                    snap.source = InputSource::Bluetooth;
                    snap.internal_mode = InputSource::Bluetooth.internal_mode();
                }
            }
            Err(err) => return Err(err),
        }
    }

    Ok(snap)
}

async fn populate_stock_or_lite_hid_snapshot(
    hid: &dyn HidTransport,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    has_ble: bool,
    ble_read_lr_reverse: bool,
    snap: &mut DeviceSnapshot,
) -> Result<(), CoreError> {
    if !ble_read_lr_reverse && caps.supports_hid_lr_reverse {
        let lr_req = hid::encode_hid_read(HidCommand::LrReverse, &[])?;
        match hid_exchange_locked(hid, &lr_req, timing.hid_read_timeout_ms).await? {
            Some(lr_rsp) => {
                if let Ok(lr) = hid::decode_lr_reverse_v2_response(&lr_rsp) {
                    snap.lr_reverse = lr;
                }
            }
            None if !has_ble => {
                return Err(CoreError::transport_on(
                    TransportChannel::Hid,
                    TransportError::Timeout {
                        timeout_ms: timing.hid_read_timeout_ms,
                    },
                ));
            }
            None => {}
        }
    }
    // 无论 Stock125 还是 V2Lite（纯 USB 或双链），只要 USB HID 挂载就执行只读 HID 0x23 回读（零 Flash 磨损），
    // 同步获取真实 PRE_GAIN 并触发物理身份校验与拔线断连检测。
    let pg_req = hid::encode_hid_read(HidCommand::PreGain, &[])?;
    let pg_rsp = hid_exchange_locked(hid, &pg_req, timing.hid_read_timeout_ms)
        .await?
        .ok_or_else(|| {
            CoreError::transport_on(
                TransportChannel::Hid,
                TransportError::Timeout {
                    timeout_ms: timing.hid_read_timeout_ms,
                },
            )
        })?;
    snap.pre_gain_db = q88_to_db(hid::decode_pre_gain_response(&pg_rsp)?);
    Ok(())
}

async fn read_vu_telemetry_hid(
    hid: &dyn HidTransport,
    hid_vu_v21_support: &std::sync::atomic::AtomicU8,
    timing: ControllerTiming,
) -> Result<StereoVuTelemetry, CoreError> {
    let cached = hid_vu_v21_support.load(Ordering::Acquire);
    let mut timed_out_unconfirmed = false;

    // 优先查询 v2.1 HID 0x3B（只读遥测，严禁用活跃流 bt_codec 或 bt_link_count 污染配置态开关）。
    // 一旦在当前会话内确认设备不支持 0x3B，后续轮询直接走 0x26 page=1，消除重复 250 ms 超时损耗。
    if cached != HID_VU_V21_UNSUPPORTED {
        let v21_req = hid::encode_vu_telemetry_v21_read()?;
        match hid_exchange_locked(hid, &v21_req, timing.hid_read_timeout_ms).await? {
            Some(v21_rsp) => match hid::decode_vu_telemetry_v21_response(&v21_rsp) {
                Ok(vu) => {
                    hid_vu_v21_support.store(HID_VU_V21_SUPPORTED, Ordering::Release);
                    return Ok(vu);
                }
                Err(ProtocolError::HidResponseMismatch {
                    expected_cmd,
                    actual_cmd,
                    ..
                }) if expected_cmd == actual_cmd => {
                    hid_vu_v21_support.store(HID_VU_V21_UNSUPPORTED, Ordering::Release);
                }
                Err(err) => return Err(CoreError::Protocol(err)),
            },
            None => {
                timed_out_unconfirmed = cached != HID_VU_V21_SUPPORTED;
            }
        }
    }

    // 回退至 v2.0 HID 0x26 page=1 立体声 VU 遥测。
    let req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_VU)?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let vu = hid::decode_vu_telemetry_response(&rsp)?;
    if timed_out_unconfirmed {
        // 首次探测 0x3B 超时但 0x26 page=1 正常应答，说明设备为 v2.0 固件，缓存避免后续反复超时。
        hid_vu_v21_support.store(HID_VU_V21_UNSUPPORTED, Ordering::Release);
    }
    Ok(vu)
}

pub(crate) async fn read_vu_telemetry_locked(
    state: &mut SessionState,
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
        match read_vu_telemetry_hid(hid, &state.hid_vu_v21_support, timing).await {
            Ok(vu) => return Ok(vu),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "read_vu_telemetry",
                ) => {}
            Err(err) => return Err(err),
        }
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
