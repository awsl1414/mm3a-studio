//! 输入源、声道反转、自动休眠、定时关机与策略驱动开关统一路由。

use std::sync::Arc;

use mm3a_core::Mm3aController;
use mm3a_core::session::record_user_control_op;
use mm3a_protocol::{FirmwareTrack, InputSource, SleepConfig};
use serde_json::json;

use super::{apply_input_source_to_snapshot, validate_off_timer, validate_sleep_timeout};
use crate::dto::{SwitchActionPayload, SwitchPersistenceRequest};
use crate::error::{CommandError, ErrorCode};
use crate::services::backend_router::ActiveBackend;
use crate::services::discovery_loop::{
    request_input_switch_handoff_reattach, schedule_input_switch_expiry_check,
    schedule_proactive_ble_discovery_after,
};
use crate::snapshot::{StudioSnapshotDto, StudioState};
use crate::switch_policy::{
    SwitchControlId, SwitchPersistenceMode, policy_entry_for_track,
    resolve_switch_persistence_for_track,
};

/// 双链路或纯 BLE 非物理交接切源的宽限期（ms）。
pub(crate) const INPUT_SWITCH_GRACE_STANDARD_MS: u64 = 2_200;
/// 单链路物理交接切源的宽限期（ms，覆盖 USB 卸载/重枚举 + 800 ms 建流避让或 BLE 冷启广播）。
pub(crate) const INPUT_SWITCH_GRACE_HANDOFF_MS: u64 = 3_500;
/// 桌面无 BLE 下切离 USB 后主动补扫 BLE 的延迟（ms），替代 9 s 周期扫。
pub(crate) const INPUT_SWITCH_PROACTIVE_BLE_DELAY_MS: u64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InputSwitchGracePlan {
    pub(crate) grace_ms: u64,
    pub(crate) expects_physical_handoff: bool,
    pub(crate) needs_proactive_ble_discovery: bool,
}

/// 根据当前源、目标源、固件轨与实时传输拓扑计算切源宽限期与主动补链计划。
pub(crate) const fn plan_input_switch_grace(
    current_source: InputSource,
    target_source: InputSource,
    track: FirmwareTrack,
    has_hid: bool,
    has_ble: bool,
) -> InputSwitchGracePlan {
    let leaving_usb_without_ble = !matches!(target_source, InputSource::Usb)
        && !has_ble
        && (matches!(current_source, InputSource::Usb) || has_hid);
    let v2_lite_entering_usb = matches!(target_source, InputSource::Usb)
        && matches!(track, FirmwareTrack::V2Lite)
        && !has_hid;
    let expects_physical_handoff = leaving_usb_without_ble || v2_lite_entering_usb;
    InputSwitchGracePlan {
        grace_ms: if expects_physical_handoff {
            INPUT_SWITCH_GRACE_HANDOFF_MS
        } else {
            INPUT_SWITCH_GRACE_STANDARD_MS
        },
        expects_physical_handoff,
        needs_proactive_ble_discovery: leaving_usb_without_ble,
    }
}

#[cfg(desktop)]
fn infer_snapshot_transports(snap: &StudioSnapshotDto) -> (bool, bool) {
    let has_hid = snap.can_control_off_timer
        || snap.transport_mode == "usb_hid"
        || snap.transport_mode == "usb_hid+ble_gaia";
    let has_ble = snap.transport_mode == "ble_gaia" || snap.transport_mode == "usb_hid+ble_gaia";
    (has_hid, has_ble)
}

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

    fn arm_input_switch_grace(&self, plan: InputSwitchGracePlan) {
        let remaining = self.extend_input_switch_grace_window(plan.grace_ms);
        if plan.expects_physical_handoff {
            request_input_switch_handoff_reattach(remaining);
        } else {
            // 双链切源宽限期结束后仍需执行一次对账刷新，避免守护进程在宽限期内发出的拓扑变化事件被永久吞掉。
            schedule_input_switch_expiry_check(remaining);
        }
        if plan.needs_proactive_ble_discovery {
            schedule_proactive_ble_discovery_after(INPUT_SWITCH_PROACTIVE_BLE_DELAY_MS);
        }
    }

    fn annotate_handoff_error_if_in_grace(&self, err: &mut CommandError) {
        if !self.is_in_input_switch_grace_window() {
            return;
        }
        let reason = err.detail_reason().unwrap_or("");
        let non_handoff = matches!(
            reason,
            "ble_guard_non_bt_rejected"
                | "acm8625s_i2c_nack"
                | "ota_in_progress_blocked"
                | "community_network_error"
                | "community_rate_limited"
                | "community_server_error"
        );
        if !non_handoff && matches!(err.code, ErrorCode::TransportIo | ErrorCode::DeviceNotFound) {
            err.mark_switch_handoff_pending();
        }
    }

    async fn execute_controller_input_switch(
        &self,
        ctrl: &Arc<Mm3aController>,
        input_source: InputSource,
        current_source: InputSource,
        current_track: FirmwareTrack,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let (has_hid, has_ble) = ctrl.transport_status().await;
        let track = if ctrl.needs_capability_probe() {
            current_track
        } else {
            ctrl.track()
        };
        if ctrl.timing().input_switch_settle_ms > 0 {
            let plan =
                plan_input_switch_grace(current_source, input_source, track, has_hid, has_ble);
            self.arm_input_switch_grace(plan);
        }
        match ctrl.set_input_source(input_source).await {
            Ok(()) => {
                // W132-A 切离 USB 或双链 HID→BLE 透明容灾会在同一调用内卸载失效 HID 句柄，
                // 须即时重读真实链路状态同步 transport_mode 与 can_control_off_timer；
                // 单链物理交接暂为 (false, false) 时保留宽限期乐观在线态与原字段，避免假离线闪烁。
                let (post_has_hid, post_has_ble) = ctrl.transport_status().await;
                let keep_usb_keepalive = if post_has_hid || post_has_ble {
                    !post_has_hid && post_has_ble
                } else {
                    !has_hid && has_ble
                };
                self.mark_connected_and_mutate(false, |snap| {
                    apply_input_source_to_snapshot(snap, input_source, keep_usb_keepalive, false);
                    if let Some(next_mode) = match (post_has_hid, post_has_ble) {
                        (true, true) => Some("usb_hid+ble_gaia"),
                        (true, false) => Some("usb_hid"),
                        (false, true) => Some("ble_gaia"),
                        (false, false) => None,
                    } {
                        next_mode.clone_into(&mut snap.transport_mode);
                        snap.can_control_off_timer = post_has_hid;
                    }
                })
            }
            Err(err) => {
                let mut cmd_err = CommandError::from(err);
                self.annotate_handoff_error_if_in_grace(&mut cmd_err);
                Err(cmd_err)
            }
        }
    }

    async fn execute_single_input_source_switch(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_input_source")?;
        tracing::info!(?input_source, "收到输入源切换请求");
        record_user_control_op();
        let (current_source, current_track) = self
            .lock()
            .map_or((InputSource::Usb, FirmwareTrack::Stock125), |s| {
                (s.input_source, s.firmware_track)
            });
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let (snap_has_hid, snap_has_ble, snap_connected) =
                    self.lock().map_or((false, false, false), |s| {
                        let (h, b) = infer_snapshot_transports(&s);
                        (h, b, s.connected)
                    });
                if snap_connected {
                    let plan = plan_input_switch_grace(
                        current_source,
                        input_source,
                        current_track,
                        snap_has_hid,
                        snap_has_ble,
                    );
                    self.arm_input_switch_grace(plan);
                }
                match daemon.set_input_source(input_source, None).await {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        let dual_leaving_usb = snap_has_hid
                            && snap_has_ble
                            && !matches!(input_source, InputSource::Usb);
                        self.mark_connected_and_mutate(true, |snap| {
                            let keep = !snap.can_control_off_timer;
                            apply_input_source_to_snapshot(snap, input_source, keep, false);
                            if dual_leaving_usb {
                                "ble_gaia".clone_into(&mut snap.transport_mode);
                                snap.can_control_off_timer = false;
                            }
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return self
                                .execute_controller_input_switch(
                                    &ctrl,
                                    input_source,
                                    current_source,
                                    current_track,
                                )
                                .await;
                        }
                        let mut cmd_err = CommandError::from(err);
                        self.annotate_handoff_error_if_in_grace(&mut cmd_err);
                        Err(cmd_err)
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                self.execute_controller_input_switch(
                    &ctrl,
                    input_source,
                    current_source,
                    current_track,
                )
                .await
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                let mut res = self.set_input_source(input_source);
                if let Err(ref mut cmd_err) = res {
                    self.annotate_handoff_error_if_in_grace(cmd_err);
                }
                res
            }
        }
    }

    /// 内部切源实现（经后端 single-flight latest-wins 合并，不含最终错误对账收敛），
    /// 供 Tauri IPC 命令经 `finish_snapshot_command` 与 `set_input_source_async` 共用。
    pub(crate) async fn set_input_source_raw_async(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.ensure_not_ota_active("set_input_source")?;
        self.input_switch_coalescer
            .run(
                input_source,
                |target| self.execute_single_input_source_switch(target),
                |err| async move {
                    let _ = self.reconcile_after_control_error(&err).await;
                },
            )
            .await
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
