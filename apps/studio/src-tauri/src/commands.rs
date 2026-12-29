// Tauri 2 的 #[tauri::command] 要求 AppHandle 与 State<'_, T> 按值传入以实现 CommandArg。
#![allow(clippy::needless_pass_by_value)]

use mm3a_protocol::{EqPreset, FirmwareTrack, InputSource, LedConfig, PeqBand, SleepConfig};
use tauri::{AppHandle, Emitter, State};

use crate::dto::{
    ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult, BuildPatchFotRequest,
    CommunityLikeResultDto, CommunityLoginRequest, CommunityPresetRemoteDto, CommunitySessionDto,
    DebugRamSnapshotDto, I2cRegisterSnapshotDto, OtaPreflightDto, PatchFotInspectDto,
    PublishPresetRequest, StartBleOtaRequest,
};
use crate::error::CommandError;
use crate::state::{OtaStatusDto, StudioSnapshotDto, StudioState, VisualPreferencesDto};

pub const SNAPSHOT_EVENT: &str = "studio://snapshot-updated";
pub const PREFERENCES_EVENT: &str = "studio://preferences-updated";

fn broadcast_snapshot(app: &AppHandle, snapshot: &StudioSnapshotDto) {
    let _ = app.emit(SNAPSHOT_EVENT, snapshot);
}

fn broadcast_preferences(app: &AppHandle, prefs: &VisualPreferencesDto) {
    let _ = app.emit(PREFERENCES_EVENT, prefs);
}

#[tauri::command]
pub async fn get_studio_snapshot(
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    state.refresh_snapshot_async().await
}

#[tauri::command]
pub async fn set_input_source(
    app: AppHandle,
    state: State<'_, StudioState>,
    input_source: InputSource,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_input_source_async(input_source).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_master_volume(
    app: AppHandle,
    state: State<'_, StudioState>,
    volume: u8,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_master_volume_async(volume).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_mute(
    app: AppHandle,
    state: State<'_, StudioState>,
    muted: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_mute_async(muted).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_lr_reverse(
    app: AppHandle,
    state: State<'_, StudioState>,
    reversed: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_lr_reverse_async(reversed).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_auto_sleep(
    app: AppHandle,
    state: State<'_, StudioState>,
    sleep: SleepConfig,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_auto_sleep_async(sleep).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_eq_preset(
    app: AppHandle,
    state: State<'_, StudioState>,
    preset: EqPreset,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_eq_preset_async(preset).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_peq_band(
    app: AppHandle,
    state: State<'_, StudioState>,
    band: PeqBand,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_peq_band_async(band).await?;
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
    let snapshot = state
        .apply_peq_bands_async(bands, pre_gain_db, persist)
        .await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_pre_gain_db(
    app: AppHandle,
    state: State<'_, StudioState>,
    pre_gain_db: f32,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_pre_gain_db_async(pre_gain_db).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_led_state(
    app: AppHandle,
    state: State<'_, StudioState>,
    led: LedConfig,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_led_state_async(led).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_lr_balance(
    app: AppHandle,
    state: State<'_, StudioState>,
    balance_db: f32,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_lr_balance_async(balance_db).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_mono_downmix(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_mono_downmix_async(enabled).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_bt_game_mode(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_bt_game_mode_async(enabled).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_prompt_tone_muted(
    app: AppHandle,
    state: State<'_, StudioState>,
    muted: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_prompt_tone_muted_async(muted).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_boot_default_input(
    app: AppHandle,
    state: State<'_, StudioState>,
    boot_default_source: Option<InputSource>,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state
        .set_boot_default_input_async(boot_default_source)
        .await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_ldac_enabled(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_ldac_enabled_async(enabled).await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_multipoint_enabled(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.set_multipoint_enabled_async(enabled).await?;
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
    let (snapshot, prefs) = state.set_visual_preferences(preferences)?;
    #[cfg(desktop)]
    crate::tray::sync_desktop_locale(&app, prefs.locale);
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
    let snapshot = state.set_firmware_track_preview(track)?;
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
pub fn get_community_session(
    state: State<'_, StudioState>,
) -> Result<CommunitySessionDto, CommandError> {
    state.get_community_session()
}

#[tauri::command]
pub async fn login_community(
    state: State<'_, StudioState>,
    req: CommunityLoginRequest,
) -> Result<CommunitySessionDto, CommandError> {
    state.login_community(req).await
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
) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
    state.list_community_presets(query).await
}

#[tauri::command]
pub async fn toggle_community_like(
    state: State<'_, StudioState>,
    preset_id: String,
) -> Result<CommunityLikeResultDto, CommandError> {
    state.toggle_community_like(&preset_id).await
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
    state.run_ota_preflight(&fot_path).await
}

#[tauri::command]
pub async fn start_ble_ff15_ota(
    app: AppHandle,
    state: State<'_, StudioState>,
    req: StartBleOtaRequest,
) -> Result<OtaStatusDto, CommandError> {
    let (updated_snapshot, status) = state.start_ble_ff15_ota(&req).await?;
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
    let snapshot = state.bt_enter_pairing_async().await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn bt_clear_pdl(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.bt_clear_pdl_async().await?;
    broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn clear_bt_pair_and_power_off(
    app: AppHandle,
    state: State<'_, StudioState>,
    confirmed: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.clear_bt_pair_and_power_off_async(confirmed).await?;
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
    let snapshot = state
        .set_multipoint_labs_async(enabled, acknowledge_labs_risk, disable_ldac_automatically)
        .await?;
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
    state
        .read_acm_i2c_register_async(&bus_address, page, reg)
        .await
}

#[tauri::command]
pub async fn write_acm_i2c_register(
    state: State<'_, StudioState>,
    bus_address: String,
    page: u8,
    reg: u8,
    value: u8,
) -> Result<I2cRegisterSnapshotDto, CommandError> {
    state
        .write_acm_i2c_register_async(&bus_address, page, reg, value)
        .await
}

#[tauri::command]
pub async fn read_debug_ram_snapshot(
    state: State<'_, StudioState>,
) -> Result<DebugRamSnapshotDto, CommandError> {
    state.read_debug_ram_snapshot_async().await
}
