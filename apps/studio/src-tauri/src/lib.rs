mod bridge;
mod commands;
mod dto;
mod error;
mod prefs_store;
mod state;
#[cfg(test)]
mod tests;
#[cfg(desktop)]
mod tray;

use std::sync::Arc;

use bridge::default_offline_builds_dir;
use mm3a_community::{CredentialStore, InMemoryCredentialStore, IsolatedFileCredentialStore};
use mm3a_core::{InMemoryPreferenceStore, PreferenceStore};
use mm3a_daemon::{DaemonRpcBackend, default_daemon_endpoint};
use prefs_store::FilePreferenceStore;
use state::StudioState;
use tauri::Manager;

const PREFERENCES_FILE_NAME: &str = "preferences.json";
const DAEMON_CLIENT_NAME: &str = "mm3a-studio";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = tray::focus_main_window(app);
        }))
        .plugin(tauri_plugin_positioner::init());

    let run_result = builder
        .setup(|app| {
            let config_dir = match app.path().app_config_dir() {
                Ok(dir) => Some(dir),
                Err(err) => {
                    eprintln!("无法解析应用配置目录，回退至内存偏好与凭据存储：{err}");
                    None
                }
            };
            let pref_store: Arc<dyn PreferenceStore> = match &config_dir {
                Some(dir) => Arc::new(FilePreferenceStore::new(dir.join(PREFERENCES_FILE_NAME))),
                None => Arc::new(InMemoryPreferenceStore::default()),
            };
            let credential_store: Arc<dyn CredentialStore> = match &config_dir {
                Some(dir) => Arc::new(IsolatedFileCredentialStore::new(dir)),
                None => Arc::new(InMemoryCredentialStore::new()),
            };
            let offline_builds_dir = default_offline_builds_dir(config_dir.as_deref());
            let daemon_backend =
                DaemonRpcBackend::new(default_daemon_endpoint(), DAEMON_CLIENT_NAME);

            app.manage(StudioState::new_host(
                pref_store,
                credential_store,
                None,
                Some(daemon_backend),
                offline_builds_dir,
                cfg!(debug_assertions),
            ));

            #[cfg(desktop)]
            tray::setup_desktop_tray(app)?;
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
            commands::set_peq_band,
            commands::apply_peq_bands,
            commands::set_pre_gain_db,
            commands::set_led_state,
            commands::set_lr_balance,
            commands::set_mono_downmix,
            commands::set_bt_game_mode,
            commands::set_prompt_tone_muted,
            commands::set_boot_default_input,
            commands::set_ldac_enabled,
            commands::set_multipoint_enabled,
            commands::set_minimize_to_tray,
            commands::set_visual_preferences,
            commands::set_firmware_track_preview,
            commands::open_main_window,
            commands::hide_tray_window,
            commands::solve_autoeq,
            commands::import_apo_text,
            commands::export_apo_text,
            commands::get_community_session,
            commands::login_community,
            commands::logout_community,
            commands::list_community_presets,
            commands::toggle_community_like,
            commands::publish_community_preset,
            commands::build_offline_patch_fot,
            commands::inspect_fot_file,
            commands::run_ota_preflight,
            commands::start_ble_ff15_ota,
            commands::bt_enter_pairing,
            commands::bt_clear_pdl,
            commands::clear_bt_pair_and_power_off,
            commands::set_multipoint_labs,
            commands::read_acm_i2c_register,
            commands::write_acm_i2c_register,
            commands::read_debug_ram_snapshot,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = run_result {
        eprintln!("运行 MM3A Studio 应用失败：{err}");
        std::process::exit(1);
    }
}
