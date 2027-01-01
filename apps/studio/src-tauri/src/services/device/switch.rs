//! 输入源、声道反转、自动休眠、定时关机与策略驱动开关统一路由。

use mm3a_core::session::record_user_control_op;
use mm3a_protocol::{FirmwareTrack, InputSource, SleepConfig};
use serde_json::json;

use super::{apply_input_source_to_snapshot, validate_off_timer, validate_sleep_timeout};
use crate::dto::{SwitchActionPayload, SwitchPersistenceRequest};
use crate::error::CommandError;
use crate::services::backend_router::ActiveBackend;
use crate::snapshot::{StudioSnapshotDto, StudioState};
use crate::switch_policy::{
    SwitchControlId, SwitchPersistenceMode, policy_entry_for_track,
    resolve_switch_persistence_for_track,
};

impl StudioState {
    pub fn set_input_source(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_input_source")?;
        self.mutate_connected(|snap| {
            if !snap.capabilities.supports_hid_input_switch
                && !snap.capabilities.supports_ble_gaia_f23
            {
                return Err(CommandError::unsupported_capability(
                    "input_source_switch",
                    FirmwareTrack::V2Lite,
                    snap.firmware_track,
                ));
            }
            apply_input_source_to_snapshot(snap, input_source, false, false);
            Ok(())
        })
    }

    /// 内部切源实现（不含错误对账收敛），供 Tauri IPC 命令经 `finish_snapshot_command` 单点收敛。
    pub(crate) async fn set_input_source_raw_async(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_input_source")?;
        tracing::info!(?input_source, "收到输入源切换请求");
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon.set_input_source(input_source, None).await {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| {
                            let keep = !snap.can_control_off_timer;
                            apply_input_source_to_snapshot(snap, input_source, keep, false);
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (has_hid, has_ble) = ctrl.transport_status().await;
                            ctrl.set_input_source(input_source).await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                apply_input_source_to_snapshot(
                                    snap,
                                    input_source,
                                    !has_hid && has_ble,
                                    false,
                                );
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (has_hid, has_ble) = ctrl.transport_status().await;
                ctrl.set_input_source(input_source).await?;
                self.mark_connected_and_mutate(false, |snap| {
                    apply_input_source_to_snapshot(snap, input_source, !has_hid && has_ble, false);
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_input_source(input_source),
        }
    }

    #[cfg(any(desktop, test))]
    pub async fn set_input_source_async(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let res = self.set_input_source_raw_async(input_source).await;
        self.finalize_control_result(res).await
    }

    pub fn set_lr_reverse(&self, reversed: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_lr_reverse")?;
        self.mutate_connected(|snap| {
            if !snap.capabilities.supports_hid_lr_reverse
                && !snap.capabilities.supports_ble_gaia_f30
            {
                return Err(CommandError::unsupported_capability(
                    "lr_reverse",
                    FirmwareTrack::V2Lite,
                    snap.firmware_track,
                ));
            }
            snap.lr_reverse = reversed;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_auto_sleep(&self, sleep: SleepConfig) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_auto_sleep")?;
        validate_sleep_timeout(sleep)?;
        self.mutate_connected(|snap| {
            if !snap.capabilities.supports_hid_auto_sleep
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "auto_sleep",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
            snap.sleep.timeout_sec = sleep.timeout_sec;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_off_timer(
        &self,
        enabled: bool,
        minutes: u8,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_off_timer")?;
        validate_off_timer(enabled, minutes)?;
        self.mutate_connected(|snap| {
            if !snap.can_control_off_timer {
                return Err(CommandError::device_not_found(
                    "倒计时关机仅支持通过 USB-C 连接设置，纯蓝牙模式下不可用",
                    Some(json!({ "reason": "hid_not_connected" })),
                ));
            }
            snap.sleep.off_timer_enabled = enabled;
            snap.sleep.off_timer_minutes = if enabled { minutes } else { 0 };
            Ok(())
        })
    }

    /// 独立纯 RAM 定时关机写入（`HID 0x2E`），绝不借道 `set_auto_sleep` 触发无谓 NVRAM 擦写。
    pub async fn set_off_timer_async(
        &self,
        enabled: bool,
        minutes: u8,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_off_timer")?;
        validate_off_timer(enabled, minutes)?;
        record_user_control_op();
        let mins = if enabled { minutes } else { 0 };
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon.set_off_timer(enabled, mins, None).await {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.sleep.off_timer_enabled = enabled;
                            snap.sleep.off_timer_minutes = mins;
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_off_timer(enabled, mins).await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                snap.sleep.off_timer_enabled = enabled;
                                snap.sleep.off_timer_minutes = mins;
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_off_timer(enabled, mins).await?;
                self.mark_connected_and_mutate(false, |snap| {
                    snap.sleep.off_timer_enabled = enabled;
                    snap.sleep.off_timer_minutes = mins;
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_off_timer(enabled, mins),
        }
    }

    /// 策略驱动的统一开关写入入口：按当前固件轨道真实能力校验临时/持久合法性并透传 `PersistenceMode`。
    pub async fn set_switch_with_persistence_async(
        &self,
        req: &SwitchPersistenceRequest,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let current_track = self.lock()?.firmware_track;
        let resolved_mode = resolve_switch_persistence_for_track(
            req.action.switch_id(),
            current_track,
            req.persistence,
        )?;
        let persist = resolved_mode.as_persist_bool();
        match &req.action {
            SwitchActionPayload::LrReverse { reversed } => {
                self.set_lr_reverse_with_persistence_async(*reversed, resolved_mode)
                    .await
            }
            SwitchActionPayload::AutoSleep { sleep } => {
                self.set_auto_sleep_with_persistence_async(*sleep, resolved_mode)
                    .await
            }
            SwitchActionPayload::LedState { led } => {
                let mut next_led = *led;
                next_led.persist = persist;
                self.set_led_state_async(next_led).await
            }
            SwitchActionPayload::LrBalance { balance_db } => {
                self.set_lr_balance_with_persistence_async(*balance_db, resolved_mode)
                    .await
            }
            SwitchActionPayload::PromptToneMuted { muted } => {
                self.set_prompt_tone_muted_with_persistence_async(*muted, resolved_mode)
                    .await
            }
            SwitchActionPayload::BtGameMode { enabled } => {
                self.set_bt_game_mode_with_persistence_async(*enabled, resolved_mode)
                    .await
            }
            SwitchActionPayload::MonoDownmix { enabled } => {
                self.set_mono_downmix_async(*enabled).await
            }
            SwitchActionPayload::OffTimer { enabled, minutes } => {
                self.set_off_timer_async(*enabled, *minutes).await
            }
            SwitchActionPayload::BootDefaultInput {
                boot_default_source,
            } => {
                self.set_boot_default_input_with_persistence_async(
                    *boot_default_source,
                    resolved_mode,
                )
                .await
            }
            SwitchActionPayload::MultipointLabs {
                enabled,
                acknowledge_labs_risk,
                disable_ldac_automatically,
            } => {
                self.set_multipoint_labs_with_persistence_async(
                    *enabled,
                    *acknowledge_labs_risk,
                    *disable_ldac_automatically,
                    resolved_mode,
                )
                .await
            }
        }
    }

    pub async fn set_lr_reverse_async(
        &self,
        reversed: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let track = self.lock()?.firmware_track;
        let default_mode = policy_entry_for_track(SwitchControlId::LrReverse, track).default_mode;
        self.set_lr_reverse_with_persistence_async(reversed, default_mode)
            .await
    }

    pub async fn set_lr_reverse_with_persistence_async(
        &self,
        reversed: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_lr_reverse")?;
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_lr_reverse_with_persistence(reversed, proto_mode, None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.lr_reverse = reversed;
                            snap.sync_boot_flags();
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_lr_reverse_with_persistence(reversed, proto_mode)
                                .await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                snap.lr_reverse = reversed;
                                snap.sync_boot_flags();
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_lr_reverse_with_persistence(reversed, proto_mode)
                    .await?;
                self.mark_connected_and_mutate(false, |snap| {
                    snap.lr_reverse = reversed;
                    snap.sync_boot_flags();
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_lr_reverse(reversed),
        }
    }

    pub async fn set_auto_sleep_async(
        &self,
        sleep: SleepConfig,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_auto_sleep_with_persistence_async(sleep, SwitchPersistenceMode::Persistent)
            .await
    }

    pub async fn set_auto_sleep_with_persistence_async(
        &self,
        sleep: SleepConfig,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_auto_sleep")?;
        validate_sleep_timeout(sleep)?;
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_auto_sleep_with_persistence(
                        sleep.auto_sleep_enabled,
                        Some(sleep.timeout_sec),
                        proto_mode,
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
                            snap.sleep.timeout_sec = sleep.timeout_sec;
                            snap.sync_boot_flags();
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_auto_sleep_with_persistence(
                                sleep.auto_sleep_enabled,
                                proto_mode,
                            )
                            .await?;
                            ctrl.set_sleep_timeout_with_persistence(sleep.timeout_sec, proto_mode)
                                .await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
                                snap.sleep.timeout_sec = sleep.timeout_sec;
                                snap.sync_boot_flags();
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_auto_sleep_with_persistence(sleep.auto_sleep_enabled, proto_mode)
                    .await?;
                ctrl.set_sleep_timeout_with_persistence(sleep.timeout_sec, proto_mode)
                    .await?;
                self.mark_connected_and_mutate(false, |snap| {
                    snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
                    snap.sleep.timeout_sec = sleep.timeout_sec;
                    snap.sync_boot_flags();
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_auto_sleep(sleep),
        }
    }
}
