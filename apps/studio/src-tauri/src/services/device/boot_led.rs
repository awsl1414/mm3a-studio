//! LED 灯效、蓝牙游戏模式、提示音静音、开机默认输入源与 USB 模式蓝牙保活控制。

use mm3a_core::session::record_user_control_op;
#[cfg(desktop)]
use mm3a_daemon::RpcMethod;
use mm3a_protocol::constants::LED_BRIGHTNESS_MAX;
use mm3a_protocol::{
    FirmwareTrack, InputSource, LedConfig, LedMode, PersistenceMode, V2_FLAG_BOOT_SOURCE_OVERRIDE,
    V2_FLAG_USB_KEEPALIVE,
};
#[cfg(desktop)]
use serde_json::json;

use crate::error::CommandError;
use crate::services::backend_router::ActiveBackend;
#[cfg(desktop)]
use crate::services::backend_router::{require_daemon_rpc_bool, require_daemon_rpc_u16};
use crate::snapshot::{StudioSnapshotDto, StudioState};
use crate::switch_policy::SwitchPersistenceMode;

/// 严格解码守护进程 `device.set_boot_config` 返回的 `BootConfig`；畸形载荷 Fail-Closed 透传错误。
#[cfg(desktop)]
pub(crate) fn decode_daemon_boot_config(
    val: serde_json::Value,
    method: &'static str,
) -> Result<mm3a_protocol::BootConfig, CommandError> {
    serde_json::from_value::<mm3a_protocol::BootConfig>(val).map_err(|err| {
        CommandError::protocol_error(
            format!("守护进程 `{method}` 返回的 BootConfig 载荷解析失败：{err}"),
            Some(json!({
                "reason": "daemon_rpc_protocol_error",
                "method": method,
            })),
        )
    })
}

impl StudioState {
    pub fn set_led_state(&self, led: LedConfig) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_led_state")?;
        let led = led.normalized();
        self.mutate_connected(|snap| {
            let needs_v2_rgb = led.effective_mode() != LedMode::Stock
                || (led.brightness != 0 && led.brightness != LED_BRIGHTNESS_MAX);
            if needs_v2_rgb
                && !snap.capabilities.supports_hid_led_rgb
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "led_rgb_dimming",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.led = led;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_bt_game_mode(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_bt_game_mode")?;
        self.mutate_connected(|snap| {
            if !snap.capabilities.supports_hid_snapshot && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "bt_game_mode",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.bt_game_mode = enabled;
            if let Some(vu) = &mut snap.vu {
                vu.bt_game_mode = Some(enabled);
                vu.bt_latency_ms = Some(if enabled { 60 } else { 180 });
            }
            Ok(())
        })
    }

    pub fn set_prompt_tone_muted(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_prompt_tone_muted")?;
        self.mutate_connected(|snap| {
            snap.prompt_tone_muted = muted;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_boot_default_input(
        &self,
        boot_default_source: Option<InputSource>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_boot_default_input")?;
        self.mutate_connected(|snap| {
            if !snap.capabilities.supports_hid_boot_config
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "boot_default_input",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.boot_config.boot_default_source = boot_default_source;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_usb_keepalive(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_usb_keepalive")?;
        self.mutate_connected(|snap| {
            if !snap.capabilities.supports_hid_boot_config
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "usb_keepalive",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            if enabled {
                snap.boot_config.v2_flags |= V2_FLAG_USB_KEEPALIVE;
            } else {
                snap.boot_config.v2_flags &= !V2_FLAG_USB_KEEPALIVE;
            }
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub async fn set_led_state_async(
        &self,
        led: LedConfig,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_led_state")?;
        let led = led.normalized();
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.set_led_config(&led, None).await {
                Ok(_) => {
                    self.set_daemon_reachable(true);
                    self.mark_connected_and_mutate(true, |snap| {
                        snap.led = led;
                        snap.sync_boot_flags();
                    })
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        ctrl.set_led_config(&led).await?;
                        return self.mark_connected_and_mutate(false, |snap| {
                            snap.led = led;
                            snap.sync_boot_flags();
                        });
                    }
                    Err(err.into())
                }
            },
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_led_config(&led).await?;
                self.mark_connected_and_mutate(false, |snap| {
                    snap.led = led;
                    snap.sync_boot_flags();
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_led_state(led),
        }
    }

    pub async fn set_bt_game_mode_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_bt_game_mode_with_persistence_async(enabled, SwitchPersistenceMode::Temporary)
            .await
    }

    pub async fn set_bt_game_mode_with_persistence_async(
        &self,
        enabled: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_bt_game_mode")?;
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_bt_game_mode_with_persistence(enabled, proto_mode, None)
                    .await
                {
                    Ok((_, res)) => {
                        self.set_daemon_reachable(true);
                        let applied =
                            require_daemon_rpc_bool(&res, "device.set_bt_game_mode", "enabled")?;
                        let latency_ms =
                            require_daemon_rpc_u16(&res, "device.set_bt_game_mode", "latencyMs")?;
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.bt_game_mode = applied;
                            if let Some(vu) = &mut snap.vu {
                                vu.bt_game_mode = Some(applied);
                                vu.bt_latency_ms = Some(latency_ms);
                            }
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (applied, latency_ms) = ctrl
                                .set_bt_game_mode_with_persistence(enabled, proto_mode)
                                .await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                snap.bt_game_mode = applied;
                                if let Some(vu) = &mut snap.vu {
                                    vu.bt_game_mode = Some(applied);
                                    vu.bt_latency_ms = Some(latency_ms);
                                }
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (applied, latency_ms) = ctrl
                    .set_bt_game_mode_with_persistence(enabled, proto_mode)
                    .await?;
                self.mark_connected_and_mutate(false, |snap| {
                    snap.bt_game_mode = applied;
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_game_mode = Some(applied);
                        vu.bt_latency_ms = Some(latency_ms);
                    }
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_bt_game_mode(enabled),
        }
    }

    pub async fn set_prompt_tone_muted_async(
        &self,
        muted: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_prompt_tone_muted_with_persistence_async(muted, SwitchPersistenceMode::Persistent)
            .await
    }

    pub async fn set_prompt_tone_muted_with_persistence_async(
        &self,
        muted: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_prompt_tone_muted")?;
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_prompt_tone_with_persistence(muted, 0, proto_mode, None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.prompt_tone_muted = muted;
                            snap.sync_boot_flags();
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_prompt_tone_with_persistence(muted, 0, proto_mode)
                                .await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                snap.prompt_tone_muted = muted;
                                snap.sync_boot_flags();
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_prompt_tone_with_persistence(muted, 0, proto_mode)
                    .await?;
                self.mark_connected_and_mutate(false, |snap| {
                    snap.prompt_tone_muted = muted;
                    snap.sync_boot_flags();
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_prompt_tone_muted(muted),
        }
    }

    pub async fn set_boot_default_input_async(
        &self,
        boot_default_source: Option<InputSource>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_boot_default_input_with_persistence_async(
            boot_default_source,
            SwitchPersistenceMode::Persistent,
        )
        .await
    }

    pub async fn set_boot_default_input_with_persistence_async(
        &self,
        boot_default_source: Option<InputSource>,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_boot_default_input")?;
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        let flags_val = if boot_default_source.is_some() {
            V2_FLAG_BOOT_SOURCE_OVERRIDE
        } else {
            0
        };
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(
                        RpcMethod::DeviceSetBootConfig,
                        json!({
                            "bootDefaultSource": boot_default_source,
                            "flagsMask": V2_FLAG_BOOT_SOURCE_OVERRIDE,
                            "flagsVal": flags_val,
                            "persistence": proto_mode,
                        }),
                        None,
                    )
                    .await
                {
                    Ok((_, val)) => {
                        self.set_daemon_reachable(true);
                        let cfg = decode_daemon_boot_config(val, "device.set_boot_config")?;
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.boot_config = cfg;
                            snap.prompt_tone_muted = cfg.prompt_tone_muted;
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let cfg = ctrl
                                .set_boot_config_with_persistence(
                                    boot_default_source,
                                    V2_FLAG_BOOT_SOURCE_OVERRIDE,
                                    flags_val,
                                    proto_mode,
                                )
                                .await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                snap.boot_config = cfg;
                                snap.prompt_tone_muted = cfg.prompt_tone_muted;
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let cfg = ctrl
                    .set_boot_config_with_persistence(
                        boot_default_source,
                        V2_FLAG_BOOT_SOURCE_OVERRIDE,
                        flags_val,
                        proto_mode,
                    )
                    .await?;
                self.mark_connected_and_mutate(false, |snap| {
                    snap.boot_config = cfg;
                    snap.prompt_tone_muted = cfg.prompt_tone_muted;
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.set_boot_default_input(boot_default_source)
            }
        }
    }

    /// 显式开关 USB 模式保持蓝牙连接（同步更新 `v2_cfg_t.flags bit5 = 0x20`）。
    pub async fn set_usb_keepalive_async(
        &self,
        enabled: bool,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_usb_keepalive")?;
        record_user_control_op();
        let proto_mode = PersistenceMode::from_bool(persist);
        let flags_val = if enabled { V2_FLAG_USB_KEEPALIVE } else { 0 };
        let (snap_connected, cached_boot_default) = {
            let guard = self.lock()?;
            (guard.connected, guard.boot_config.boot_default_source)
        };
        #[cfg(not(desktop))]
        let _ = snap_connected;
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                // `HID 0x29`/`F31 op 0x09` 会覆写 byte 0 `boot_default_source`，在线会话写入前先从守护进程读取最新值防止旧缓存误清开机默认源。
                let boot_default_source = if snap_connected {
                    match daemon.snapshot().await {
                        Ok((_, live)) => live.boot_default_source,
                        Err(_) => cached_boot_default,
                    }
                } else {
                    cached_boot_default
                };
                match daemon
                    .call_value(
                        RpcMethod::DeviceSetBootConfig,
                        json!({
                            "bootDefaultSource": boot_default_source,
                            "flagsMask": V2_FLAG_USB_KEEPALIVE,
                            "flagsVal": flags_val,
                            "persistence": proto_mode,
                        }),
                        None,
                    )
                    .await
                {
                    Ok((_, val)) => {
                        self.set_daemon_reachable(true);
                        let cfg = decode_daemon_boot_config(val, "device.set_boot_config")?;
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.boot_config = cfg;
                            snap.prompt_tone_muted = cfg.prompt_tone_muted;
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let live_boot_default = ctrl
                                .read_boot_config()
                                .await
                                .map_or(boot_default_source, |c| c.boot_default_source);
                            let cfg = ctrl
                                .set_boot_config_with_persistence(
                                    live_boot_default,
                                    V2_FLAG_USB_KEEPALIVE,
                                    flags_val,
                                    proto_mode,
                                )
                                .await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                snap.boot_config = cfg;
                                snap.prompt_tone_muted = cfg.prompt_tone_muted;
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let boot_default_source = ctrl
                    .read_boot_config()
                    .await
                    .map_or(cached_boot_default, |c| c.boot_default_source);
                let cfg = ctrl
                    .set_boot_config_with_persistence(
                        boot_default_source,
                        V2_FLAG_USB_KEEPALIVE,
                        flags_val,
                        proto_mode,
                    )
                    .await?;
                self.mark_connected_and_mutate(false, |snap| {
                    snap.boot_config = cfg;
                    snap.prompt_tone_muted = cfg.prompt_tone_muted;
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_usb_keepalive(enabled),
        }
    }
}

#[cfg(all(test, desktop))]
mod tests {
    use super::decode_daemon_boot_config;
    use crate::error::ErrorCode;

    #[test]
    fn decode_daemon_boot_config_rejects_malformed_json_without_fallback() {
        let malformed = serde_json::json!({ "unexpected": true });
        let err = decode_daemon_boot_config(malformed, "device.set_boot_config").unwrap_err();
        assert_eq!(err.code, ErrorCode::ProtocolError);
        assert_eq!(
            err.details
                .as_ref()
                .and_then(|d| d.get("reason"))
                .and_then(serde_json::Value::as_str),
            Some("daemon_rpc_protocol_error")
        );
        assert_eq!(
            err.details
                .as_ref()
                .and_then(|d| d.get("method"))
                .and_then(serde_json::Value::as_str),
            Some("device.set_boot_config")
        );
    }
}
