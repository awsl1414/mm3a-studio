mod commands;
mod state;
#[cfg(desktop)]
mod tray;

use state::StudioState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::focus_main_window(app);
        }))
        .plugin(tauri_plugin_positioner::init());

    builder
        .plugin(tauri_plugin_opener::init())
        .manage(StudioState::default())
        .setup(|app| {
            #[cfg(desktop)]
            tray::setup_desktop_tray(app)?;
            #[cfg(not(desktop))]
            let _ = app;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_studio_snapshot,
            commands::set_input_source,
            commands::set_master_volume,
            commands::set_mute,
            commands::set_lr_reverse,
            commands::set_auto_sleep,
            commands::set_eq_preset,
            commands::set_led_state,
            commands::set_lr_balance,
            commands::set_mono_downmix,
            commands::set_bt_game_mode,
            commands::set_prompt_tone_muted,
            commands::set_peq_band,
            commands::set_firmware_track_preview,
            commands::open_main_window,
            commands::hide_tray_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MM3A Studio application");
}
