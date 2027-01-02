//! 开机配置、WS2812B LED、自动休眠/定时关机、提示音与关机系统命令。

use mm3a_protocol::{
    BootConfig, DeviceCapabilities, FirmwareTrack, InputSource, LedConfig, PersistenceMode,
    SwitchFeature, V2_FLAG_AUTO_SLEEP, V2_FLAG_PROMPT_TONE_MUTED, gaia, hid,
    switch_persistence_policy,
};
use mm3a_transport::{HidTransport, TransportError};

use super::try_failover_hid_to_ble;
use crate::error::CoreError;
use crate::probe::ble_mandatory_read_timeout_ms;
use crate::session::{
    ControllerTiming, SessionState, ble_gaia_exchange_locked, ble_gaia_write_exchange_locked,
    ble_gaia_write_locked, hid_exchange_locked, hid_write_locked,
};

async fn read_boot_config_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<BootConfig, CoreError> {
    let req = hid::encode_boot_config_read()?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    Ok(hid::decode_boot_config_response(&rsp)?)
}

pub(crate) async fn read_boot_config_locked(
    state: &mut SessionState,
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
        match read_boot_config_hid(hid, timing).await {
            Ok(cfg) => return Ok(cfg),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "read_boot_config",
                ) => {}
            Err(err) => return Err(err),
        }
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
    let cfg = gaia::decode_f31_boot_config_response(&rsp)?;
    state.ble_static_cache.v2_boot_config = Some(cfg);
    Ok(cfg)
}

pub(crate) async fn set_led_config_locked(
    state: &mut SessionState,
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
    // `v2_cfg_t.flags` 含 `LED_CUSTOM_RGB` 位，写入前清空纯 BLE 开机配置缓存。
    state.ble_static_cache.v2_boot_config = None;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_led_ctrl_write(cfg)?;
        match hid_write_locked(hid, &frame).await {
            Ok(()) => return Ok(()),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "set_led_config",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_set_led_ctrl(cfg)?;
    let rsp = ble_gaia_write_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 LED_CTRL",
            timeout_ms,
        })?;
    let _ = gaia::decode_f31_led_ctrl_response(&rsp)?;
    Ok(())
}

pub(crate) async fn set_auto_sleep_with_persistence_locked(
    state: &mut SessionState,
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
        state.ble_static_cache.v2_auto_sleep = None;
        let frame = hid::encode_auto_sleep_write_with_persistence(enabled, resolved)?;
        match hid_write_locked(hid, &frame).await {
            Ok(()) => return Ok(()),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "set_auto_sleep",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let cached_timeout = state.ble_static_cache.v2_auto_sleep.map(|(_, tmo)| tmo);
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let current_timeout = if let Some(tmo) = cached_timeout {
        tmo
    } else {
        let get_pdu = gaia::f31_get_auto_sleep();
        let get_rsp = ble_gaia_exchange_locked(ble, &get_pdu, timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F31 op 0x01 AUTO_SLEEP",
                timeout_ms,
            })?;
        gaia::decode_f31_auto_sleep_response(&get_rsp)?.1
    };
    // 写前先失效缓存，防止写失败/超时后保留过时静态配置。
    state.ble_static_cache.v2_auto_sleep = None;
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f31_set_auto_sleep_with_persistence(enabled, current_timeout, resolved)?;
    let rsp = ble_gaia_write_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 AUTO_SLEEP",
            timeout_ms,
        })?;
    let updated = gaia::decode_f31_auto_sleep_response(&rsp)?;
    state.ble_static_cache.v2_auto_sleep = Some(updated);
    Ok(())
}

pub(crate) async fn set_auto_sleep_locked(
    state: &mut SessionState,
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
    state: &mut SessionState,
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
        state.ble_static_cache.v2_auto_sleep = None;
        match hid_write_locked(hid, &frame).await {
            Ok(()) => return Ok(()),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "set_sleep_timeout",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let cached_enabled = state.ble_static_cache.v2_auto_sleep.map(|(en, _)| en);
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    // 纯 BLE 路径优先复用已缓存的 auto_sleep_enabled（无缓存时实查 op 0x01），避免冗余往返与误覆写。
    let current_enabled = if let Some(en) = cached_enabled {
        en
    } else {
        let get_pdu = gaia::f31_get_auto_sleep();
        let get_rsp = ble_gaia_exchange_locked(ble, &get_pdu, timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F31 op 0x01 AUTO_SLEEP",
                timeout_ms,
            })?;
        gaia::decode_f31_auto_sleep_response(&get_rsp)?.0
    };

    state.ble_static_cache.v2_auto_sleep = None;
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let set_pdu =
        gaia::f31_set_auto_sleep_with_persistence(current_enabled, timeout_sec, resolved)?;
    let set_rsp = ble_gaia_write_exchange_locked(ble, &set_pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x02 SLEEP_TIMEOUT",
            timeout_ms,
        })?;
    let updated = gaia::decode_f31_auto_sleep_response(&set_rsp)?;
    state.ble_static_cache.v2_auto_sleep = Some(updated);
    Ok(())
}

/// 设置 `v2-full` 自动休眠超时秒数（默认持久）。
pub(crate) async fn set_sleep_timeout_locked(
    state: &mut SessionState,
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

async fn set_boot_config_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
    boot_default_source: Option<InputSource>,
    flags_mask: u8,
    flags_val: u8,
    resolved: PersistenceMode,
) -> Result<BootConfig, CoreError> {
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
    Ok(hid::decode_boot_config_response(&rsp)?)
}

pub(crate) async fn set_boot_config_with_persistence_locked(
    state: &mut SessionState,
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
    state.ble_static_cache.v2_boot_config = None;
    if (flags_mask & V2_FLAG_AUTO_SLEEP) != 0 {
        state.ble_static_cache.v2_auto_sleep = None;
    }
    if let Some(hid) = state.hid.as_deref() {
        match set_boot_config_hid(
            hid,
            timing,
            boot_default_source,
            flags_mask,
            flags_val,
            resolved,
        )
        .await
        {
            Ok(cfg) => return Ok(cfg),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "set_boot_config",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_set_boot_config_with_persistence(
        boot_default_source,
        flags_mask,
        flags_val,
        resolved,
    )?;
    let rsp = ble_gaia_write_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x09 BOOT_CONFIG",
            timeout_ms,
        })?;
    let cfg = gaia::decode_f31_boot_config_response(&rsp)?;
    state.ble_static_cache.v2_boot_config = Some(cfg);
    Ok(cfg)
}

pub(crate) async fn set_boot_config_locked(
    state: &mut SessionState,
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
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    muted: bool,
    volume: u8,
) -> Result<(), CoreError> {
    state.ble_static_cache.v2_boot_config = None;
    state.ble_static_cache.legacy_prompt_tone_muted = None;
    if let Some(hid) = state.hid.as_deref() {
        // 勘误 E-12：原厂 HID 0x2B 极性为 muted=true 写 1、muted=false 写 0。
        let frame = hid::encode_prompt_tone_write_stock_hid(muted, volume)?;
        match hid_write_locked(hid, &frame).await {
            Ok(()) => return Ok(()),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f14,
                    &err,
                    "set_prompt_tone",
                ) => {}
            Err(err) => return Err(err),
        }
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
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    muted: bool,
    volume: u8,
    persistence: PersistenceMode,
) -> Result<(), CoreError> {
    if state.hid.is_none() && state.ble.is_none() {
        return Err(CoreError::NoTransportConnected);
    }
    // 任何 Flash/boot_config 写入之前先校验 volume 合法性，防止非法音量（>100）白白磨损 Flash。
    let _ = hid::encode_prompt_tone_write_stock_hid(muted, volume)?;
    state.ble_static_cache.legacy_prompt_tone_muted = None;
    if caps.supports_hid_boot_config || caps.supports_ble_gaia_f31 {
        let boot_default_source = if state.hid.is_none()
            && let Some(cached) = state.ble_static_cache.v2_boot_config.as_ref()
        {
            cached.boot_default_source
        } else {
            read_boot_config_locked(state, caps, timing)
                .await?
                .boot_default_source
        };
        let flag_val = if muted { V2_FLAG_PROMPT_TONE_MUTED } else { 0 };
        let _ = set_boot_config_with_persistence_locked(
            state,
            caps,
            timing,
            boot_default_source,
            V2_FLAG_PROMPT_TONE_MUTED,
            flag_val,
            persistence,
        )
        .await?;
        if let Some(hid) = state.hid.as_deref() {
            // HID 0x2B 仅改运行态 RAM 音量，零 Flash 磨损；若 HID 在此时失效且 BLE 在线则驱逐 HID 并转入 BLE 路径。
            let frame = hid::encode_prompt_tone_write_stock_hid(muted, volume)?;
            match hid_write_locked(hid, &frame).await {
                Ok(()) => return Ok(()),
                Err(err)
                    if try_failover_hid_to_ble(
                        state,
                        caps.supports_ble_gaia_f14,
                        &err,
                        "set_prompt_tone_with_persistence",
                    ) => {}
                Err(err) => return Err(err),
            }
        }
        if persistence == PersistenceMode::Persistent
            && let Some(ble) = state.ble.as_deref()
        {
            let pdu = gaia::f14_set_prompt_tone(!muted, volume, 0)?;
            match ble_gaia_write_locked(ble, &pdu).await {
                Ok(()) => {}
                // 非蓝牙输入源背景态下固件 Guard v2 拒绝 F14（ATT 0x08）；
                // 上一步 F31 op 0x09 已完成 V2_FLAG_PROMPT_TONE_MUTED 持久化，优雅忽略二次 F14 拒绝。
                Err(err) if err.is_ble_guard_non_bt_rejected() => {
                    tracing::debug!(
                        "纯 BLE 非蓝牙背景态下 F14 提示音音量同步被 Guard v2 拦截（ATT 0x08），已由 F31 op 0x09 持久化静音标志"
                    );
                }
                Err(err) => return Err(err),
            }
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

pub(crate) async fn power_off_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
) -> Result<(), CoreError> {
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_power_off_write()?;
        match hid_write_locked(hid, &frame).await {
            Ok(()) => {
                state.reset_volatile_bt_session_state();
                return Ok(());
            }
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f24,
                    &err,
                    "power_off",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f24_power_off();
    ble_gaia_write_locked(ble, &pdu).await?;
    state.reset_volatile_bt_session_state();
    Ok(())
}
