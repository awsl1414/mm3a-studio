// Tauri 2 的 #[tauri::command] 要求 AppHandle 与 State<'_, T> 按值传入以实现 CommandArg。
#![allow(clippy::needless_pass_by_value)]

use std::sync::Arc;
#[cfg(feature = "dev-debug")]
use std::time::Instant;

use mm3a_ai::{
    AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiMascotReply,
    AiMascotRequest, AiPeqRequest, AiPeqSuggestion,
};
use mm3a_protocol::{EqPreset, FirmwareTrack, InputSource, LedConfig, PeqBand, SleepConfig};
#[cfg(feature = "dev-debug")]
use tauri::Manager;
use tauri::{AppHandle, Emitter, State};

use crate::ai::AiRuntimeState;
use crate::automation_runtime::{
    AUTOMATION_EVENT, AutomationRuntime, AutomationStateDto, HotkeyAction,
};
use crate::bridge::open_community_web_command;
use crate::dto::{
    AiStatusDto, ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult, BuildPatchFotRequest,
    CommunityFavoriteResultDto, CommunityLikeResultDto, CommunityLoginRequest,
    CommunityPresetRemoteDto, CommunityRegionDto, CommunityRegisterRequest,
    CommunityRegisterResultDto, CommunitySessionDto, CommunityTagDto, DebugRamSnapshotDto,
    EvaluateForegroundAppRequest, FrPointDto, I2cRegisterSnapshotDto,
    NotificationDispatchResultDto, NotificationPermissionDto, OfficialFrCatalogDto,
    OtaPreflightDto, PatchFotInspectDto, PublishPresetRequest, SaveAiConfigRequest,
    SendSystemNotificationRequest, StartBleOtaRequest, SwitchPersistenceRequest,
    SyncAutomationConfigRequest,
};
use crate::error::CommandError;
use crate::linux_udev::{
    LinuxUsbAuthResultDto, LinuxUsbPermissionStatusDto, inspect_linux_usb_permission,
    install_linux_udev_rules_blocking,
};
use crate::liquid_glass::{
    self, LiquidGlassApplyRequest, LiquidGlassCapabilitiesDto, LiquidGlassRuntimeState,
};
use crate::power_events::{PowerLifecycleCoordinator, PowerLifecycleStatusDto};
use crate::state::{
    OtaStatusDto, SnapshotNotifier, StudioSnapshotDto, StudioState, VisualPreferencesDto,
};
use crate::switch_policy::{SwitchPolicyEntry, switch_policy_table_for_track};

pub const SNAPSHOT_EVENT: &str = "studio://snapshot-updated";
pub const PREFERENCES_EVENT: &str = "studio://preferences-updated";

#[cfg(feature = "dev-debug")]
fn error_code_label(err: &CommandError) -> String {
    serde_json::to_value(err.code)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{:?}", err.code))
}

#[cfg(feature = "dev-debug")]
fn trace_snapshot_command(
    state: &StudioState,
    name: &'static str,
    started: Instant,
    result: &Result<StudioSnapshotDto, CommandError>,
) {
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match result {
        Ok(snap) => state.record_dev_trace(
            "command",
            name,
            true,
            Some(duration_ms),
            Some(snap.revision),
            None,
            serde_json::json!({
                "connected": snap.connected,
                "track": snap.firmware_track,
                "transportMode": snap.transport_mode,
            }),
        ),
        Err(err) => state.record_dev_trace(
            "command",
            name,
            false,
            Some(duration_ms),
            None,
            Some(error_code_label(err)),
            serde_json::json!({
                "details": err.details,
            }),
        ),
    }
}

#[cfg(not(feature = "dev-debug"))]
#[derive(Clone, Copy)]
struct TraceClock;

#[cfg(not(feature = "dev-debug"))]
fn trace_snapshot_command(
    _state: &StudioState,
    _name: &'static str,
    _started: TraceClock,
    _result: &Result<StudioSnapshotDto, CommandError>,
) {
}

#[cfg(feature = "dev-debug")]
fn trace_generic_command<T>(
    state: &StudioState,
    name: &'static str,
    started: Instant,
    result: &Result<T, CommandError>,
    detail: serde_json::Value,
) {
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match result {
        Ok(_) => {
            state.record_dev_trace("command", name, true, Some(duration_ms), None, None, detail);
        }
        Err(err) => {
            state.record_dev_trace(
                "command",
                name,
                false,
                Some(duration_ms),
                None,
                Some(error_code_label(err)),
                serde_json::json!({
                    "context": detail,
                    "details": err.details,
                }),
            );
        }
    }
}

#[cfg(not(feature = "dev-debug"))]
fn trace_generic_command<T>(
    _state: &StudioState,
    _name: &'static str,
    _started: TraceClock,
    _result: &Result<T, CommandError>,
    _detail: serde_json::Value,
) {
}

#[cfg(feature = "dev-debug")]
fn trace_clock() -> Instant {
    Instant::now()
}

#[cfg(not(feature = "dev-debug"))]
const fn trace_clock() -> TraceClock {
    TraceClock
}

pub fn broadcast_snapshot(app: &AppHandle, snapshot: &StudioSnapshotDto) {
    #[cfg(feature = "dev-debug")]
    if let Some(st) = app.try_state::<StudioState>() {
        st.record_dev_trace(
            "event",
            SNAPSHOT_EVENT,
            true,
            None,
            Some(snapshot.revision),
            None,
            serde_json::json!({
                "connected": snapshot.connected,
                "track": snapshot.firmware_track,
                "transportMode": snapshot.transport_mode,
                "otaPhase": snapshot.ota.phase,
            }),
        );
    }
    let _ = app.emit(SNAPSHOT_EVENT, snapshot);
    crate::notifications::observe_snapshot_transitions(app, snapshot);
}

pub(crate) fn broadcast_preferences(app: &AppHandle, prefs: &VisualPreferencesDto) {
    #[cfg(feature = "dev-debug")]
    if let Some(st) = app.try_state::<StudioState>() {
        st.record_dev_trace(
            "event",
            PREFERENCES_EVENT,
            true,
            None,
            None,
            None,
            serde_json::json!({
                "theme": prefs.theme,
                "locale": prefs.locale,
                "minimizeToTray": prefs.minimize_to_tray,
                "popoverPinned": prefs.popover_pinned,
            }),
        );
    }
    let _ = app.emit(PREFERENCES_EVENT, prefs);
}

#[tauri::command]
pub async fn get_studio_snapshot(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let app_for_updates = app.clone();
    let notifier: SnapshotNotifier = Arc::new(move |snapshot| {
        broadcast_snapshot(&app_for_updates, snapshot);
    });
    let res = state
        .refresh_snapshot_for_user_request(Some(&notifier))
        .await;
    trace_snapshot_command(&state, "get_studio_snapshot", started, &res);
    res
}

#[tauri::command]
pub async fn set_input_source(
    app: AppHandle,
    state: State<'_, StudioState>,
    input_source: InputSource,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_input_source_async(input_source).await;
    trace_snapshot_command(&state, "set_input_source", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_master_volume(
    app: AppHandle,
    state: State<'_, StudioState>,
    volume: u8,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_master_volume_async(volume).await;
    trace_snapshot_command(&state, "set_master_volume", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_mute(
    app: AppHandle,
    state: State<'_, StudioState>,
    muted: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_mute_async(muted).await;
    trace_snapshot_command(&state, "set_mute", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_lr_reverse(
    app: AppHandle,
    state: State<'_, StudioState>,
    reversed: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_lr_reverse_async(reversed).await;
    trace_snapshot_command(&state, "set_lr_reverse", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_auto_sleep(
    app: AppHandle,
    state: State<'_, StudioState>,
    sleep: SleepConfig,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_auto_sleep_async(sleep).await;
    trace_snapshot_command(&state, "set_auto_sleep", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_eq_preset(
    app: AppHandle,
    state: State<'_, StudioState>,
    preset: EqPreset,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_eq_preset_async(preset).await;
    trace_snapshot_command(&state, "set_eq_preset", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_peq_band(
    app: AppHandle,
    state: State<'_, StudioState>,
    band: PeqBand,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_peq_band_async(band).await;
    trace_snapshot_command(&state, "set_peq_band", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn apply_peq_bands(
    app: AppHandle,
    state: State<'_, StudioState>,
    bands: Vec<PeqBand>,
    pre_gain_db: f32,
    persist: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .apply_peq_bands_async(bands, pre_gain_db, persist)
        .await;
    trace_snapshot_command(&state, "apply_peq_bands", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_pre_gain_db(
    app: AppHandle,
    state: State<'_, StudioState>,
    pre_gain_db: f32,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_pre_gain_db_async(pre_gain_db).await;
    trace_snapshot_command(&state, "set_pre_gain_db", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_led_state(
    app: AppHandle,
    state: State<'_, StudioState>,
    led: LedConfig,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_led_state_async(led).await;
    trace_snapshot_command(&state, "set_led_state", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_lr_balance(
    app: AppHandle,
    state: State<'_, StudioState>,
    balance_db: f32,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_lr_balance_async(balance_db).await;
    trace_snapshot_command(&state, "set_lr_balance", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_mono_downmix(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_mono_downmix_async(enabled).await;
    trace_snapshot_command(&state, "set_mono_downmix", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_bt_game_mode(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_bt_game_mode_async(enabled).await;
    trace_snapshot_command(&state, "set_bt_game_mode", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_prompt_tone_muted(
    app: AppHandle,
    state: State<'_, StudioState>,
    muted: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_prompt_tone_muted_async(muted).await;
    trace_snapshot_command(&state, "set_prompt_tone_muted", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_boot_default_input(
    app: AppHandle,
    state: State<'_, StudioState>,
    boot_default_source: Option<InputSource>,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .set_boot_default_input_async(boot_default_source)
        .await;
    trace_snapshot_command(&state, "set_boot_default_input", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_ldac_enabled(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_ldac_enabled_async(enabled).await;
    trace_snapshot_command(&state, "set_ldac_enabled", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_multipoint_enabled(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_multipoint_enabled_async(enabled).await;
    trace_snapshot_command(&state, "set_multipoint_enabled", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_minimize_to_tray(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<VisualPreferencesDto, CommandError> {
    let (snapshot, prefs) = state.set_minimize_to_tray(enabled)?;
    broadcast_snapshot(&app, &snapshot);
    broadcast_preferences(&app, &prefs);
    Ok(prefs)
}

#[tauri::command]
pub fn set_visual_preferences(
    app: AppHandle,
    state: State<'_, StudioState>,
    preferences: VisualPreferencesDto,
) -> Result<VisualPreferencesDto, CommandError> {
    #[cfg(target_os = "linux")]
    let prev_launch_at_login = state.launch_at_login();
    let (snapshot, prefs) = state.set_visual_preferences(preferences)?;
    #[cfg(desktop)]
    {
        crate::tray::sync_desktop_locale(&app, prefs.locale);
        crate::tray::sync_popover_window_prefs(&app, prefs.popover_pinned);
        if prefs.pure_monitor_mode {
            crate::mascot::destroy_mascot_window(&app);
        }
    }
    #[cfg(target_os = "linux")]
    if prefs.launch_at_login != prev_launch_at_login {
        crate::autostart::sync_linux_autostart(prefs.launch_at_login);
    }
    broadcast_snapshot(&app, &snapshot);
    broadcast_preferences(&app, &prefs);
    Ok(prefs)
}

#[tauri::command]
pub fn set_firmware_track_preview(
    app: AppHandle,
    state: State<'_, StudioState>,
    track: FirmwareTrack,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_firmware_track_preview(track);
    trace_snapshot_command(&state, "set_firmware_track_preview", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn open_main_window(app: AppHandle) -> Result<(), CommandError> {
    #[cfg(desktop)]
    {
        crate::tray::focus_main_window(&app)?;
        Ok(())
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Ok(())
    }
}

#[tauri::command]
pub fn focus_main_window_tab(app: AppHandle, tab: Option<String>) -> Result<(), CommandError> {
    #[cfg(desktop)]
    {
        crate::tray::focus_main_window_tab(&app, tab.as_deref())?;
        Ok(())
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, tab);
        Ok(())
    }
}

#[tauri::command]
pub fn get_linux_usb_permission_status() -> LinuxUsbPermissionStatusDto {
    inspect_linux_usb_permission()
}

#[tauri::command]
pub async fn install_linux_udev_rules(
    app: AppHandle,
    state: State<'_, StudioState>,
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
            broadcast_snapshot(&app, &updated);
        }
    }

    Ok(result)
}

#[tauri::command]
pub fn hide_tray_window(app: AppHandle) -> Result<(), CommandError> {
    #[cfg(desktop)]
    {
        crate::tray::hide_popover_window(&app)
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Ok(())
    }
}

// ============================================================================
// M2 新增 20 项冻结契约 Tauri Command
// ============================================================================

#[tauri::command]
pub fn solve_autoeq(
    state: State<'_, StudioState>,
    req: AutoEqSolveRequest,
) -> Result<AutoEqSolveResult, CommandError> {
    state.solve_autoeq(&req)
}

#[tauri::command]
pub fn import_apo_text(
    state: State<'_, StudioState>,
    text: String,
) -> Result<ApoImportResult, CommandError> {
    state.import_apo_text(&text)
}

#[tauri::command]
pub fn export_apo_text(
    state: State<'_, StudioState>,
    bands: Vec<PeqBand>,
    pre_gain_db: f32,
) -> Result<String, CommandError> {
    state.export_apo_text(&bands, pre_gain_db)
}

#[tauri::command]
pub async fn get_community_session(
    state: State<'_, StudioState>,
) -> Result<CommunitySessionDto, CommandError> {
    state.get_community_session().await
}

#[tauri::command]
pub async fn login_community(
    state: State<'_, StudioState>,
    req: CommunityLoginRequest,
) -> Result<CommunitySessionDto, CommandError> {
    let started = trace_clock();
    let region = req.region;
    let auth_mode = req.auth_mode;
    let res = state.login_community(req).await;
    // 严格脱敏：仅记录区域与认证模式，绝不记录账号明文、密码、验证码或 Token。
    trace_generic_command(
        &state,
        "login_community",
        started,
        &res,
        serde_json::json!({ "region": region, "authMode": auth_mode }),
    );
    res
}

#[tauri::command]
pub async fn community_send_email_code(
    state: State<'_, StudioState>,
    region: CommunityRegionDto,
    email: String,
) -> Result<(), CommandError> {
    let started = trace_clock();
    let res = state.community_send_email_code(region, &email).await;
    trace_generic_command(
        &state,
        "community_send_email_code",
        started,
        &res,
        serde_json::json!({ "region": region }),
    );
    res
}

#[tauri::command]
pub async fn community_register(
    state: State<'_, StudioState>,
    request: CommunityRegisterRequest,
) -> Result<CommunityRegisterResultDto, CommandError> {
    let started = trace_clock();
    let region = request.region;
    let res = state.community_register(request).await;
    trace_generic_command(
        &state,
        "community_register",
        started,
        &res,
        serde_json::json!({ "region": region }),
    );
    res
}

#[tauri::command]
pub fn open_community_web(region: CommunityRegionDto) -> Result<String, CommandError> {
    open_community_web_command(region)
}

#[tauri::command]
pub async fn logout_community(
    state: State<'_, StudioState>,
) -> Result<CommunitySessionDto, CommandError> {
    state.logout_community().await
}

#[tauri::command]
pub async fn list_community_presets(
    state: State<'_, StudioState>,
    query: Option<String>,
    tag_id: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
    state
        .list_community_presets(query, tag_id, page, page_size)
        .await
}

#[tauri::command]
pub async fn toggle_community_like(
    state: State<'_, StudioState>,
    preset_id: String,
) -> Result<CommunityLikeResultDto, CommandError> {
    state.toggle_community_like(&preset_id).await
}

#[tauri::command]
pub async fn toggle_community_favorite(
    state: State<'_, StudioState>,
    preset_id: String,
) -> Result<CommunityFavoriteResultDto, CommandError> {
    state.toggle_community_favorite(&preset_id).await
}

#[tauri::command]
pub async fn list_community_favorites(
    state: State<'_, StudioState>,
) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
    state.list_community_favorites().await
}

#[tauri::command]
pub async fn list_my_community_presets(
    state: State<'_, StudioState>,
) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
    state.list_my_community_presets().await
}

#[tauri::command]
pub async fn delete_community_preset(
    state: State<'_, StudioState>,
    preset_id: String,
) -> Result<(), CommandError> {
    state.delete_community_preset(&preset_id).await
}

#[tauri::command]
pub async fn list_community_tags(
    state: State<'_, StudioState>,
) -> Result<Vec<CommunityTagDto>, CommandError> {
    state.list_community_tags().await
}

#[tauri::command]
pub async fn fetch_community_avatar(
    state: State<'_, StudioState>,
    path_or_url: String,
) -> Result<String, CommandError> {
    state.fetch_community_avatar(&path_or_url).await
}

#[tauri::command]
pub async fn fetch_official_fr_catalog(
    state: State<'_, StudioState>,
) -> Result<OfficialFrCatalogDto, CommandError> {
    state.fetch_official_fr_catalog().await
}

#[tauri::command]
pub async fn fetch_reference_curve_points(
    state: State<'_, StudioState>,
    file_path: String,
) -> Result<Vec<FrPointDto>, CommandError> {
    state.fetch_reference_curve_points(&file_path).await
}

#[tauri::command]
pub async fn publish_community_preset(
    state: State<'_, StudioState>,
    req: PublishPresetRequest,
) -> Result<CommunityPresetRemoteDto, CommandError> {
    state.publish_community_preset(req).await
}

#[tauri::command]
pub fn build_offline_patch_fot(
    state: State<'_, StudioState>,
    req: BuildPatchFotRequest,
) -> Result<PatchFotInspectDto, CommandError> {
    state.build_offline_patch_fot(&req)
}

#[tauri::command]
pub async fn pick_fot_file(
    app: AppHandle,
    title: Option<String>,
) -> Result<Option<String>, CommandError> {
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt;

        let picked = tokio::task::spawn_blocking(move || {
            let mut dialog = app
                .dialog()
                .file()
                .add_filter("MOONDROP Firmware (.fot)", &["fot"]);
            if let Some(custom_title) = title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                dialog = dialog.set_title(custom_title);
            }
            dialog.blocking_pick_file()
        })
        .await
        .map_err(|err| CommandError::internal(format!("原生固件文件选择对话框任务异常：{err}")))?;

        match picked {
            None => Ok(None),
            Some(file_path) => {
                let path_buf = file_path.into_path().map_err(|err| {
                    CommandError::invalid_args(
                        format!("所选固件路径无法解析为本地文件系统路径：{err}"),
                        Some(serde_json::json!({ "reason": "fot_io_error" })),
                    )
                })?;
                Ok(Some(path_buf.to_string_lossy().into_owned()))
            }
        }
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, title);
        Err(CommandError::unsupported_platform_capability(
            "native_file_picker",
            "native_file_picker_unsupported",
            "当前运行平台不支持桌面原生 .fot 文件选择对话框",
        ))
    }
}

#[tauri::command]
pub fn inspect_fot_file(
    state: State<'_, StudioState>,
    path: String,
) -> Result<PatchFotInspectDto, CommandError> {
    state.inspect_fot_file(&path)
}

#[tauri::command]
pub async fn run_ota_preflight(
    state: State<'_, StudioState>,
    fot_path: String,
) -> Result<OtaPreflightDto, CommandError> {
    let started = trace_clock();
    let res = state.run_ota_preflight(&fot_path).await;
    trace_generic_command(
        &state,
        "run_ota_preflight",
        started,
        &res,
        serde_json::json!({
            "ready": res.as_ref().ok().map(|dto| dto.ready),
            "blockingReason": res.as_ref().ok().and_then(|dto| dto.blocking_reason.clone()),
        }),
    );
    res
}

#[tauri::command]
pub async fn start_ble_ff15_ota(
    app: AppHandle,
    state: State<'_, StudioState>,
    req: StartBleOtaRequest,
) -> Result<OtaStatusDto, CommandError> {
    let started = trace_clock();
    let target_profile = req.target_profile;
    let app_for_updates = app.clone();
    let notifier: SnapshotNotifier = Arc::new(move |snapshot| {
        broadcast_snapshot(&app_for_updates, snapshot);
    });
    let res = state
        .start_ble_ff15_ota_with_notifier(&req, Some(notifier))
        .await;
    trace_generic_command(
        &state,
        "start_ble_ff15_ota",
        started,
        &res,
        serde_json::json!({
            "targetProfile": target_profile,
            "phase": res.as_ref().ok().map(|(_, status)| status.phase.clone()),
        }),
    );
    let (updated_snapshot, status) = res?;
    if let Some(snapshot) = updated_snapshot {
        broadcast_snapshot(&app, &snapshot);
    }
    Ok(status)
}

#[tauri::command]
pub async fn bt_enter_pairing(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.bt_enter_pairing_async().await;
    trace_snapshot_command(&state, "bt_enter_pairing", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn bt_clear_pdl(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.bt_clear_pdl_async().await;
    trace_snapshot_command(&state, "bt_clear_pdl", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn clear_bt_pair_and_power_off(
    app: AppHandle,
    state: State<'_, StudioState>,
    confirmed: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.clear_bt_pair_and_power_off_async(confirmed).await;
    trace_snapshot_command(&state, "clear_bt_pair_and_power_off", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_multipoint_labs(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
    acknowledge_labs_risk: bool,
    disable_ldac_automatically: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .set_multipoint_labs_async(enabled, acknowledge_labs_risk, disable_ldac_automatically)
        .await;
    trace_snapshot_command(&state, "set_multipoint_labs", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn read_acm_i2c_register(
    state: State<'_, StudioState>,
    bus_address: String,
    page: u8,
    reg: u8,
) -> Result<I2cRegisterSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .read_acm_i2c_register_async(&bus_address, page, reg)
        .await;
    trace_generic_command(
        &state,
        "read_acm_i2c_register",
        started,
        &res,
        serde_json::json!({ "busAddress": bus_address, "page": page, "reg": reg }),
    );
    res
}

#[tauri::command]
pub async fn write_acm_i2c_register(
    state: State<'_, StudioState>,
    bus_address: String,
    page: u8,
    reg: u8,
    value: u8,
) -> Result<I2cRegisterSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .write_acm_i2c_register_async(&bus_address, page, reg, value)
        .await;
    trace_generic_command(
        &state,
        "write_acm_i2c_register",
        started,
        &res,
        serde_json::json!({ "busAddress": bus_address, "page": page, "reg": reg }),
    );
    res
}

#[tauri::command]
pub async fn read_debug_ram_snapshot(
    state: State<'_, StudioState>,
) -> Result<DebugRamSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.read_debug_ram_snapshot_async().await;
    trace_generic_command(
        &state,
        "read_debug_ram_snapshot",
        started,
        &res,
        serde_json::json!({}),
    );
    res
}

#[tauri::command]
pub fn get_liquid_glass_capabilities(
    app: AppHandle,
    glass_state: State<'_, LiquidGlassRuntimeState>,
) -> LiquidGlassCapabilitiesDto {
    liquid_glass::get_capabilities(&app, &glass_state)
}

#[tauri::command]
pub fn apply_window_liquid_glass(
    app: AppHandle,
    glass_state: State<'_, LiquidGlassRuntimeState>,
    req: LiquidGlassApplyRequest,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    liquid_glass::apply_window_glass(&app, &glass_state, &req)
}

// ============================================================================
// W4 收口新增 Tauri Command：相对音量步进、开关持久化策略、电源状态、自动化调度
// ============================================================================

#[tauri::command]
pub async fn step_master_volume(
    app: AppHandle,
    state: State<'_, StudioState>,
    delta: i8,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.step_master_volume_async(delta).await;
    trace_snapshot_command(&state, "step_master_volume", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn toggle_mute(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.toggle_mute_async().await;
    trace_snapshot_command(&state, "toggle_mute", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn get_switch_policy_table(
    state: State<'_, StudioState>,
    track: Option<FirmwareTrack>,
) -> Vec<SwitchPolicyEntry> {
    let resolved_track = track.unwrap_or_else(|| {
        state
            .snapshot()
            .map_or(FirmwareTrack::V2Full, |snap| snap.firmware_track)
    });
    switch_policy_table_for_track(resolved_track)
}

#[tauri::command]
pub async fn set_switch_with_persistence(
    app: AppHandle,
    state: State<'_, StudioState>,
    req: SwitchPersistenceRequest,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_switch_with_persistence_async(&req).await;
    trace_snapshot_command(&state, "set_switch_with_persistence", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn get_power_lifecycle_status(
    power: State<'_, Arc<PowerLifecycleCoordinator>>,
) -> PowerLifecycleStatusDto {
    power.status()
}

#[tauri::command]
pub fn get_automation_state(
    automation: State<'_, Arc<AutomationRuntime>>,
) -> Result<AutomationStateDto, CommandError> {
    automation.state()
}

#[tauri::command]
pub fn sync_automation_config(
    app: AppHandle,
    state: State<'_, StudioState>,
    automation: State<'_, Arc<AutomationRuntime>>,
    req: SyncAutomationConfigRequest,
) -> Result<AutomationStateDto, CommandError> {
    let started = trace_clock();
    let hotkey_count = req.hotkeys.len();
    let rule_count = req.scene_rules.len();
    let res = automation.sync_config(req.hotkeys, req.scene_rules);
    trace_generic_command(
        &state,
        "sync_automation_config",
        started,
        &res,
        serde_json::json!({ "hotkeyCount": hotkey_count, "ruleCount": rule_count }),
    );
    let next_state = res?;
    let _ = app.emit(AUTOMATION_EVENT, &next_state);
    Ok(next_state)
}

#[tauri::command]
pub async fn trigger_hotkey_action(
    app: AppHandle,
    state: State<'_, StudioState>,
    automation: State<'_, Arc<AutomationRuntime>>,
    action: HotkeyAction,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    if action == HotkeyAction::OpenTray {
        #[cfg(desktop)]
        crate::tray::show_popover_window(&app)?;
    }
    let res = automation.execute_hotkey_action(&state, action).await;
    trace_snapshot_command(&state, "trigger_hotkey_action", started, &res);
    let snapshot = res?;
    broadcast_snapshot(&app, &snapshot);
    if let Ok(auto_state) = automation.state() {
        let _ = app.emit(AUTOMATION_EVENT, &auto_state);
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn evaluate_foreground_app(
    app: AppHandle,
    state: State<'_, StudioState>,
    automation: State<'_, Arc<AutomationRuntime>>,
    req: EvaluateForegroundAppRequest,
) -> Result<AutomationStateDto, CommandError> {
    let started = trace_clock();
    let process_name = req.process_name.clone();
    let res = automation
        .evaluate_foreground_process(&state, &req.process_name, req.audio_output.as_deref(), None)
        .await;
    trace_generic_command(
        &state,
        "evaluate_foreground_app",
        started,
        &res,
        serde_json::json!({ "processName": process_name }),
    );
    let (next_state, maybe_snapshot) = res?;
    if let Some(snapshot) = maybe_snapshot {
        broadcast_snapshot(&app, &snapshot);
    }
    let _ = app.emit(AUTOMATION_EVENT, &next_state);
    Ok(next_state)
}

// ============================================================================
// 单通道原生系统通知命令（权限查询 / 权限申请 / 受控派发）
// ============================================================================

#[tauri::command]
pub fn get_notification_permission(app: AppHandle) -> NotificationPermissionDto {
    crate::notifications::permission_state(&app)
}

#[tauri::command]
pub fn request_notification_permission(
    app: AppHandle,
) -> Result<NotificationPermissionDto, CommandError> {
    crate::notifications::request_permission(&app)
}

#[tauri::command]
pub fn send_system_notification(
    app: AppHandle,
    state: State<'_, StudioState>,
    req: SendSystemNotificationRequest,
) -> Result<NotificationDispatchResultDto, CommandError> {
    let started = trace_clock();
    let category = req.category;
    let res = Ok(crate::notifications::dispatch(&app, &state, &req));
    trace_generic_command(
        &state,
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

// ============================================================================
// AI 基座配置与受控只读建议命令
// ============================================================================

#[tauri::command]
pub fn get_ai_status(ai: State<'_, Arc<AiRuntimeState>>) -> AiStatusDto {
    ai.status()
}

#[tauri::command]
pub fn save_ai_config(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: SaveAiConfigRequest,
) -> Result<AiStatusDto, CommandError> {
    let started = trace_clock();
    let provider_kind = req.provider_kind;
    let enabled = req.enabled;
    let clear_api_key = req.clear_api_key;
    let has_new_key = req
        .api_key
        .as_deref()
        .is_some_and(|raw| !raw.trim().is_empty());
    let res = ai.save_config(req);
    trace_generic_command(
        &state,
        "save_ai_config",
        started,
        &res,
        serde_json::json!({
            "enabled": enabled,
            "providerKind": provider_kind,
            "updatedApiKey": has_new_key,
            "clearedApiKey": clear_api_key,
        }),
    );
    res
}

#[tauri::command]
pub async fn test_ai_connection(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
) -> Result<AiConnectionTestResult, CommandError> {
    let started = trace_clock();
    let res = ai.test_connection().await;
    trace_generic_command(
        &state,
        "test_ai_connection",
        started,
        &res,
        serde_json::json!({ "ok": res.as_ref().is_ok_and(|r| r.ok) }),
    );
    res
}

#[tauri::command]
pub async fn ai_mascot_interact(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: AiMascotRequest,
) -> Result<AiMascotReply, CommandError> {
    let started = trace_clock();
    let interaction = req.interaction;
    let res = ai.mascot_interact(&req).await;
    trace_generic_command(
        &state,
        "ai_mascot_interact",
        started,
        &res,
        serde_json::json!({
            "interaction": interaction,
            "source": res.as_ref().ok().map(|r| r.source),
        }),
    );
    res
}

#[tauri::command]
pub async fn ai_suggest_peq(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: AiPeqRequest,
) -> Result<AiPeqSuggestion, CommandError> {
    let started = trace_clock();
    let res = ai.suggest_peq(&req).await;
    trace_generic_command(
        &state,
        "ai_suggest_peq",
        started,
        &res,
        serde_json::json!({
            "source": res.as_ref().ok().map(|r| r.source),
            "bandCount": res.as_ref().ok().map(|r| r.bands.len()),
        }),
    );
    res
}

#[tauri::command]
pub async fn ai_diagnose_issue(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: AiDiagnosticRequest,
) -> Result<AiDiagnosticAdvice, CommandError> {
    let started = trace_clock();
    let res = ai.diagnose_issue(&req).await;
    trace_generic_command(
        &state,
        "ai_diagnose_issue",
        started,
        &res,
        serde_json::json!({
            "source": res.as_ref().ok().map(|r| r.source),
            "stepCount": res.as_ref().ok().map(|r| r.steps.len()),
        }),
    );
    res
}

// ============================================================================
// 桌面端独立透明桌宠窗口（mascot）控制与悬浮窗停靠联动
// ============================================================================

#[tauri::command]
pub fn summon_desktop_mascot(
    app: AppHandle,
    anchor: Option<crate::mascot::MascotSpawnAnchorDto>,
) -> Result<crate::mascot::MascotDesktopStateDto, CommandError> {
    #[cfg(desktop)]
    {
        crate::mascot::summon_desktop_mascot(&app, anchor)
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, anchor);
        Ok(crate::mascot::MascotDesktopStateDto {
            supported: false,
            ..crate::mascot::MascotDesktopStateDto::default()
        })
    }
}

#[tauri::command]
pub fn recall_desktop_mascot(app: AppHandle) -> crate::mascot::MascotDesktopStateDto {
    #[cfg(desktop)]
    {
        crate::mascot::recall_desktop_mascot(&app)
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        crate::mascot::MascotDesktopStateDto {
            supported: false,
            ..crate::mascot::MascotDesktopStateDto::default()
        }
    }
}

#[tauri::command]
pub fn get_desktop_mascot_state(app: AppHandle) -> crate::mascot::MascotDesktopStateDto {
    #[cfg(desktop)]
    {
        crate::mascot::get_desktop_mascot_state(&app)
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        crate::mascot::MascotDesktopStateDto {
            supported: false,
            ..crate::mascot::MascotDesktopStateDto::default()
        }
    }
}

#[tauri::command]
pub fn set_mascot_hit_regions(
    app: AppHandle,
    regions: Vec<crate::mascot::MascotHitRectDto>,
) -> Result<(), CommandError> {
    #[cfg(desktop)]
    {
        crate::mascot::set_mascot_hit_regions(&app, regions)
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, regions);
        Ok(())
    }
}

#[tauri::command]
pub fn set_mascot_drag_state(
    app: AppHandle,
    dragging: bool,
    drop_logical_x: Option<f64>,
    drop_logical_y: Option<f64>,
) -> crate::mascot::MascotDesktopStateDto {
    #[cfg(desktop)]
    {
        crate::mascot::set_mascot_drag_state(&app, dragging, drop_logical_x, drop_logical_y)
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, dragging, drop_logical_x, drop_logical_y);
        crate::mascot::MascotDesktopStateDto {
            supported: false,
            ..crate::mascot::MascotDesktopStateDto::default()
        }
    }
}

#[tauri::command]
pub fn move_desktop_mascot(
    app: AppHandle,
    logical_x: f64,
    logical_y: f64,
) -> Result<(), CommandError> {
    #[cfg(desktop)]
    {
        crate::mascot::move_desktop_mascot(&app, logical_x, logical_y)
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, logical_x, logical_y);
        Ok(())
    }
}

#[tauri::command]
pub fn set_mascot_dock_preference(
    app: AppHandle,
    dock_popover: bool,
) -> crate::mascot::MascotDesktopStateDto {
    #[cfg(desktop)]
    {
        crate::mascot::set_mascot_dock_preference(&app, dock_popover)
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, dock_popover);
        crate::mascot::MascotDesktopStateDto {
            supported: false,
            ..crate::mascot::MascotDesktopStateDto::default()
        }
    }
}

#[tauri::command]
pub fn notify_mascot_ready(app: AppHandle) -> crate::mascot::MascotDesktopStateDto {
    #[cfg(desktop)]
    {
        crate::mascot::notify_mascot_ready(&app)
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        crate::mascot::MascotDesktopStateDto {
            supported: false,
            ..crate::mascot::MascotDesktopStateDto::default()
        }
    }
}

#[tauri::command]
pub fn toggle_tray_popover_window(app: AppHandle) -> Result<bool, CommandError> {
    #[cfg(desktop)]
    {
        crate::tray::toggle_popover_window(&app)
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Ok(false)
    }
}
