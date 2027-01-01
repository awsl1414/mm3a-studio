//! Tauri 2 IPC 薄适配门面：声明全部 `#[tauri::command]` 契约并委托至 `commands/{device,eq_autoeq,community,ota_firmware,preferences_ui,ai_hub,storage}.rs`。
//!
//! - 所有涉及 SQLite、磁盘 `sync_all()`、OS Keyring、`.fot` 校验/构建、AutoEQ、`/sys` 或子进程的命令均为 `pub async fn` + `spawn_blocking`；
//! - 仅纯内存读取（`< 0.1 ms`）与 macOS `AppKit` 主线程窗口/托盘/桌宠命令保持同步。

// Tauri 2 的 #[tauri::command] 要求 AppHandle 与 State<'_, T> 按值传入以实现 CommandArg。
#![allow(clippy::needless_pass_by_value)]

mod ai_hub;
mod community;
mod device;
mod eq_autoeq;
mod ota_firmware;
mod preferences_ui;
mod storage;

use std::sync::Arc;
#[cfg(feature = "dev-debug")]
use std::time::Instant;

use mm3a_ai::{
    AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiMascotReply,
    AiMascotRequest, AiPeqRequest, AiPeqSuggestion,
};
use mm3a_core::AppUpdatePreferences;
use mm3a_protocol::{EqPreset, FirmwareTrack, InputSource, LedConfig, PeqBand, SleepConfig};
use mm3a_storage::{
    AiConversation, AiMessage, AiScene, AssetBlobMeta, BlobPurpose, CachedCommunityRegion,
    CommunityFavoriteCacheEntry, CustomTargetCurve, ImportMode, ImportReport, KvEntry, KvNamespace,
    PeqProfile, PeqProfileKind, RoomMeasurement, StorageEngine,
};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::ai::AiRuntimeState;
#[cfg(desktop)]
use crate::automation_runtime::{AutomationRuntime, AutomationStateDto, HotkeyAction};
use crate::dto::{
    AiImportProfilesResultDto, AiModelDiscoveryResultDto, AiStatusDto, ApoImportResult,
    AutoEqSolveRequest, AutoEqSolveResult, CommunityCommentDto, CommunityFavoriteResultDto,
    CommunityLikeResultDto, CommunityLoginRequest, CommunityPresetPageDto,
    CommunityPresetRemoteDto, CommunityRegionDto, CommunityRegisterRequest,
    CommunityRegisterResultDto, CommunitySessionDto, CommunityTagDto, FetchAiModelsRequestDto,
    FrPointDto, MaintenanceReportDto, NotificationDispatchResultDto, NotificationPermissionDto,
    OfficialFrCatalogDto, OtaPreflightDto, PatchFotInspectDto, PublishPresetRequest,
    SaveAiConfigRequest, SendSystemNotificationRequest, StartBleOtaRequest, StorageChangedEventDto,
    SwitchPersistenceRequest, TestAiConnectionRequestDto, UpsertAiProfileRequestDto,
};
#[cfg(desktop)]
use crate::dto::{
    BuildPatchFotRequest, DebugRamSnapshotDto, EvaluateForegroundAppRequest,
    I2cRegisterSnapshotDto, SyncAutomationConfigRequest,
};
use crate::error::CommandError;
#[cfg(desktop)]
use crate::linux_udev::{LinuxUsbAuthResultDto, LinuxUsbPermissionStatusDto};
use crate::liquid_glass::{
    LiquidGlassApplyRequest, LiquidGlassCapabilitiesDto, LiquidGlassRuntimeState,
};
use crate::power_events::{PowerLifecycleCoordinator, PowerLifecycleStatusDto};
use crate::state::{
    OtaStatusDto, StorageMaintenanceState, StudioSnapshotDto, StudioState, VisualPreferencesDto,
};
use crate::switch_policy::SwitchPolicyEntry;
use crate::updater::{AppUpdateCheckResult, AppUpdateInstallResult, AppUpdaterRuntimeState};

#[cfg(test)]
pub(crate) use storage::decode_asset_data_url_bytes;

pub const SNAPSHOT_EVENT: &str = "studio://snapshot-updated";
pub const VU_TELEMETRY_EVENT: &str = "studio://vu-telemetry";
pub const PREFERENCES_EVENT: &str = "studio://preferences-updated";
pub const AI_STATUS_EVENT: &str = "studio://ai-status-changed";
pub const STORAGE_CHANGED_EVENT: &str = "studio://storage-changed";

#[cfg(feature = "dev-debug")]
fn error_code_label(err: &CommandError) -> String {
    serde_json::to_value(err.code)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{:?}", err.code))
}

#[cfg(feature = "dev-debug")]
pub(crate) fn trace_snapshot_command(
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
pub(crate) struct TraceClock;

#[cfg(not(feature = "dev-debug"))]
pub(crate) fn trace_snapshot_command(
    _state: &StudioState,
    _name: &'static str,
    _started: TraceClock,
    _result: &Result<StudioSnapshotDto, CommandError>,
) {
}

#[cfg(feature = "dev-debug")]
pub(crate) fn trace_generic_command<T>(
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
pub(crate) fn trace_generic_command<T>(
    _state: &StudioState,
    _name: &'static str,
    _started: TraceClock,
    _result: &Result<T, CommandError>,
    _detail: serde_json::Value,
) {
}

#[cfg(feature = "dev-debug")]
pub(crate) type TraceClock = Instant;

#[cfg(feature = "dev-debug")]
pub(crate) fn trace_clock() -> TraceClock {
    Instant::now()
}

#[cfg(not(feature = "dev-debug"))]
pub(crate) const fn trace_clock() -> TraceClock {
    TraceClock
}

/// 真实硬件断连后触发一次有界防抖后台自动重连（先等待短稳定窗口，避免在设备重广播前抢跑）。
const AUTO_RECONNECT_SETTLE_DELAY_MS: u64 = 500;

struct AutoReconnectGuard<'a>(&'a StudioState);

impl Drop for AutoReconnectGuard<'_> {
    fn drop(&mut self) {
        self.0.release_auto_reconnect();
    }
}

pub(crate) fn schedule_fast_background_reconnect(app: &AppHandle, state: &StudioState) {
    if !state.native_discovery_enabled()
        || state.is_ota_active()
        || state.is_preview_active()
        || !state.try_acquire_auto_reconnect()
    {
        return;
    }
    let app_for_reconnect = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = app_for_reconnect.state::<StudioState>();
        let _guard = AutoReconnectGuard(&st);
        tokio::time::sleep(std::time::Duration::from_millis(
            AUTO_RECONNECT_SETTLE_DELAY_MS,
        ))
        .await;
        if st.is_ota_active() || st.is_preview_active() {
            return;
        }
        let app_emit = app_for_reconnect.clone();
        let notifier: crate::state::SnapshotNotifier = Arc::new(move |updated| {
            broadcast_snapshot(&app_emit, updated);
        });
        let _ = st
            .refresh_snapshot_with_notifier_and_ble(Some(&notifier), true)
            .await;
    });
}

/// 统一完成实时硬件控制命令的追踪、快照广播与断连收敛：
/// - 成功：广播最新快照；
/// - 失败：先执行 `reconcile_after_control_error`，若设备收敛为离线态则立刻广播新快照并触发后台快速自动重连，
///   彻底消除顶栏绿灯与按钮假可点的僵尸态。
pub(crate) async fn finish_snapshot_command(
    app: &AppHandle,
    state: &StudioState,
    name: &'static str,
    started: TraceClock,
    prev_revision: u64,
    res: Result<StudioSnapshotDto, CommandError>,
) -> Result<StudioSnapshotDto, CommandError> {
    trace_snapshot_command(state, name, started, &res);
    match res {
        Ok(snapshot) => {
            state.reset_consecutive_ble_timeouts();
            if snapshot.revision != prev_revision {
                broadcast_snapshot(app, &snapshot);
            }
            Ok(snapshot)
        }
        Err(err) => {
            let _ = state.reconcile_after_control_error(&err).await;
            if let Ok(current) = state.snapshot()
                && current.revision != prev_revision
            {
                broadcast_snapshot(app, &current);
                if !current.connected {
                    schedule_fast_background_reconnect(app, state);
                }
            }
            Err(err)
        }
    }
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

pub fn broadcast_vu_telemetry(app: &AppHandle, vu: Option<mm3a_protocol::StereoVuTelemetry>) {
    let _ = app.emit(VU_TELEMETRY_EVENT, vu);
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
                "ambientEffect": prefs.ambient_effect,
                "ambientEffectIntensity": prefs.ambient_effect_intensity,
                "festiveEasterEggsEnabled": prefs.festive_easter_eggs_enabled,
            }),
        );
    }
    let _ = app.emit(PREFERENCES_EVENT, prefs);
}

pub(crate) fn broadcast_storage_changed(app: &AppHandle, event: &StorageChangedEventDto) {
    #[cfg(feature = "dev-debug")]
    if let Some(st) = app.try_state::<StudioState>() {
        st.record_dev_trace(
            "event",
            STORAGE_CHANGED_EVENT,
            true,
            None,
            None,
            None,
            serde_json::json!({
                "domain": event.domain,
                "namespace": event.namespace,
                "purpose": event.purpose,
                "key": event.key,
            }),
        );
    }
    let _ = app.emit(STORAGE_CHANGED_EVENT, event);
}

// ============================================================================
// 硬件控制与快照
// ============================================================================

#[tauri::command]
pub async fn get_studio_snapshot(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    device::get_studio_snapshot(app, &state).await
}

#[tauri::command]
pub async fn set_input_source(
    app: AppHandle,
    state: State<'_, StudioState>,
    input_source: InputSource,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_input_source(&app, &state, input_source).await
}

#[tauri::command]
pub async fn set_master_volume(
    app: AppHandle,
    state: State<'_, StudioState>,
    volume: u8,
    persist: Option<bool>,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_master_volume(&app, &state, volume, persist).await
}

#[tauri::command]
pub async fn step_master_volume(
    app: AppHandle,
    state: State<'_, StudioState>,
    delta: i8,
    unmute_on_up: Option<bool>,
) -> Result<StudioSnapshotDto, CommandError> {
    device::step_master_volume(&app, &state, delta, unmute_on_up).await
}

#[tauri::command]
pub async fn set_mute(
    app: AppHandle,
    state: State<'_, StudioState>,
    muted: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_mute(&app, &state, muted).await
}

#[tauri::command]
pub async fn toggle_mute(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    device::toggle_mute(&app, &state).await
}

#[tauri::command]
pub async fn set_lr_reverse(
    app: AppHandle,
    state: State<'_, StudioState>,
    reversed: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_lr_reverse(&app, &state, reversed).await
}

#[tauri::command]
pub async fn set_auto_sleep(
    app: AppHandle,
    state: State<'_, StudioState>,
    sleep: SleepConfig,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_auto_sleep(&app, &state, sleep).await
}

#[tauri::command]
pub async fn set_eq_preset(
    app: AppHandle,
    state: State<'_, StudioState>,
    preset: EqPreset,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_eq_preset(&app, &state, preset).await
}

#[tauri::command]
pub async fn set_led_state(
    app: AppHandle,
    state: State<'_, StudioState>,
    led: LedConfig,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_led_state(&app, &state, led).await
}

#[tauri::command]
pub async fn set_lr_balance(
    app: AppHandle,
    state: State<'_, StudioState>,
    balance_db: f32,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_lr_balance(&app, &state, balance_db).await
}

#[tauri::command]
pub async fn set_mono_downmix(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_mono_downmix(&app, &state, enabled).await
}

#[tauri::command]
pub async fn set_bt_game_mode(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_bt_game_mode(&app, &state, enabled).await
}

#[tauri::command]
pub async fn set_prompt_tone_muted(
    app: AppHandle,
    state: State<'_, StudioState>,
    muted: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_prompt_tone_muted(&app, &state, muted).await
}

#[tauri::command]
pub async fn set_boot_default_input(
    app: AppHandle,
    state: State<'_, StudioState>,
    boot_default_source: Option<InputSource>,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_boot_default_input(&app, &state, boot_default_source).await
}

#[tauri::command]
pub async fn set_usb_keepalive(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
    persist: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_usb_keepalive(&app, &state, enabled, persist).await
}

#[tauri::command]
pub async fn set_ldac_enabled(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_ldac_enabled(&app, &state, enabled).await
}

#[tauri::command]
pub fn get_switch_policy_table(
    state: State<'_, StudioState>,
    track: Option<FirmwareTrack>,
) -> Vec<SwitchPolicyEntry> {
    device::get_switch_policy_table(&state, track)
}

#[tauri::command]
pub async fn set_switch_with_persistence(
    app: AppHandle,
    state: State<'_, StudioState>,
    req: SwitchPersistenceRequest,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_switch_with_persistence(&app, &state, req).await
}

#[tauri::command]
pub fn set_firmware_track_preview(
    app: AppHandle,
    state: State<'_, StudioState>,
    track: FirmwareTrack,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_firmware_track_preview(&app, &state, track)
}

#[tauri::command]
pub async fn bt_enter_pairing(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    device::bt_enter_pairing(&app, &state).await
}

#[tauri::command]
pub async fn bt_clear_pdl(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    device::bt_clear_pdl(&app, &state).await
}

#[tauri::command]
pub async fn clear_bt_pair_and_power_off(
    app: AppHandle,
    state: State<'_, StudioState>,
    confirmed: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    device::clear_bt_pair_and_power_off(&app, &state, confirmed).await
}

#[tauri::command]
pub async fn set_multipoint_labs(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
    acknowledge_labs_risk: bool,
    disable_ldac_automatically: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    device::set_multipoint_labs(
        &app,
        &state,
        enabled,
        acknowledge_labs_risk,
        disable_ldac_automatically,
    )
    .await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn read_acm_i2c_register(
    state: State<'_, StudioState>,
    bus_address: String,
    page: u8,
    reg: u8,
) -> Result<I2cRegisterSnapshotDto, CommandError> {
    device::read_acm_i2c_register(&state, bus_address, page, reg).await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn write_acm_i2c_register(
    state: State<'_, StudioState>,
    bus_address: String,
    page: u8,
    reg: u8,
    value: u8,
) -> Result<I2cRegisterSnapshotDto, CommandError> {
    device::write_acm_i2c_register(&state, bus_address, page, reg, value).await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn read_debug_ram_snapshot(
    state: State<'_, StudioState>,
) -> Result<DebugRamSnapshotDto, CommandError> {
    device::read_debug_ram_snapshot(&state).await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn get_debug_agent_armed(state: State<'_, StudioState>) -> Result<bool, CommandError> {
    device::get_debug_agent_armed(&state).await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn set_debug_agent_armed(
    state: State<'_, StudioState>,
    armed: bool,
) -> Result<bool, CommandError> {
    device::set_debug_agent_armed(&state, armed).await
}

// ============================================================================
// PEQ / AutoEQ / APO
// ============================================================================

#[tauri::command]
pub async fn set_peq_band(
    app: AppHandle,
    state: State<'_, StudioState>,
    band: PeqBand,
) -> Result<StudioSnapshotDto, CommandError> {
    eq_autoeq::set_peq_band(&app, &state, band).await
}

#[tauri::command]
pub async fn apply_peq_bands(
    app: AppHandle,
    state: State<'_, StudioState>,
    bands: Vec<PeqBand>,
    pre_gain_db: f32,
    persist: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    eq_autoeq::apply_peq_bands(&app, &state, bands, pre_gain_db, persist).await
}

#[tauri::command]
pub async fn set_pre_gain_db(
    app: AppHandle,
    state: State<'_, StudioState>,
    pre_gain_db: f32,
) -> Result<StudioSnapshotDto, CommandError> {
    eq_autoeq::set_pre_gain_db(&app, &state, pre_gain_db).await
}

#[tauri::command]
pub async fn solve_autoeq(
    state: State<'_, StudioState>,
    req: AutoEqSolveRequest,
) -> Result<AutoEqSolveResult, CommandError> {
    eq_autoeq::solve_autoeq(&state, req).await
}

#[tauri::command]
pub async fn import_apo_text(
    state: State<'_, StudioState>,
    text: String,
    max_bands: Option<usize>,
) -> Result<ApoImportResult, CommandError> {
    eq_autoeq::import_apo_text(&state, text, max_bands).await
}

#[tauri::command]
pub async fn export_apo_text(
    state: State<'_, StudioState>,
    bands: Vec<PeqBand>,
    pre_gain_db: f32,
) -> Result<String, CommandError> {
    eq_autoeq::export_apo_text(&state, bands, pre_gain_db).await
}

// ============================================================================
// 水月雨官方社区
// ============================================================================

#[tauri::command]
pub async fn get_community_session(
    state: State<'_, StudioState>,
) -> Result<CommunitySessionDto, CommandError> {
    community::get_community_session(&state).await
}

#[tauri::command]
pub async fn login_community(
    state: State<'_, StudioState>,
    req: CommunityLoginRequest,
) -> Result<CommunitySessionDto, CommandError> {
    community::login_community(&state, req).await
}

#[tauri::command]
pub async fn community_send_email_code(
    state: State<'_, StudioState>,
    region: CommunityRegionDto,
    email: String,
) -> Result<(), CommandError> {
    community::community_send_email_code(&state, region, email).await
}

#[tauri::command]
pub async fn community_register(
    state: State<'_, StudioState>,
    request: CommunityRegisterRequest,
) -> Result<CommunityRegisterResultDto, CommandError> {
    community::community_register(&state, request).await
}

#[tauri::command]
pub async fn open_community_web(region: CommunityRegionDto) -> Result<String, CommandError> {
    community::open_community_web(region).await
}

#[tauri::command]
pub async fn logout_community(
    state: State<'_, StudioState>,
) -> Result<CommunitySessionDto, CommandError> {
    community::logout_community(&state).await
}

#[tauri::command]
pub async fn list_community_presets(
    state: State<'_, StudioState>,
    query: Option<String>,
    tag_id: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
    sort: Option<String>,
    featured_only: Option<bool>,
) -> Result<CommunityPresetPageDto, CommandError> {
    community::list_community_presets(&state, query, tag_id, page, page_size, sort, featured_only)
        .await
}

#[tauri::command]
pub async fn record_community_download(
    state: State<'_, StudioState>,
    preset_id: String,
) -> Result<(), CommandError> {
    community::record_community_download(&state, preset_id).await
}

#[tauri::command]
pub async fn toggle_community_like(
    state: State<'_, StudioState>,
    preset_id: String,
) -> Result<CommunityLikeResultDto, CommandError> {
    community::toggle_community_like(&state, preset_id).await
}

#[tauri::command]
pub async fn toggle_community_favorite(
    state: State<'_, StudioState>,
    preset_id: String,
) -> Result<CommunityFavoriteResultDto, CommandError> {
    community::toggle_community_favorite(&state, preset_id).await
}

#[tauri::command]
pub async fn list_community_favorites(
    state: State<'_, StudioState>,
) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
    community::list_community_favorites(&state).await
}

#[tauri::command]
pub async fn list_my_community_presets(
    state: State<'_, StudioState>,
) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
    community::list_my_community_presets(&state).await
}

#[tauri::command]
pub async fn delete_community_preset(
    state: State<'_, StudioState>,
    preset_id: String,
) -> Result<(), CommandError> {
    community::delete_community_preset(&state, preset_id).await
}

#[tauri::command]
pub async fn list_community_tags(
    state: State<'_, StudioState>,
) -> Result<Vec<CommunityTagDto>, CommandError> {
    community::list_community_tags(&state).await
}

#[tauri::command]
pub async fn list_community_comments(
    state: State<'_, StudioState>,
    preset_id: String,
) -> Result<Vec<CommunityCommentDto>, CommandError> {
    community::list_community_comments(&state, preset_id).await
}

#[tauri::command]
pub async fn post_community_comment(
    state: State<'_, StudioState>,
    preset_id: String,
    content: String,
) -> Result<CommunityCommentDto, CommandError> {
    community::post_community_comment(&state, preset_id, content).await
}

#[tauri::command]
pub async fn fetch_community_avatar(
    state: State<'_, StudioState>,
    path_or_url: String,
) -> Result<String, CommandError> {
    community::fetch_community_avatar(&state, path_or_url).await
}

#[tauri::command]
pub async fn fetch_official_fr_catalog(
    state: State<'_, StudioState>,
) -> Result<OfficialFrCatalogDto, CommandError> {
    community::fetch_official_fr_catalog(&state).await
}

#[tauri::command]
pub async fn fetch_reference_curve_points(
    state: State<'_, StudioState>,
    file_path: String,
) -> Result<Vec<FrPointDto>, CommandError> {
    community::fetch_reference_curve_points(&state, file_path).await
}

#[tauri::command]
pub async fn publish_community_preset(
    state: State<'_, StudioState>,
    req: PublishPresetRequest,
) -> Result<CommunityPresetRemoteDto, CommandError> {
    community::publish_community_preset(&state, req).await
}

// ============================================================================
// 离线 .fot 构建、校验与 BLE FF15 安全 OTA
// ============================================================================

#[cfg(desktop)]
#[tauri::command]
pub async fn build_offline_patch_fot(
    state: State<'_, StudioState>,
    req: BuildPatchFotRequest,
) -> Result<PatchFotInspectDto, CommandError> {
    ota_firmware::build_offline_patch_fot(&state, req).await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn pick_fot_file(
    app: AppHandle,
    title: Option<String>,
) -> Result<Option<String>, CommandError> {
    ota_firmware::pick_fot_file(app, title).await
}

#[tauri::command]
pub async fn inspect_fot_file(
    state: State<'_, StudioState>,
    path: String,
) -> Result<PatchFotInspectDto, CommandError> {
    ota_firmware::inspect_fot_file(&state, path).await
}

#[tauri::command]
pub async fn run_ota_preflight(
    state: State<'_, StudioState>,
    fot_path: String,
) -> Result<OtaPreflightDto, CommandError> {
    ota_firmware::run_ota_preflight(&state, fot_path).await
}

#[tauri::command]
pub async fn start_ble_ff15_ota(
    app: AppHandle,
    state: State<'_, StudioState>,
    req: StartBleOtaRequest,
) -> Result<OtaStatusDto, CommandError> {
    ota_firmware::start_ble_ff15_ota(&app, &state, req).await
}

// ============================================================================
// 偏好、原生玻璃、托盘窗口、桌宠、自动化、电源与通知
// ============================================================================

#[tauri::command]
pub async fn set_minimize_to_tray(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<VisualPreferencesDto, CommandError> {
    preferences_ui::set_minimize_to_tray(&app, &state, enabled).await
}

#[tauri::command]
pub async fn set_visual_preferences(
    app: AppHandle,
    state: State<'_, StudioState>,
    preferences: VisualPreferencesDto,
) -> Result<VisualPreferencesDto, CommandError> {
    preferences_ui::set_visual_preferences(&app, &state, preferences).await
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    state: State<'_, StudioState>,
    updater_state: State<'_, AppUpdaterRuntimeState>,
    include_prereleases: Option<bool>,
) -> Result<AppUpdateCheckResult, CommandError> {
    preferences_ui::check_app_update(&app, &state, &updater_state, include_prereleases).await
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, StudioState>,
    updater_state: State<'_, AppUpdaterRuntimeState>,
    auto_restart: Option<bool>,
) -> Result<AppUpdateInstallResult, CommandError> {
    preferences_ui::install_app_update(&app, &state, &updater_state, auto_restart).await
}

#[tauri::command]
pub async fn restart_to_apply_update(
    app: AppHandle,
    state: State<'_, StudioState>,
    updater_state: State<'_, AppUpdaterRuntimeState>,
) -> Result<(), CommandError> {
    preferences_ui::restart_to_apply_update(&app, &state, &updater_state).await
}

#[tauri::command]
pub fn get_app_update_preferences(state: State<'_, StudioState>) -> AppUpdatePreferences {
    preferences_ui::get_app_update_preferences(&state)
}

#[tauri::command]
pub async fn set_app_update_preferences(
    app: AppHandle,
    state: State<'_, StudioState>,
    preferences: AppUpdatePreferences,
) -> Result<AppUpdatePreferences, CommandError> {
    preferences_ui::set_app_update_preferences(&app, &state, preferences).await
}

#[tauri::command]
pub async fn open_app_update_url(url: String) -> Result<String, CommandError> {
    preferences_ui::open_app_update_url(url).await
}

#[cfg(desktop)]
#[tauri::command]
pub fn open_main_window(app: AppHandle) -> Result<(), CommandError> {
    crate::tray::focus_main_window(&app)?;
    Ok(())
}

#[cfg(desktop)]
#[tauri::command]
pub fn notify_main_window_ready(app: AppHandle) -> bool {
    crate::tray::notify_main_window_ready(&app)
}

#[cfg(desktop)]
#[tauri::command]
pub fn focus_main_window_tab(app: AppHandle, tab: Option<String>) -> Result<(), CommandError> {
    crate::tray::focus_main_window_tab(&app, tab.as_deref())?;
    Ok(())
}

#[cfg(desktop)]
#[tauri::command]
pub fn hide_tray_window(app: AppHandle) -> Result<(), CommandError> {
    crate::tray::hide_popover_window(&app)
}

#[cfg(desktop)]
#[tauri::command]
pub async fn get_linux_usb_permission_status() -> LinuxUsbPermissionStatusDto {
    preferences_ui::get_linux_usb_permission_status().await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn install_linux_udev_rules(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<LinuxUsbAuthResultDto, CommandError> {
    preferences_ui::install_linux_udev_rules(&app, &state).await
}

#[tauri::command]
pub fn get_liquid_glass_capabilities(
    app: AppHandle,
    glass_state: State<'_, LiquidGlassRuntimeState>,
) -> LiquidGlassCapabilitiesDto {
    preferences_ui::get_liquid_glass_capabilities(&app, &glass_state)
}

#[tauri::command]
pub fn apply_window_liquid_glass(
    app: AppHandle,
    glass_state: State<'_, LiquidGlassRuntimeState>,
    req: LiquidGlassApplyRequest,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    preferences_ui::apply_window_liquid_glass(&app, &glass_state, &req)
}

#[tauri::command]
pub fn get_system_color_scheme(app: AppHandle) -> String {
    preferences_ui::get_system_color_scheme(&app)
}

#[tauri::command]
pub fn get_power_lifecycle_status(
    power: State<'_, Arc<PowerLifecycleCoordinator>>,
) -> PowerLifecycleStatusDto {
    preferences_ui::get_power_lifecycle_status(&power)
}

#[cfg(desktop)]
#[tauri::command]
pub fn get_automation_state(
    automation: State<'_, Arc<AutomationRuntime>>,
) -> Result<AutomationStateDto, CommandError> {
    preferences_ui::get_automation_state(&automation)
}

#[cfg(desktop)]
#[tauri::command]
pub async fn sync_automation_config(
    app: AppHandle,
    state: State<'_, StudioState>,
    automation: State<'_, Arc<AutomationRuntime>>,
    req: SyncAutomationConfigRequest,
) -> Result<AutomationStateDto, CommandError> {
    preferences_ui::sync_automation_config(&app, &state, &automation, req).await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn trigger_hotkey_action(
    app: AppHandle,
    state: State<'_, StudioState>,
    automation: State<'_, Arc<AutomationRuntime>>,
    action: HotkeyAction,
) -> Result<StudioSnapshotDto, CommandError> {
    preferences_ui::trigger_hotkey_action(&app, &state, &automation, action).await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn evaluate_foreground_app(
    app: AppHandle,
    state: State<'_, StudioState>,
    automation: State<'_, Arc<AutomationRuntime>>,
    req: EvaluateForegroundAppRequest,
) -> Result<AutomationStateDto, CommandError> {
    preferences_ui::evaluate_foreground_app(&app, &state, &automation, req).await
}

#[tauri::command]
pub async fn get_notification_permission(app: AppHandle) -> NotificationPermissionDto {
    preferences_ui::get_notification_permission(app).await
}

#[tauri::command]
pub async fn request_notification_permission(
    app: AppHandle,
) -> Result<NotificationPermissionDto, CommandError> {
    preferences_ui::request_notification_permission(app).await
}

#[tauri::command]
pub async fn send_system_notification(
    app: AppHandle,
    state: State<'_, StudioState>,
    req: SendSystemNotificationRequest,
) -> Result<NotificationDispatchResultDto, CommandError> {
    preferences_ui::send_system_notification(&app, &state, req).await
}

#[cfg(desktop)]
#[tauri::command]
pub fn summon_desktop_mascot(
    app: AppHandle,
    anchor: Option<crate::mascot::MascotSpawnAnchorDto>,
) -> Result<crate::mascot::MascotDesktopStateDto, CommandError> {
    crate::mascot::summon_desktop_mascot(&app, anchor)
}

#[cfg(desktop)]
#[tauri::command]
pub fn recall_desktop_mascot(app: AppHandle) -> crate::mascot::MascotDesktopStateDto {
    crate::mascot::recall_desktop_mascot(&app)
}

#[cfg(desktop)]
#[tauri::command]
pub fn get_desktop_mascot_state(app: AppHandle) -> crate::mascot::MascotDesktopStateDto {
    crate::mascot::get_desktop_mascot_state(&app)
}

#[cfg(desktop)]
#[tauri::command]
pub fn set_mascot_hit_regions(
    app: AppHandle,
    regions: Vec<crate::mascot::MascotHitRectDto>,
) -> Result<(), CommandError> {
    crate::mascot::set_mascot_hit_regions(&app, regions)
}

#[cfg(desktop)]
#[tauri::command]
pub fn set_mascot_drag_state(
    app: AppHandle,
    dragging: bool,
    drop_logical_x: Option<f64>,
    drop_logical_y: Option<f64>,
) -> crate::mascot::MascotDesktopStateDto {
    crate::mascot::set_mascot_drag_state(&app, dragging, drop_logical_x, drop_logical_y)
}

#[cfg(desktop)]
#[tauri::command]
pub fn move_desktop_mascot(
    app: AppHandle,
    logical_x: f64,
    logical_y: f64,
) -> Result<(), CommandError> {
    crate::mascot::move_desktop_mascot(&app, logical_x, logical_y)
}

#[cfg(desktop)]
#[tauri::command]
pub fn set_mascot_dock_preference(
    app: AppHandle,
    dock_popover: bool,
) -> crate::mascot::MascotDesktopStateDto {
    crate::mascot::set_mascot_dock_preference(&app, dock_popover)
}

#[cfg(desktop)]
#[tauri::command]
pub fn notify_mascot_ready(app: AppHandle) -> crate::mascot::MascotDesktopStateDto {
    crate::mascot::notify_mascot_ready(&app)
}

#[cfg(desktop)]
#[tauri::command]
pub fn toggle_tray_popover_window(app: AppHandle) -> Result<bool, CommandError> {
    crate::tray::toggle_popover_window(&app)
}

// ============================================================================
// AI 多模型中心（全量异步非阻塞）
// ============================================================================

#[tauri::command]
pub async fn get_ai_status(
    ai: State<'_, Arc<AiRuntimeState>>,
) -> Result<AiStatusDto, CommandError> {
    Ok(ai_hub::get_ai_status(&ai).await)
}

#[tauri::command]
pub async fn save_ai_config(
    app: AppHandle,
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: SaveAiConfigRequest,
) -> Result<AiStatusDto, CommandError> {
    ai_hub::save_ai_config(&app, &state, &ai, req).await
}

#[tauri::command]
pub async fn upsert_ai_profile(
    app: AppHandle,
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: UpsertAiProfileRequestDto,
) -> Result<AiStatusDto, CommandError> {
    ai_hub::upsert_ai_profile(&app, &state, &ai, req).await
}

#[tauri::command]
pub async fn delete_ai_profile(
    app: AppHandle,
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    profile_id: String,
) -> Result<AiStatusDto, CommandError> {
    ai_hub::delete_ai_profile(&app, &state, &ai, profile_id).await
}

#[tauri::command]
pub async fn duplicate_ai_profile(
    app: AppHandle,
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    profile_id: String,
) -> Result<AiStatusDto, CommandError> {
    ai_hub::duplicate_ai_profile(&app, &state, &ai, profile_id).await
}

#[tauri::command]
pub async fn activate_ai_profile(
    app: AppHandle,
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    profile_id: Option<String>,
    model: Option<String>,
) -> Result<AiStatusDto, CommandError> {
    ai_hub::activate_ai_profile(&app, &state, &ai, profile_id, model).await
}

#[tauri::command]
pub async fn test_ai_connection(
    app: AppHandle,
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: Option<TestAiConnectionRequestDto>,
) -> Result<AiConnectionTestResult, CommandError> {
    ai_hub::test_ai_connection(&app, &state, &ai, req).await
}

#[tauri::command]
pub async fn fetch_ai_provider_models(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: FetchAiModelsRequestDto,
) -> Result<AiModelDiscoveryResultDto, CommandError> {
    ai_hub::fetch_ai_provider_models(&state, &ai, req).await
}

#[tauri::command]
pub async fn export_ai_profiles(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
) -> Result<String, CommandError> {
    ai_hub::export_ai_profiles(&state, &ai).await
}

#[tauri::command]
pub async fn import_ai_profiles(
    app: AppHandle,
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    json_text: String,
) -> Result<AiImportProfilesResultDto, CommandError> {
    ai_hub::import_ai_profiles(&app, &state, &ai, json_text).await
}

#[tauri::command]
pub async fn ai_mascot_interact(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: AiMascotRequest,
) -> Result<AiMascotReply, CommandError> {
    ai_hub::ai_mascot_interact(&state, &ai, req).await
}

#[tauri::command]
pub async fn ai_suggest_peq(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: AiPeqRequest,
) -> Result<AiPeqSuggestion, CommandError> {
    ai_hub::ai_suggest_peq(&state, &ai, req).await
}

#[tauri::command]
pub async fn ai_diagnose_issue(
    state: State<'_, StudioState>,
    ai: State<'_, Arc<AiRuntimeState>>,
    req: AiDiagnosticRequest,
) -> Result<AiDiagnosticAdvice, CommandError> {
    ai_hub::ai_diagnose_issue(&state, &ai, req).await
}

// ============================================================================
// 四层分级存储引擎（25 个全异步非阻塞命令）
// ============================================================================

#[tauri::command]
pub async fn storage_list_peq_profiles(
    storage: State<'_, Arc<StorageEngine>>,
    kind: Option<PeqProfileKind>,
) -> Result<Vec<PeqProfile>, CommandError> {
    storage::storage_list_peq_profiles(&storage, kind).await
}

#[tauri::command]
pub async fn storage_upsert_peq_profile(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    profile: PeqProfile,
) -> Result<PeqProfile, CommandError> {
    storage::storage_upsert_peq_profile(&app, &storage, profile).await
}

#[tauri::command]
pub async fn storage_delete_peq_profile(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    id: String,
) -> Result<bool, CommandError> {
    storage::storage_delete_peq_profile(&app, &storage, id).await
}

#[tauri::command]
pub async fn storage_reorder_peq_profiles(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    ordered_ids: Vec<String>,
) -> Result<(), CommandError> {
    storage::storage_reorder_peq_profiles(&app, &storage, ordered_ids).await
}

#[tauri::command]
pub async fn storage_list_custom_targets(
    storage: State<'_, Arc<StorageEngine>>,
) -> Result<Vec<CustomTargetCurve>, CommandError> {
    storage::storage_list_custom_targets(&storage).await
}

#[tauri::command]
pub async fn storage_upsert_custom_target(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    curve: CustomTargetCurve,
) -> Result<CustomTargetCurve, CommandError> {
    storage::storage_upsert_custom_target(&app, &storage, curve).await
}

#[tauri::command]
pub async fn storage_delete_custom_target(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    id: String,
) -> Result<bool, CommandError> {
    storage::storage_delete_custom_target(&app, &storage, id).await
}

#[tauri::command]
pub async fn storage_list_room_measurements(
    storage: State<'_, Arc<StorageEngine>>,
) -> Result<Vec<RoomMeasurement>, CommandError> {
    storage::storage_list_room_measurements(&storage).await
}

#[tauri::command]
pub async fn storage_save_room_measurement(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    measurement: RoomMeasurement,
) -> Result<RoomMeasurement, CommandError> {
    storage::storage_save_room_measurement(&app, &storage, measurement).await
}

#[tauri::command]
pub async fn storage_delete_room_measurement(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    id: String,
) -> Result<bool, CommandError> {
    storage::storage_delete_room_measurement(&app, &storage, id).await
}

#[tauri::command]
pub async fn storage_list_community_favorites(
    storage: State<'_, Arc<StorageEngine>>,
    region: Option<CachedCommunityRegion>,
) -> Result<Vec<CommunityFavoriteCacheEntry>, CommandError> {
    storage::storage_list_community_favorites(&storage, region).await
}

#[tauri::command]
pub async fn storage_sync_community_favorites(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    entries: Vec<CommunityFavoriteCacheEntry>,
    replace_region: Option<CachedCommunityRegion>,
) -> Result<Vec<CommunityFavoriteCacheEntry>, CommandError> {
    storage::storage_sync_community_favorites(&app, &storage, entries, replace_region).await
}

#[tauri::command]
pub async fn storage_list_ai_conversations(
    storage: State<'_, Arc<StorageEngine>>,
    scene: Option<AiScene>,
) -> Result<Vec<AiConversation>, CommandError> {
    storage::storage_list_ai_conversations(&storage, scene).await
}

#[tauri::command]
pub async fn storage_get_ai_messages(
    storage: State<'_, Arc<StorageEngine>>,
    conversation_id: String,
) -> Result<Vec<AiMessage>, CommandError> {
    storage::storage_get_ai_messages(&storage, conversation_id).await
}

#[tauri::command]
pub async fn storage_append_ai_message(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    message: AiMessage,
    conversation: Option<AiConversation>,
) -> Result<AiMessage, CommandError> {
    storage::storage_append_ai_message(&app, &storage, message, conversation).await
}

#[tauri::command]
pub async fn storage_delete_ai_conversation(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    id: String,
) -> Result<bool, CommandError> {
    storage::storage_delete_ai_conversation(&app, &storage, id).await
}

#[tauri::command]
pub async fn storage_get_kv_namespace(
    storage: State<'_, Arc<StorageEngine>>,
    namespace: KvNamespace,
) -> Result<Vec<KvEntry>, CommandError> {
    storage::storage_get_kv_namespace(&storage, namespace).await
}

#[tauri::command]
pub async fn storage_set_kv_entry(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    key: String,
    namespace: KvNamespace,
    value: Option<serde_json::Value>,
) -> Result<Option<KvEntry>, CommandError> {
    storage::storage_set_kv_entry(&app, &storage, key, namespace, value).await
}

#[tauri::command]
pub async fn storage_put_asset_blob(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    id: String,
    purpose: BlobPurpose,
    data_url: String,
) -> Result<AssetBlobMeta, CommandError> {
    storage::storage_put_asset_blob(&app, &storage, id, purpose, data_url).await
}

#[tauri::command]
pub async fn storage_get_asset_blob_data_url(
    storage: State<'_, Arc<StorageEngine>>,
    purpose: BlobPurpose,
    id: Option<String>,
) -> Result<Option<String>, CommandError> {
    storage::storage_get_asset_blob_data_url(&storage, purpose, id).await
}

#[tauri::command]
pub async fn storage_delete_asset_blob(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    purpose: Option<BlobPurpose>,
    id: Option<String>,
) -> Result<bool, CommandError> {
    storage::storage_delete_asset_blob(&app, &storage, purpose, id).await
}

#[tauri::command]
pub async fn storage_export_bundle_json(
    state: State<'_, StudioState>,
    storage: State<'_, Arc<StorageEngine>>,
) -> Result<String, CommandError> {
    storage::storage_export_bundle_json(&state, &storage).await
}

#[tauri::command]
pub async fn storage_import_bundle_json(
    app: AppHandle,
    state: State<'_, StudioState>,
    storage: State<'_, Arc<StorageEngine>>,
    ai: State<'_, Arc<AiRuntimeState>>,
    json: String,
    mode: Option<ImportMode>,
) -> Result<ImportReport, CommandError> {
    storage::storage_import_bundle_json(&app, &state, &storage, &ai, json, mode).await
}

#[tauri::command]
pub async fn storage_get_maintenance_report(
    storage: State<'_, Arc<StorageEngine>>,
    maintenance: State<'_, StorageMaintenanceState>,
) -> Result<MaintenanceReportDto, CommandError> {
    storage::storage_get_maintenance_report(&storage, &maintenance).await
}

#[tauri::command]
pub async fn storage_run_maintenance_now(
    app: AppHandle,
    storage: State<'_, Arc<StorageEngine>>,
    maintenance: State<'_, StorageMaintenanceState>,
    aggressive_cache_cleanup: Option<bool>,
) -> Result<MaintenanceReportDto, CommandError> {
    storage::storage_run_maintenance_now(&app, &storage, &maintenance, aggressive_cache_cleanup)
        .await
}
