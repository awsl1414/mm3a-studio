//! 偏好持久化、原生液态玻璃、托盘窗口、桌宠、电源生命周期、自动化场景、系统通知与 Linux USB 授权 IPC 处理器。

use std::sync::Arc;

use tauri::AppHandle;
#[cfg(desktop)]
use tauri::Emitter;

#[cfg(desktop)]
use crate::automation_runtime::{
    AUTOMATION_EVENT, AutomationRuntime, AutomationStateDto, HotkeyAction,
};
#[cfg(desktop)]
use crate::dto::{EvaluateForegroundAppRequest, SyncAutomationConfigRequest};
use crate::dto::{
    NotificationDispatchResultDto, NotificationPermissionDto, SendSystemNotificationRequest,
};
use crate::error::CommandError;
#[cfg(desktop)]
use crate::linux_udev::{
    LinuxUsbAuthResultDto, LinuxUsbPermissionStatusDto, inspect_linux_usb_permission,
    install_linux_udev_rules_blocking,
};
use crate::liquid_glass::{
    self, LiquidGlassApplyRequest, LiquidGlassCapabilitiesDto, LiquidGlassRuntimeState,
};
use crate::power_events::{PowerLifecycleCoordinator, PowerLifecycleStatusDto};
#[cfg(desktop)]
use crate::state::{SnapshotNotifier, StudioSnapshotDto};
use crate::state::{StudioState, VisualPreferencesDto};

#[cfg(desktop)]
use super::trace_snapshot_command;
use super::{broadcast_preferences, broadcast_snapshot, trace_clock, trace_generic_command};

pub(super) async fn set_minimize_to_tray(
    app: &AppHandle,
    state: &StudioState,
    enabled: bool,
) -> Result<VisualPreferencesDto, CommandError> {
    let (snapshot, prefs) = state.set_minimize_to_tray_async(enabled).await?;
    broadcast_snapshot(app, &snapshot);
    broadcast_preferences(app, &prefs);
    Ok(prefs)
}

pub(super) async fn set_visual_preferences(
    app: &AppHandle,
    state: &StudioState,
    preferences: VisualPreferencesDto,
) -> Result<VisualPreferencesDto, CommandError> {
    #[cfg(target_os = "linux")]
    let prev_launch_at_login = state.launch_at_login();
    let (snapshot, prefs) = state.set_visual_preferences_async(preferences).await?;
    #[cfg(desktop)]
    {
        crate::tray::sync_desktop_locale(app, prefs.locale);
        crate::tray::sync_popover_window_prefs(app, prefs.popover_pinned);
        crate::liquid_glass::sync_appearance_preference_async(app, prefs.appearance_mode).await;
        if prefs.pure_monitor_mode {
            crate::mascot::destroy_mascot_window(app);
        }
    }
    #[cfg(target_os = "linux")]
    if prefs.launch_at_login != prev_launch_at_login {
        let launch_enabled = prefs.launch_at_login;
        let _ = tokio::task::spawn_blocking(move || {
            crate::autostart::sync_linux_autostart(launch_enabled);
        })
        .await;
    }
    broadcast_snapshot(app, &snapshot);
    broadcast_preferences(app, &prefs);
    Ok(prefs)
}

#[cfg(desktop)]
pub(super) async fn get_linux_usb_permission_status() -> LinuxUsbPermissionStatusDto {
    tokio::task::spawn_blocking(inspect_linux_usb_permission)
        .await
        .unwrap_or_else(|_| inspect_linux_usb_permission())
}

#[cfg(desktop)]
pub(super) async fn install_linux_udev_rules(
    app: &AppHandle,
    state: &StudioState,
) -> Result<LinuxUsbAuthResultDto, CommandError> {
    let result = tokio::task::spawn_blocking(install_linux_udev_rules_blocking)
        .await
        .map_err(|err| CommandError::internal(format!("执行 Linux USB 授权任务异常：{err}")))??;

    if result.authorized {
        let app_for_updates = app.clone();
        let notifier: SnapshotNotifier = Arc::new(move |snapshot| {
            broadcast_snapshot(&app_for_updates, snapshot);
        });
        if let Ok(updated) = state
            .refresh_snapshot_for_user_request(Some(&notifier))
            .await
        {
            broadcast_snapshot(app, &updated);
        }
    }

    Ok(result)
}

pub(super) fn get_liquid_glass_capabilities(
    app: &AppHandle,
    glass_state: &LiquidGlassRuntimeState,
) -> LiquidGlassCapabilitiesDto {
    liquid_glass::get_capabilities(app, glass_state)
}

pub(super) fn apply_window_liquid_glass(
    app: &AppHandle,
    glass_state: &LiquidGlassRuntimeState,
    req: &LiquidGlassApplyRequest,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    liquid_glass::apply_window_glass(app, glass_state, req)
}

pub(super) fn get_system_color_scheme(app: &AppHandle) -> String {
    liquid_glass::detect_system_color_scheme(app).to_owned()
}

pub(super) fn get_power_lifecycle_status(
    power: &PowerLifecycleCoordinator,
) -> PowerLifecycleStatusDto {
    power.status()
}

#[cfg(desktop)]
pub(super) fn get_automation_state(
    automation: &AutomationRuntime,
) -> Result<AutomationStateDto, CommandError> {
    automation.state()
}

#[cfg(desktop)]
pub(super) async fn sync_automation_config(
    app: &AppHandle,
    state: &StudioState,
    automation: &AutomationRuntime,
    req: SyncAutomationConfigRequest,
) -> Result<AutomationStateDto, CommandError> {
    let started = trace_clock();
    let hotkey_count = req.hotkeys.len();
    let rule_count = req.scene_rules.len();
    let res = automation
        .sync_config_async(req.hotkeys, req.scene_rules)
        .await;
    trace_generic_command(
        state,
        "sync_automation_config",
        started,
        &res,
        serde_json::json!({ "hotkeyCount": hotkey_count, "ruleCount": rule_count }),
    );
    let next_state = res?;
    let _ = app.emit(AUTOMATION_EVENT, &next_state);
    Ok(next_state)
}

#[cfg(desktop)]
pub(super) async fn trigger_hotkey_action(
    app: &AppHandle,
    state: &StudioState,
    automation: &AutomationRuntime,
    action: HotkeyAction,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    if action == HotkeyAction::OpenTray {
        crate::tray::show_popover_window(app)?;
    }
    let res = automation.execute_hotkey_action(state, action).await;
    trace_snapshot_command(state, "trigger_hotkey_action", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    if let Ok(auto_state) = automation.state() {
        let _ = app.emit(AUTOMATION_EVENT, &auto_state);
    }
    Ok(snapshot)
}

#[cfg(desktop)]
pub(super) async fn evaluate_foreground_app(
    app: &AppHandle,
    state: &StudioState,
    automation: &AutomationRuntime,
    req: EvaluateForegroundAppRequest,
) -> Result<AutomationStateDto, CommandError> {
    let started = trace_clock();
    let process_name = req.process_name.clone();
    let res = automation
        .evaluate_foreground_process(state, &req.process_name, req.audio_output.as_deref(), None)
        .await;
    trace_generic_command(
        state,
        "evaluate_foreground_app",
        started,
        &res,
        serde_json::json!({ "processName": process_name }),
    );
    let (next_state, maybe_snapshot) = res?;
    if let Some(snapshot) = maybe_snapshot {
        broadcast_snapshot(app, &snapshot);
    }
    let _ = app.emit(AUTOMATION_EVENT, &next_state);
    Ok(next_state)
}

pub(super) async fn get_notification_permission(app: AppHandle) -> NotificationPermissionDto {
    crate::notifications::permission_state_async(app).await
}

pub(super) async fn request_notification_permission(
    app: AppHandle,
) -> Result<NotificationPermissionDto, CommandError> {
    crate::notifications::request_permission_async(app).await
}

pub(super) async fn send_system_notification(
    app: &AppHandle,
    state: &StudioState,
    req: SendSystemNotificationRequest,
) -> Result<NotificationDispatchResultDto, CommandError> {
    let started = trace_clock();
    let category = req.category;
    let res = Ok(crate::notifications::dispatch_async(app, state, &req).await);
    trace_generic_command(
        state,
        "send_system_notification",
        started,
        &res,
        serde_json::json!({
            "category": category,
            "sent": res.as_ref().ok().map(|dto| dto.sent),
            "skipReason": res.as_ref().ok().and_then(|dto| dto.skip_reason),
        }),
    );
    res
}
