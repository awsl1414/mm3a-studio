//! 设备原子快照、只读降级快照、立体声 VU 遥测与 BLE 轻探活查询。

use std::sync::atomic::Ordering;

use mm3a_protocol::constants::{HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU};
use mm3a_protocol::{
    DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, HidCommand, InputSource,
    LedConfig, ProtocolError, StereoVuTelemetry, gaia, hid, q88_to_db,
};
use mm3a_transport::TransportError;

use crate::error::CoreError;
use crate::probe::ble_mandatory_read_timeout_ms;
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
        let mut snap = hid::decode_status_snapshot_response(&rsp, fw_version)?;
        snap.master_volume_max = caps.master_vol_max;
        return Ok(snap);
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

    let ble_read_lr_reverse =
        if let Some(ble) = state.ble.as_deref().filter(|ble| ble.is_connected()) {
            let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
            populate_stock_or_lite_ble_snapshot(ble, caps, timeout_ms, &mut snap).await?
        } else {
            false
        };

    if !ble_read_lr_reverse && let Some(hid) = state.hid.as_deref() {
        if caps.supports_hid_lr_reverse {
            if let Ok(lr_req) = hid::encode_hid_read(HidCommand::LrReverse, &[])
                && let Some(lr_rsp) =
                    hid_exchange_locked(hid, &lr_req, timing.hid_read_timeout_ms).await?
                && let Ok(lr) = hid::decode_lr_reverse_v2_response(&lr_rsp)
            {
                snap.lr_reverse = lr;
            }
        } else {
            // 原厂 1.2.5 纯 USB 至少执行一次只读 HID 0x23 回读（零 Flash 磨损），
            // 同步获取真实 PRE_GAIN 并自然触发物理身份校验与拔线断连检测。
            let pg_req = hid::encode_hid_read(HidCommand::PreGain, &[])?;
            let pg_rsp = hid_exchange_locked(hid, &pg_req, timing.hid_read_timeout_ms)
                .await?
                .ok_or(CoreError::Transport(TransportError::Timeout {
                    timeout_ms: timing.hid_read_timeout_ms,
                }))?;
            snap.pre_gain_db = q88_to_db(hid::decode_pre_gain_response(&pg_rsp)?);
        }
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
        let cached = state.hid_vu_v21_support.load(Ordering::Acquire);
        let mut timed_out_unconfirmed = false;

        // 优先查询 v2.1 HID 0x3B（只读遥测，严禁用活跃流 bt_codec 或 bt_link_count 污染配置态开关）。
        // 一旦在当前会话内确认设备不支持 0x3B，后续轮询直接走 0x26 page=1，消除重复 250 ms 超时损耗。
        if cached != HID_VU_V21_UNSUPPORTED {
            let v21_req = hid::encode_vu_telemetry_v21_read()?;
            match hid_exchange_locked(hid, &v21_req, timing.hid_read_timeout_ms).await? {
                Some(v21_rsp) => match hid::decode_vu_telemetry_v21_response(&v21_rsp) {
                    Ok(vu) => {
                        state
                            .hid_vu_v21_support
                            .store(HID_VU_V21_SUPPORTED, Ordering::Release);
                        return Ok(vu);
                    }
                    Err(ProtocolError::HidResponseMismatch {
                        expected_cmd,
                        actual_cmd,
                        ..
                    }) if expected_cmd == actual_cmd => {
                        state
                            .hid_vu_v21_support
                            .store(HID_VU_V21_UNSUPPORTED, Ordering::Release);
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
            state
                .hid_vu_v21_support
                .store(HID_VU_V21_UNSUPPORTED, Ordering::Release);
        }
        return Ok(vu);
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
