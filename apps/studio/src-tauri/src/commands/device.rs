//! 硬件控制、状态快照与蓝牙/I2C/RAM 诊断 IPC 处理器。

use std::sync::Arc;

use mm3a_protocol::{EqPreset, FirmwareTrack, InputSource, LedConfig, SleepConfig};
use tauri::{AppHandle, Manager};

use crate::dto::SwitchPersistenceRequest;
#[cfg(desktop)]
use crate::dto::{DebugRamSnapshotDto, I2cRegisterSnapshotDto};
use crate::error::CommandError;
use crate::state::{SnapshotNotifier, StudioSnapshotDto, StudioState};
use crate::switch_policy::{SwitchPolicyEntry, switch_policy_table_for_track};

use super::{broadcast_snapshot, trace_clock, trace_generic_command, trace_snapshot_command};

pub(super) async fn get_studio_snapshot(
    app: AppHandle,
    state: &StudioState,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let app_for_updates = app.clone();
    let notifier: SnapshotNotifier = Arc::new(move |snapshot| {
        broadcast_snapshot(&app_for_updates, snapshot);
    });
    let res = state
        .refresh_snapshot_for_user_request(Some(&notifier))
        .await;
    // 离线态不阻塞当前快照响应；在后台异步发起一次 BLE 发现（若监控循环已在扫则会立即跳过）。
    if let Ok(ref snap) = res
        && !snap.connected
        && state.native_discovery_enabled()
        && !state.is_ota_active()
        && !state.is_preview_active()
    {
        let app_for_ble = app.clone();
        tauri::async_runtime::spawn(async move {
            let app_emit = app_for_ble.clone();
            let bg_notifier: SnapshotNotifier = Arc::new(move |updated| {
                broadcast_snapshot(&app_emit, updated);
            });
            let st = app_for_ble.state::<StudioState>();
            let _ = st
                .refresh_snapshot_with_notifier_and_ble(Some(&bg_notifier), true)
                .await;
        });
    }
    trace_snapshot_command(state, "get_studio_snapshot", started, &res);
    res
}

pub(super) async fn set_input_source(
    app: &AppHandle,
    state: &StudioState,
    input_source: InputSource,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_input_source_async(input_source).await;
    trace_snapshot_command(state, "set_input_source", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_master_volume(
    app: &AppHandle,
    state: &StudioState,
    volume: u8,
    persist: Option<bool>,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .set_master_volume_async(volume, persist.unwrap_or(false))
        .await;
    trace_snapshot_command(state, "set_master_volume", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn step_master_volume(
    app: &AppHandle,
    state: &StudioState,
    delta: i8,
    unmute_on_up: Option<bool>,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .step_master_volume_async(delta, unmute_on_up.unwrap_or(true))
        .await;
    trace_snapshot_command(state, "step_master_volume", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_mute(
    app: &AppHandle,
    state: &StudioState,
    muted: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_mute_async(muted).await;
    trace_snapshot_command(state, "set_mute", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn toggle_mute(
    app: &AppHandle,
    state: &StudioState,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.toggle_mute_async().await;
    trace_snapshot_command(state, "toggle_mute", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_lr_reverse(
    app: &AppHandle,
    state: &StudioState,
    reversed: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_lr_reverse_async(reversed).await;
    trace_snapshot_command(state, "set_lr_reverse", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_auto_sleep(
    app: &AppHandle,
    state: &StudioState,
    sleep: SleepConfig,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_auto_sleep_async(sleep).await;
    trace_snapshot_command(state, "set_auto_sleep", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_eq_preset(
    app: &AppHandle,
    state: &StudioState,
    preset: EqPreset,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_eq_preset_async(preset).await;
    trace_snapshot_command(state, "set_eq_preset", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_led_state(
    app: &AppHandle,
    state: &StudioState,
    led: LedConfig,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_led_state_async(led).await;
    trace_snapshot_command(state, "set_led_state", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_lr_balance(
    app: &AppHandle,
    state: &StudioState,
    balance_db: f32,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_lr_balance_async(balance_db).await;
    trace_snapshot_command(state, "set_lr_balance", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_mono_downmix(
    app: &AppHandle,
    state: &StudioState,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_mono_downmix_async(enabled).await;
    trace_snapshot_command(state, "set_mono_downmix", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_bt_game_mode(
    app: &AppHandle,
    state: &StudioState,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_bt_game_mode_async(enabled).await;
    trace_snapshot_command(state, "set_bt_game_mode", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_prompt_tone_muted(
    app: &AppHandle,
    state: &StudioState,
    muted: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_prompt_tone_muted_async(muted).await;
    trace_snapshot_command(state, "set_prompt_tone_muted", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_boot_default_input(
    app: &AppHandle,
    state: &StudioState,
    boot_default_source: Option<InputSource>,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .set_boot_default_input_async(boot_default_source)
        .await;
    trace_snapshot_command(state, "set_boot_default_input", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_ldac_enabled(
    app: &AppHandle,
    state: &StudioState,
    enabled: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_ldac_enabled_async(enabled).await;
    trace_snapshot_command(state, "set_ldac_enabled", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) fn get_switch_policy_table(
    state: &StudioState,
    track: Option<FirmwareTrack>,
) -> Vec<SwitchPolicyEntry> {
    let resolved_track = track.unwrap_or_else(|| {
        state
            .snapshot()
            .map_or(FirmwareTrack::V2Full, |snap| snap.firmware_track)
    });
    switch_policy_table_for_track(resolved_track)
}

pub(super) async fn set_switch_with_persistence(
    app: &AppHandle,
    state: &StudioState,
    req: SwitchPersistenceRequest,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_switch_with_persistence_async(&req).await;
    trace_snapshot_command(state, "set_switch_with_persistence", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) fn set_firmware_track_preview(
    app: &AppHandle,
    state: &StudioState,
    track: FirmwareTrack,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_firmware_track_preview(track);
    trace_snapshot_command(state, "set_firmware_track_preview", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn bt_enter_pairing(
    app: &AppHandle,
    state: &StudioState,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.bt_enter_pairing_async().await;
    trace_snapshot_command(state, "bt_enter_pairing", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn bt_clear_pdl(
    app: &AppHandle,
    state: &StudioState,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.bt_clear_pdl_async().await;
    trace_snapshot_command(state, "bt_clear_pdl", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn clear_bt_pair_and_power_off(
    app: &AppHandle,
    state: &StudioState,
    confirmed: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.clear_bt_pair_and_power_off_async(confirmed).await;
    trace_snapshot_command(state, "clear_bt_pair_and_power_off", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_multipoint_labs(
    app: &AppHandle,
    state: &StudioState,
    enabled: bool,
    acknowledge_labs_risk: bool,
    disable_ldac_automatically: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .set_multipoint_labs_async(enabled, acknowledge_labs_risk, disable_ldac_automatically)
        .await;
    trace_snapshot_command(state, "set_multipoint_labs", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

#[cfg(desktop)]
pub(super) async fn read_acm_i2c_register(
    state: &StudioState,
    bus_address: String,
    page: u8,
    reg: u8,
) -> Result<I2cRegisterSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .read_acm_i2c_register_async(&bus_address, page, reg)
        .await;
    trace_generic_command(
        state,
        "read_acm_i2c_register",
        started,
        &res,
        serde_json::json!({ "busAddress": bus_address, "page": page, "reg": reg }),
    );
    res
}

#[cfg(desktop)]
pub(super) async fn write_acm_i2c_register(
    state: &StudioState,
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
        state,
        "write_acm_i2c_register",
        started,
        &res,
        serde_json::json!({ "busAddress": bus_address, "page": page, "reg": reg }),
    );
    res
}

#[cfg(desktop)]
pub(super) async fn read_debug_ram_snapshot(
    state: &StudioState,
) -> Result<DebugRamSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.read_debug_ram_snapshot_async().await;
    trace_generic_command(
        state,
        "read_debug_ram_snapshot",
        started,
        &res,
        serde_json::json!({}),
    );
    res
}
