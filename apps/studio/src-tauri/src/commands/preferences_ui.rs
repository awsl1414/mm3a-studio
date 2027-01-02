//! 偏好持久化、原生液态玻璃、托盘窗口、桌宠、电源生命周期、自动化场景、系统通知与 Linux USB 授权 IPC 处理器。

#[cfg(desktop)]
use std::sync::Arc;

use mm3a_core::AppUpdatePreferences;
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
use crate::updater::{self, AppUpdateCheckResult, AppUpdateInstallResult, AppUpdaterRuntimeState};

use super::{broadcast_preferences, trace_clock, trace_generic_command};
#[cfg(desktop)]
use super::{broadcast_snapshot, trace_snapshot_command};

pub(super) async fn set_minimize_to_tray(
    app: &AppHandle,
    state: &StudioState,
    enabled: bool,
) -> Result<VisualPreferencesDto, CommandError> {
    let outcome = state
        .set_minimize_to_tray_with_change_async(enabled)
        .await?;
    if outcome.changed {
        broadcast_preferences(app, &outcome.preferences);
    }
    Ok(outcome.preferences)
}

pub(super) async fn set_visual_preferences(
    app: &AppHandle,
    state: &StudioState,
    preferences: VisualPreferencesDto,
) -> Result<VisualPreferencesDto, CommandError> {
    let outcome = state
        .set_visual_preferences_with_change_async(preferences)
        .await?;
    if !outcome.changed {
        return Ok(outcome.preferences);
    }
    let prefs = outcome.preferences;
    #[cfg(desktop)]
    {
        crate::tray::sync_desktop_locale(app, prefs.locale);
        crate::tray::sync_popover_window_prefs(app, prefs.popover_pinned);
        crate::liquid_glass::sync_appearance_preference_async(app, prefs.appearance_mode).await;
        if prefs.pure_monitor_mode {
            crate::mascot::destroy_mascot_window(app);
        }
        if prefs.launch_at_login != outcome.prev_launch_at_login {
            let launch_enabled = prefs.launch_at_login;
            let sync_result = tokio::task::spawn_blocking(move || {
                crate::autostart::sync_desktop_autostart(launch_enabled)
            })
            .await
            .map_err(|err| format!("开机自启同步任务执行异常：{err}"))
            .and_then(|res| res);
            if let Err(err) = sync_result {
                if let Ok(rb) = state
                    .rollback_launch_at_login_async(outcome.prev_launch_at_login)
                    .await
                    && rb.changed
                {
                    broadcast_preferences(app, &rb.preferences);
                }
                return Err(CommandError::internal(err));
            }
        }
    }
    broadcast_preferences(app, &prefs);
    Ok(prefs)
}

pub(super) fn get_app_update_preferences(state: &StudioState) -> AppUpdatePreferences {
    state.app_update_preferences()
}

pub(super) async fn set_app_update_preferences(
    app: &AppHandle,
    state: &StudioState,
    preferences: AppUpdatePreferences,
) -> Result<AppUpdatePreferences, CommandError> {
    let outcome = state
        .set_app_update_preferences_with_change_async(preferences)
        .await?;
    if outcome.changed {
        broadcast_preferences(app, &outcome.preferences);
    }
    Ok(outcome.preferences.app_update)
}

pub(super) async fn check_app_update(
    app: &AppHandle,
    state: &StudioState,
    updater_state: &AppUpdaterRuntimeState,
    include_prereleases: Option<bool>,
) -> Result<AppUpdateCheckResult, CommandError> {
    let started = trace_clock();
    let res = updater::check_app_update(app, state, updater_state, include_prereleases).await;
    trace_generic_command(
        state,
        "check_app_update",
        started,
        &res,
        serde_json::json!({
            "includePrereleases": include_prereleases,
            "updateAvailable": res.as_ref().ok().map(|r| r.update_available),
        }),
    );
    res
}

pub(super) async fn install_app_update(
    app: &AppHandle,
    state: &StudioState,
    updater_state: &AppUpdaterRuntimeState,
    auto_restart: Option<bool>,
) -> Result<AppUpdateInstallResult, CommandError> {
    let started = trace_clock();
    let restart = auto_restart.unwrap_or(false);
    let res = updater::download_and_install_app_update(app, state, updater_state, restart).await;
    trace_generic_command(
        state,
        "install_app_update",
        started,
        &res,
        serde_json::json!({
            "autoRestart": restart,
        }),
    );
    res
}

pub(super) async fn restart_to_apply_update(
    app: &AppHandle,
    state: &StudioState,
    updater_state: &AppUpdaterRuntimeState,
) -> Result<(), CommandError> {
    let started = trace_clock();
    let res = updater::restart_to_apply_update(app, state, updater_state).await;
    trace_generic_command(
        state,
        "restart_to_apply_update",
        started,
        &res,
        serde_json::json!({}),
    );
    res
}

pub(super) async fn open_app_update_url(url: String) -> Result<String, CommandError> {
    tokio::task::spawn_blocking(move || updater::open_app_update_url_blocking(&url))
        .await
        .map_err(|err| CommandError::internal(format!("异步打开应用更新链接任务异常：{err}")))?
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

pub(super) async fn apply_window_liquid_glass(
    app: &AppHandle,
    glass_state: &LiquidGlassRuntimeState,
    req: &LiquidGlassApplyRequest,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    liquid_glass::apply_window_glass_async(app, glass_state, req).await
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
    state: &StudioState,
    automation: &AutomationRuntime,
) -> Result<AutomationStateDto, CommandError> {
    if let Ok(snap) = state.snapshot() {
        automation.sync_master_volume_max(snap.master_volume_max);
    }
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
    if let Ok(snap) = state.snapshot() {
        automation.sync_master_volume_max(snap.master_volume_max);
    }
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
