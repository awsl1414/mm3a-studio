use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::{
    AutoSleepConfig, EqPresetId, FirmwareInfo, FirmwareTrack, InputSource, LedConfig, PeqBand,
    StudioSnapshot, StudioState, volume_to_db,
};

const SNAPSHOT_EVENT: &str = "studio://snapshot-updated";

fn mutate_and_broadcast<F>(
    app: &AppHandle,
    state: &State<'_, StudioState>,
    mutator: F,
) -> Result<StudioSnapshot, String>
where
    F: FnOnce(&mut StudioSnapshot),
{
    let snapshot = {
        let mut guard = state
            .0
            .lock()
            .map_err(|_| "studio state lock poisoned".to_string())?;
        mutator(&mut guard);
        guard.clone()
    };

    let _ = app.emit(SNAPSHOT_EVENT, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn get_studio_snapshot(state: State<'_, StudioState>) -> Result<StudioSnapshot, String> {
    let guard = state
        .0
        .lock()
        .map_err(|_| "studio state lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn set_input_source(
    app: AppHandle,
    state: State<'_, StudioState>,
    input_source: InputSource,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        snap.input_source = input_source;
        snap.refresh_stream();
    })
}

#[tauri::command]
pub fn set_master_volume(
    app: AppHandle,
    state: State<'_, StudioState>,
    volume: u8,
) -> Result<StudioSnapshot, String> {
    let clamped = volume.min(100);
    mutate_and_broadcast(&app, &state, |snap| {
        snap.master_volume = clamped;
        snap.volume_db = volume_to_db(clamped);
        if clamped > 0 && snap.muted {
            snap.muted = false;
        }
    })
}

#[tauri::command]
pub fn set_mute(
    app: AppHandle,
    state: State<'_, StudioState>,
    muted: bool,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        snap.muted = muted;
    })
}

#[tauri::command]
pub fn set_lr_reverse(
    app: AppHandle,
    state: State<'_, StudioState>,
    reversed: bool,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        snap.lr_reverse = reversed;
    })
}

#[tauri::command]
pub fn set_auto_sleep(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
    timeout_minutes: u16,
) -> Result<StudioSnapshot, String> {
    let clamped_timeout = timeout_minutes.clamp(5, 120);
    mutate_and_broadcast(&app, &state, |snap| {
        snap.auto_sleep = AutoSleepConfig {
            enabled,
            timeout_minutes: clamped_timeout,
        };
    })
}

#[tauri::command]
pub fn set_eq_preset(
    app: AppHandle,
    state: State<'_, StudioState>,
    preset: EqPresetId,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        snap.eq_preset = preset;
        if let Some(gains) = preset.gains() {
            for (band, gain) in snap.peq_bands.iter_mut().zip(gains) {
                band.gain_db = gain;
            }
        }
    })
}

#[tauri::command]
pub fn set_led_state(
    app: AppHandle,
    state: State<'_, StudioState>,
    mut led: LedConfig,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        if led.follow_input_color {
            led.color_hex = snap.input_source.led_color_hex().to_string();
        }
        snap.led = led;
    })
}

#[tauri::command]
pub fn set_lr_balance(
    app: AppHandle,
    state: State<'_, StudioState>,
    balance_db: f32,
) -> Result<StudioSnapshot, String> {
    let stepped = (balance_db.clamp(-6.0, 6.0) * 20.0).round() / 20.0;
    mutate_and_broadcast(&app, &state, |snap| {
        snap.lr_balance_db = stepped;
    })
}

#[tauri::command]
pub fn set_mono_downmix(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        snap.mono_downmix = enabled;
    })
}

#[tauri::command]
pub fn set_bt_game_mode(
    app: AppHandle,
    state: State<'_, StudioState>,
    enabled: bool,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        snap.bt_game_mode = enabled;
    })
}

#[tauri::command]
pub fn set_prompt_tone_muted(
    app: AppHandle,
    state: State<'_, StudioState>,
    muted: bool,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        snap.prompt_tone_muted = muted;
    })
}

#[tauri::command]
pub fn set_peq_band(
    app: AppHandle,
    state: State<'_, StudioState>,
    band: PeqBand,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        snap.eq_preset = EqPresetId::CustomPeq;
        if let Some(target) = snap.peq_bands.iter_mut().find(|b| b.index == band.index) {
            *target = PeqBand {
                index: band.index,
                freq_hz: band.freq_hz.clamp(20, 20_000),
                gain_db: band.gain_db.clamp(-12.0, 12.0),
                q: band.q.clamp(0.5, 10.0),
                enabled: band.enabled,
            };
        }
    })
}

#[tauri::command]
pub fn set_firmware_track_preview(
    app: AppHandle,
    state: State<'_, StudioState>,
    track: FirmwareTrack,
) -> Result<StudioSnapshot, String> {
    mutate_and_broadcast(&app, &state, |snap| {
        snap.firmware = FirmwareInfo::for_track(track);
    })
}

#[tauri::command]
pub fn open_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(main_window) = app.get_webview_window("main") {
        let _ = main_window.show();
        let _ = main_window.unminimize();
        let _ = main_window.set_focus();
    }
    #[cfg(desktop)]
    if let Some(tray_window) = app.get_webview_window("tray") {
        let _ = tray_window.hide();
    }
    Ok(())
}

#[tauri::command]
pub fn hide_tray_window(app: AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    if let Some(tray_window) = app.get_webview_window("tray") {
        let _ = tray_window.hide();
    }
    #[cfg(not(desktop))]
    let _ = app;
    Ok(())
}
