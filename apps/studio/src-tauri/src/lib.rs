mod ai;
#[cfg(desktop)]
mod automation_runtime;
#[cfg(desktop)]
mod autostart;
mod bridge;
mod commands;
#[cfg(feature = "dev-debug")]
mod dev_debug;
mod dto;
mod dto_official_firmware;
#[cfg(feature = "dto-schema")]
mod dto_schema;
mod error;
mod ios_tabbar;
mod keyring_backend;
#[cfg(desktop)]
mod linux_udev;
mod liquid_glass;
#[cfg(desktop)]
mod mascot;
mod notifications;
mod power_events;
mod prefs_store;
mod services;
mod snapshot;
mod state;
mod switch_policy;
#[cfg(test)]
mod tests;
#[cfg(desktop)]
mod tray;
mod updater;
mod updater_source;

#[cfg(feature = "dto-schema")]
pub use dto::export_studio_dto_schema_json;

#[cfg(desktop)]
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(desktop)]
use automation_runtime::{
    AutomationRuntime, DEFAULT_FOREGROUND_DEBOUNCE_MS, DesktopEnvironmentProbe,
};
use bridge::default_offline_builds_dir;
use mm3a_community::{
    CredentialStore, InMemoryCredentialStore, IsolatedFileCredentialStore, KeyringBackend,
    LayeredCredentialStore, SystemKeyringBridge,
};
use mm3a_core::{InMemoryPreferenceStore, Mm3aController, PreferenceStore};
#[cfg(desktop)]
use mm3a_daemon::{DaemonRpcBackend, default_daemon_endpoint};
use mm3a_storage::{MaintenanceReport, StorageEngine, StoragePaths};
use power_events::{PowerLifecycleCoordinator, platform_power_backend_name};
use prefs_store::FilePreferenceStore;
#[cfg(desktop)]
use state::SnapshotNotifier;
use state::StorageMaintenanceState;
use state::StudioState;
#[cfg(desktop)]
use state::{PollTransportState, run_host_connection_loop};
use tauri::Manager;

/// 主窗口唯一标签（跨模块共享，避免非桌面端隐式依赖 `tray` 模块）。
#[cfg(desktop)]
pub(crate) const MAIN_WINDOW_LABEL: &str = "main";

#[cfg(desktop)]
const DAEMON_CLIENT_NAME: &str = "mm3a-studio";
#[cfg(all(desktop, any(debug_assertions, feature = "dev-debug")))]
const ENV_DAEMON_ENDPOINT: &str = "MM3A_DAEMON_ENDPOINT";
#[cfg(all(desktop, any(debug_assertions, feature = "dev-debug")))]
const ENV_OPEN_DEVTOOLS: &str = "MM3A_OPEN_DEVTOOLS";

/// 解析守护进程端点：仅在桌面端 `debug_assertions` 或 `dev-debug` 下允许 `MM3A_DAEMON_ENDPOINT` 覆写。
#[cfg(desktop)]
fn resolve_daemon_endpoint() -> PathBuf {
    #[cfg(any(debug_assertions, feature = "dev-debug"))]
    if let Some(custom) = state::normalize_non_empty_env(std::env::var(ENV_DAEMON_ENDPOINT).ok()) {
        return PathBuf::from(custom);
    }
    default_daemon_endpoint()
}

/// 解析开发态布尔开关环境变量（仅 `1` / `true` / `yes` / `on` 为真）。
#[cfg(any(all(desktop, any(debug_assertions, feature = "dev-debug")), test))]
pub(crate) fn parse_dev_bool_flag(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

#[cfg(all(desktop, any(debug_assertions, feature = "dev-debug")))]
fn should_open_devtools_from_env() -> bool {
    std::env::var(ENV_OPEN_DEVTOOLS).is_ok_and(|raw| parse_dev_bool_flag(&raw))
}

/// 桌面端后台异步管理设备连接：
/// 优先订阅运行中的 `mm3a-daemon` 事件流并实时维护原子 `daemon_reachable` 缓存；
/// 若 daemon 不可达，自动回退进程内原生 USB HID/BLE 发现与热插拔轮询，
/// 绝不阻塞宿主启动且在 OTA 活动期、手动预览期与用户交互 1.5 秒退避窗口内自动避让。
#[cfg(desktop)]
fn spawn_host_connection_monitor(app_handle: tauri::AppHandle, daemon: DaemonRpcBackend) {
    let daemon_reachable = app_handle.state::<StudioState>().daemon_reachable_flag();
    tauri::async_runtime::spawn(async move {
        let app_for_ota = app_handle.clone();
        let app_for_vis = app_handle.clone();
        run_host_connection_loop(
            daemon,
            Some(daemon_reachable),
            move || app_for_ota.state::<StudioState>().is_ota_active(),
            move || app_for_vis.state::<StudioState>().is_any_window_visible(),
            move |allow_ble_scan| {
                let app_for_refresh = app_handle.clone();
                async move {
                    let app_emit = app_for_refresh.clone();
                    let notifier: SnapshotNotifier = Arc::new(move |snap| {
                        commands::broadcast_snapshot(&app_emit, snap);
                    });
                    let state = app_for_refresh.state::<StudioState>();
                    state
                        .refresh_snapshot_with_notifier_and_ble(Some(&notifier), allow_ble_scan)
                        .await
                        .map_or(PollTransportState::Disconnected, |snap| {
                            PollTransportState::from_snapshot(&snap)
                        })
                }
            },
            None,
        )
        .await;
    });
}

fn resolve_host_storage_paths(app: &tauri::App) -> Option<StoragePaths> {
    #[cfg(target_os = "android")]
    {
        // Android 沙盒下 `app_data_dir()` 指向应用专属 `filesDir`，`app_cache_dir()` 指向 `cacheDir`；
        // 映射到 `for_android_app` 以隔离持久化配置（files/config）、SQLite/Blob（files/data）与可清理缓存。
        let files_dir = app
            .path()
            .app_data_dir()
            .or_else(|_| app.path().app_config_dir())
            .ok()?;
        let cache_dir = app
            .path()
            .app_cache_dir()
            .unwrap_or_else(|_| files_dir.join("cache"));
        Some(StoragePaths::for_android_app(files_dir, cache_dir))
    }
    #[cfg(not(target_os = "android"))]
    {
        let config_dir = app.path().app_config_dir().ok();
        let data_dir = app.path().app_data_dir().ok();
        let cache_dir = app.path().app_cache_dir().ok();

        match (config_dir, data_dir, cache_dir) {
            (Some(cfg), Some(data), Some(cache)) => {
                Some(StoragePaths::from_host_dirs(cfg, data, cache))
            }
            (cfg, data, cache) => {
                let shared = StoragePaths::resolve_shared().ok()?;
                Some(StoragePaths::from_host_dirs(
                    cfg.unwrap_or(shared.config_dir),
                    data.unwrap_or(shared.data_dir),
                    cache.unwrap_or(shared.cache_dir),
                ))
            }
        }
    }
}

/// 延迟后台维护与 OS Keychain 懒预热窗口（启动首帧渲染后再执行，避免冷启动卡顿）。
const STARTUP_BACKGROUND_MAINTENANCE_DELAY_SECS: u64 = 3;

fn open_host_storage_engine(
    paths: Option<&StoragePaths>,
) -> Result<(Arc<StorageEngine>, Option<MaintenanceReport>), Box<dyn std::error::Error>> {
    if let Some(storage_paths) = paths {
        // 冷启动仅执行必要的目录初始化、WAL 配置与 Schema 迁移；全量维护清理交由延迟后台任务完成。
        match StorageEngine::open(storage_paths.clone()) {
            Ok(engine) => return Ok((Arc::new(engine), None)),
            Err(open_err) => {
                // 仅在常规打开失败（如坏库损坏）时触发带坏库隔离重建的维护管线。
                match StorageEngine::open_with_maintenance(
                    storage_paths.clone(),
                    env!("CARGO_PKG_VERSION"),
                ) {
                    Ok((engine, report)) => return Ok((Arc::new(engine), Some(report))),
                    Err(recover_err) => {
                        eprintln!(
                            "打开磁盘存储引擎 `{}` 失败（open: {open_err}; recover: {recover_err}），回退至内存存储引擎继续启动",
                            storage_paths.db_path().display()
                        );
                    }
                }
            }
        }
    }
    let fallback = StorageEngine::open_in_memory()?;
    Ok((Arc::new(fallback), None))
}

/// 启动后延迟 3 秒在后台执行全量存储维护与 OS Keychain 懒预热，确保首帧零阻塞。
fn spawn_deferred_startup_tasks(
    app_handle: tauri::AppHandle,
    storage: Arc<StorageEngine>,
    ai: Arc<ai::AiRuntimeState>,
    skip_initial_maintenance: bool,
) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(
            STARTUP_BACKGROUND_MAINTENANCE_DELAY_SECS,
        ))
        .await;

        if !skip_initial_maintenance {
            let engine = Arc::clone(&storage);
            if let Ok(Ok(report)) = tokio::task::spawn_blocking(move || {
                engine.run_maintenance_now(env!("CARGO_PKG_VERSION"), false)
            })
            .await
            {
                let maintenance_state = app_handle.state::<StorageMaintenanceState>();
                let _ = maintenance_state.update(report);
            }
        }

        // 异步预热 AI 密钥库与社区凭据缓存，避免首次交互等待 OS Keychain。
        let studio_state = app_handle.state::<StudioState>();
        tokio::join!(ai.warm_up_async(), studio_state.warm_up_community_session());
    });
}

macro_rules! studio_invoke_handler {
    ($($extra:path),* $(,)?) => {
        tauri::generate_handler![
            commands::get_studio_snapshot,
            commands::set_input_source,
            commands::set_master_volume,
            commands::step_master_volume,
            commands::set_mute,
            commands::toggle_mute,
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
            commands::set_usb_keepalive,
            commands::set_ldac_enabled,
            commands::get_switch_policy_table,
            commands::set_switch_with_persistence,
            commands::set_minimize_to_tray,
            commands::set_visual_preferences,
            commands::check_app_update,
            commands::install_app_update,
            commands::restart_to_apply_update,
            commands::get_app_update_preferences,
            commands::set_app_update_preferences,
            commands::open_app_update_url,
            commands::set_firmware_track_preview,
            commands::get_liquid_glass_capabilities,
            commands::apply_window_liquid_glass,
            commands::get_system_color_scheme,
            ios_tabbar::get_ios_native_tabbar_capabilities,
            ios_tabbar::configure_ios_native_tabbar,
            ios_tabbar::set_ios_native_tabbar_active_tab,
            ios_tabbar::update_ios_native_tabbar_tabs,
            ios_tabbar::set_ios_native_tabbar_appearance,
            ios_tabbar::set_ios_native_tabbar_locked,
            ios_tabbar::set_ios_native_tabbar_hidden,
            commands::solve_autoeq,
            commands::import_apo_text,
            commands::export_apo_text,
            commands::get_community_session,
            commands::login_community,
            commands::community_send_email_code,
            commands::community_register,
            commands::open_community_web,
            commands::logout_community,
            commands::list_community_presets,
            commands::record_community_download,
            commands::toggle_community_like,
            commands::toggle_community_favorite,
            commands::list_community_favorites,
            commands::list_my_community_presets,
            commands::delete_community_preset,
            commands::list_community_tags,
            commands::list_community_comments,
            commands::post_community_comment,
            commands::fetch_community_avatar,
            commands::fetch_official_fr_catalog,
            commands::fetch_reference_curve_points,
            commands::publish_community_preset,
            commands::inspect_fot_file,
            commands::import_fot_bytes,
            commands::save_text_export_file,
            commands::get_official_firmware_cache_status,
            commands::prepare_official_firmware,
            commands::run_ota_preflight,
            commands::start_ble_ff15_ota,
            commands::bt_enter_pairing,
            commands::bt_clear_pdl,
            commands::clear_bt_pair_and_power_off,
            commands::set_multipoint_labs,
            commands::get_power_lifecycle_status,
            commands::get_notification_permission,
            commands::request_notification_permission,
            commands::send_system_notification,
            commands::get_ai_status,
            commands::save_ai_config,
            commands::upsert_ai_profile,
            commands::delete_ai_profile,
            commands::duplicate_ai_profile,
            commands::activate_ai_profile,
            commands::test_ai_connection,
            commands::fetch_ai_provider_models,
            commands::export_ai_profiles,
            commands::import_ai_profiles,
            commands::ai_mascot_interact,
            commands::ai_suggest_peq,
            commands::ai_diagnose_issue,
            commands::storage_list_peq_profiles,
            commands::storage_upsert_peq_profile,
            commands::storage_delete_peq_profile,
            commands::storage_reorder_peq_profiles,
            commands::storage_list_custom_targets,
            commands::storage_upsert_custom_target,
            commands::storage_delete_custom_target,
            commands::storage_list_room_measurements,
            commands::storage_save_room_measurement,
            commands::storage_delete_room_measurement,
            commands::storage_list_community_favorites,
            commands::storage_sync_community_favorites,
            commands::storage_list_ai_conversations,
            commands::storage_get_ai_messages,
            commands::storage_append_ai_message,
            commands::storage_delete_ai_conversation,
            commands::storage_get_kv_namespace,
            commands::storage_set_kv_entry,
            commands::storage_put_asset_blob,
            commands::storage_get_asset_blob_data_url,
            commands::storage_delete_asset_blob,
            commands::storage_export_bundle_json,
            commands::storage_import_bundle_json,
            commands::storage_get_maintenance_report,
            commands::storage_run_maintenance_now,
            $($extra,)*
        ]
    };
}

// 仅 desktop 且未开启 dev-debug 时恒返回 Some；其余构建分支存在 None 早退。
#[cfg(desktop)]
type InitDaemonHandle = Option<DaemonRpcBackend>;
#[cfg(not(desktop))]
type InitDaemonHandle = ();

#[cfg_attr(
    all(desktop, not(feature = "dev-debug")),
    allow(clippy::unnecessary_wraps)
)]
fn init_studio_state_and_daemon(
    app: &mut tauri::App,
    storage_paths: Option<&StoragePaths>,
    os_keyring: Arc<dyn KeyringBackend>,
    direct_controller: Arc<Mm3aController>,
    initial_prefs: Option<mm3a_core::StudioPreferences>,
) -> InitDaemonHandle {
    let pref_store: Arc<dyn PreferenceStore> = match storage_paths {
        Some(paths) => Arc::new(FilePreferenceStore::new(paths.preferences_path())),
        None => Arc::new(InMemoryPreferenceStore::default()),
    };
    let credential_store: Arc<dyn CredentialStore> = match storage_paths {
        Some(paths) => Arc::new(LayeredCredentialStore::with_keyring_and_file(
            SystemKeyringBridge::new(os_keyring),
            IsolatedFileCredentialStore::new(&paths.config_dir),
        )),
        None => Arc::new(InMemoryCredentialStore::new()),
    };
    let offline_builds_dir = match storage_paths {
        Some(paths) => paths.offline_builds_dir(),
        None => default_offline_builds_dir(None),
    };
    let firmware_dir = match storage_paths {
        Some(paths) => paths.data_dir.join("firmware"),
        None => offline_builds_dir.join("firmware"),
    };
    let allow_preview = cfg!(any(debug_assertions, feature = "dev-debug"));

    #[cfg(desktop)]
    {
        #[cfg(feature = "dev-debug")]
        if let Some(mock_track) = dev_debug::resolve_env_mock_track() {
            let mut studio_state = StudioState::new_with_backends_and_prefs(
                pref_store,
                initial_prefs,
                credential_store,
                Some(direct_controller),
                None,
                offline_builds_dir,
                allow_preview,
                false,
            );
            studio_state.set_firmware_dir(firmware_dir);
            studio_state.install_dev_mock_track_sync(mock_track);
            app.manage(studio_state);

            let app_for_mock_init = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let st = app_for_mock_init.state::<StudioState>();
                if let Ok(snap) = st.refresh_snapshot_with_ble_scan(false).await {
                    commands::broadcast_snapshot(&app_for_mock_init, &snap);
                }
            });
            return None;
        }
        let daemon_backend = DaemonRpcBackend::new(resolve_daemon_endpoint(), DAEMON_CLIENT_NAME);
        let daemon_clone = daemon_backend.clone();
        let mut studio_state = StudioState::new_with_backends_and_prefs(
            pref_store,
            initial_prefs,
            credential_store,
            Some(direct_controller),
            Some(daemon_backend),
            offline_builds_dir,
            allow_preview,
            true,
        );
        studio_state.set_firmware_dir(firmware_dir);
        app.manage(studio_state);
        Some(daemon_clone)
    }

    #[cfg(not(desktop))]
    {
        let mut studio_state = StudioState::new_mobile_with_backends_and_prefs(
            pref_store,
            initial_prefs,
            credential_store,
            Some(direct_controller),
            offline_builds_dir,
            allow_preview,
            true,
        );
        studio_state.set_firmware_dir(firmware_dir);
        #[cfg(feature = "dev-debug")]
        if let Some(mock_track) = dev_debug::resolve_env_mock_track() {
            studio_state.install_dev_mock_track_sync(mock_track);
        }
        app.manage(studio_state);
    }
}

#[cfg(desktop)]
fn init_desktop_shell(
    app: &mut tauri::App,
    storage: Arc<StorageEngine>,
    daemon_for_events: Option<DaemonRpcBackend>,
    power_coordinator: Arc<PowerLifecycleCoordinator>,
) -> Result<(), Box<dyn std::error::Error>> {
    let env_probe = DesktopEnvironmentProbe::detect_current();
    let automation_runtime = Arc::new(AutomationRuntime::new(
        env_probe.clone(),
        Some(storage),
        DEFAULT_FOREGROUND_DEBOUNCE_MS,
    ));
    app.manage(Arc::clone(&automation_runtime));
    if let Some(daemon_backend) = daemon_for_events {
        spawn_host_connection_monitor(app.handle().clone(), daemon_backend);
    }
    services::vu_poller::spawn_usb_vu_telemetry_poller(app.handle().clone());
    app.manage(tray::MainWindowReadyState::default());
    app.manage(mascot::MascotWindowManager::default());
    app.manage(power_events::desktop::spawn_desktop_power_monitor(
        app.handle().clone(),
        power_coordinator,
    ));
    let fg_detector = Arc::new(automation_runtime::PlatformForegroundDetector::new(
        env_probe,
    ));
    automation_runtime::desktop::spawn_desktop_automation_scheduler(
        app.handle().clone(),
        automation_runtime,
        fg_detector,
    );
    tray::setup_desktop_tray(app)?;
    Ok(())
}

#[cfg(not(desktop))]
fn init_mobile_shell(app: &tauri::App, #[cfg(target_os = "ios")] controller: Arc<Mm3aController>) {
    #[cfg(target_os = "ios")]
    {
        let monitor_gate = Arc::new(services::mobile_discovery::MobileMonitorGate::new());
        app.manage(Arc::clone(&monitor_gate));
        services::mobile_discovery::spawn_mobile_ble_monitor(
            app.handle().clone(),
            controller,
            monitor_gate,
        );
        if let Err(err) = ios_tabbar::register_event_forwarders(app.handle()) {
            eprintln!("注册 iOS 原生底栏事件转发失败，回退至 Web 底栏：{err}");
        }
        tracing::info!(
            allow_preview = cfg!(any(debug_assertions, feature = "dev-debug")),
            "mm3a-studio iOS 初始化完成：前后台自适应 BLE 监测已启动"
        );
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = app;
        tracing::info!(
            allow_preview = cfg!(any(debug_assertions, feature = "dev-debug")),
            "mm3a-studio Android 初始化完成：尚未接线原生硬件传输驱动，已跳过后台空转轮询"
        );
    }
}

fn setup_studio_app(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let storage_paths = resolve_host_storage_paths(app);
    let (storage, recovered_report) = open_host_storage_engine(storage_paths.as_ref())?;
    let skip_initial_maintenance = recovered_report.is_some();
    app.manage(Arc::clone(&storage));
    app.manage(match recovered_report {
        Some(report) => StorageMaintenanceState::new(report),
        None => StorageMaintenanceState::pending_initial(env!("CARGO_PKG_VERSION")),
    });

    // 冷启动仅读取一次持久化应用偏好，复用于原生玻璃初始化与 StudioState。
    let initial_prefs = {
        let pref_store: Arc<dyn PreferenceStore> = match &storage_paths {
            Some(paths) => Arc::new(FilePreferenceStore::new(paths.preferences_path())),
            None => Arc::new(InMemoryPreferenceStore::default()),
        };
        pref_store
            .load()
            .map_err(|err| {
                eprintln!("读取持久化应用偏好失败，使用默认偏好继续启动：{err}");
                err
            })
            .ok()
    };

    let glass_runtime = liquid_glass::LiquidGlassRuntimeState::default();
    if let Some(loaded_prefs) = initial_prefs.as_ref() {
        let req = liquid_glass::LiquidGlassApplyRequest::from_persisted_preferences(loaded_prefs);
        let _ = glass_runtime.record_request(&req);
    }
    app.manage(glass_runtime);
    app.manage(notifications::NotificationRuntimeState::default());
    app.manage(updater::AppUpdaterRuntimeState::default());

    let os_keyring: Arc<dyn KeyringBackend> = Arc::new(keyring_backend::OsKeyringBackend::new());
    let ai_secrets_path = storage_paths
        .as_ref()
        .map(|paths| paths.config_dir.join(ai::AI_SECRETS_FILE_NAME));
    let ai_state = Arc::new(ai::AiRuntimeState::new_lazy_with_keyring(
        Arc::clone(&storage),
        Arc::clone(&os_keyring),
        ai_secrets_path,
    ));
    app.manage(Arc::clone(&ai_state));

    let direct_controller = Arc::new(Mm3aController::new(None, None));
    #[cfg(target_os = "ios")]
    let mobile_controller = Arc::clone(&direct_controller);
    let daemon_for_events = init_studio_state_and_daemon(
        app,
        storage_paths.as_ref(),
        os_keyring,
        Arc::clone(&direct_controller),
        initial_prefs,
    );

    let app_for_vu = app.handle().clone();
    app.state::<StudioState>()
        .set_vu_notifier(Arc::new(move |vu| {
            commands::broadcast_vu_telemetry(&app_for_vu, vu);
        }));
    spawn_deferred_startup_tasks(
        app.handle().clone(),
        Arc::clone(&storage),
        ai_state,
        skip_initial_maintenance,
    );

    let power_coordinator = Arc::new(PowerLifecycleCoordinator::with_default_settle(
        Some(direct_controller),
        platform_power_backend_name(),
    ));
    app.manage(Arc::clone(&power_coordinator));

    #[cfg(desktop)]
    {
        init_desktop_shell(app, storage, daemon_for_events, power_coordinator)?;
        tracing::info!(
            allow_preview = cfg!(any(debug_assertions, feature = "dev-debug")),
            "mm3a-studio 桌面端初始化完成：主窗生命周期、托盘与桌宠管理器已就绪"
        );
    }
    #[cfg(not(desktop))]
    {
        let _ = daemon_for_events;
        #[cfg(target_os = "ios")]
        init_mobile_shell(app, mobile_controller);
        #[cfg(not(target_os = "ios"))]
        init_mobile_shell(app);
    }
    #[cfg(all(desktop, any(debug_assertions, feature = "dev-debug")))]
    if should_open_devtools_from_env()
        && let Some(main_window) = app.get_webview_window(MAIN_WINDOW_LABEL)
    {
        main_window.open_devtools();
    }
    Ok(())
}

fn attach_invoke_handler(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    #[cfg(all(desktop, feature = "dev-debug"))]
    return builder.invoke_handler(studio_invoke_handler!(
        commands::open_main_window,
        commands::notify_main_window_ready,
        commands::focus_main_window_tab,
        commands::hide_tray_window,
        commands::get_linux_usb_permission_status,
        commands::install_linux_udev_rules,
        commands::build_offline_patch_fot,
        commands::pick_fot_file,
        commands::read_acm_i2c_register,
        commands::write_acm_i2c_register,
        commands::read_debug_ram_snapshot,
        commands::get_debug_agent_armed,
        commands::set_debug_agent_armed,
        commands::get_automation_state,
        commands::sync_automation_config,
        commands::trigger_hotkey_action,
        commands::evaluate_foreground_app,
        commands::summon_desktop_mascot,
        commands::recall_desktop_mascot,
        commands::get_desktop_mascot_state,
        commands::set_mascot_hit_regions,
        commands::set_mascot_drag_state,
        commands::move_desktop_mascot,
        commands::set_mascot_dock_preference,
        commands::notify_mascot_ready,
        commands::toggle_tray_popover_window,
        dev_debug::dev_dump_diagnostics,
        dev_debug::dev_get_trace,
        dev_debug::dev_clear_trace,
        dev_debug::dev_switch_mock_track,
        dev_debug::dev_inject_mock_fault,
        dev_debug::dev_build_synthetic_fot,
        dev_debug::dev_control_window,
        dev_debug::dev_inspect_storage_health,
        dev_debug::dev_apply_scenario,
    ));

    #[cfg(all(desktop, not(feature = "dev-debug")))]
    return builder.invoke_handler(studio_invoke_handler!(
        commands::open_main_window,
        commands::notify_main_window_ready,
        commands::focus_main_window_tab,
        commands::hide_tray_window,
        commands::get_linux_usb_permission_status,
        commands::install_linux_udev_rules,
        commands::build_offline_patch_fot,
        commands::pick_fot_file,
        commands::read_acm_i2c_register,
        commands::write_acm_i2c_register,
        commands::read_debug_ram_snapshot,
        commands::get_debug_agent_armed,
        commands::set_debug_agent_armed,
        commands::get_automation_state,
        commands::sync_automation_config,
        commands::trigger_hotkey_action,
        commands::evaluate_foreground_app,
        commands::summon_desktop_mascot,
        commands::recall_desktop_mascot,
        commands::get_desktop_mascot_state,
        commands::set_mascot_hit_regions,
        commands::set_mascot_drag_state,
        commands::move_desktop_mascot,
        commands::set_mascot_dock_preference,
        commands::notify_mascot_ready,
        commands::toggle_tray_popover_window,
    ));

    #[cfg(all(not(desktop), feature = "dev-debug"))]
    return builder.invoke_handler(studio_invoke_handler!(
        dev_debug::dev_dump_diagnostics,
        dev_debug::dev_get_trace,
        dev_debug::dev_clear_trace,
        dev_debug::dev_switch_mock_track,
        dev_debug::dev_inject_mock_fault,
        dev_debug::dev_build_synthetic_fot,
        dev_debug::dev_control_window,
        dev_debug::dev_inspect_storage_health,
        dev_debug::dev_apply_scenario,
    ));

    #[cfg(all(not(desktop), not(feature = "dev-debug")))]
    return builder.invoke_handler(studio_invoke_handler!());
}

#[cfg(desktop)]
fn cleanup_desktop_on_exit(app_handle: &tauri::AppHandle) {
    if let Some(power_guard) =
        app_handle.try_state::<power_events::desktop::DesktopPowerMonitorGuard>()
    {
        power_guard.stop();
    }
    mascot::destroy_mascot_window(app_handle);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_writer(std::io::stderr)
        .try_init();
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        "启动 mm3a-studio 宿主进程"
    );

    let builder = tauri::Builder::default().plugin(tauri_plugin_notification::init());
    #[cfg(target_os = "ios")]
    let builder = builder.plugin(mm3a_ios_tabbar::init());
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = tray::focus_main_window(app);
        }))
        .plugin(tauri_plugin_positioner::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build());

    let builder = attach_invoke_handler(builder.setup(setup_studio_app));
    match builder.build(tauri::generate_context!()) {
        Ok(app) => {
            app.run(|app_handle, event| {
                #[cfg(desktop)]
                {
                    tray::sync_desktop_window_visibility_on_run_event(app_handle, &event);
                    match &event {
                        tauri::RunEvent::ExitRequested { api, code, .. } => {
                            let ota_active = app_handle
                                .try_state::<StudioState>()
                                .is_some_and(|st| st.is_ota_active());
                            if tray::should_prevent_exit_requested(ota_active, *code) {
                                api.prevent_exit();
                                tray::notify_ota_exit_blocked(app_handle);
                            } else {
                                cleanup_desktop_on_exit(app_handle);
                            }
                        }
                        tauri::RunEvent::Exit => {
                            cleanup_desktop_on_exit(app_handle);
                        }
                        _ => {}
                    }
                }
                #[cfg(target_os = "ios")]
                services::mobile_discovery::sync_mobile_monitor_run_event(app_handle, &event);
                #[cfg(not(desktop))]
                power_events::mobile::handle_mobile_run_event(app_handle, &event);
            });
        }
        Err(err) => {
            eprintln!("运行 MM3A Studio 应用失败：{err}");
            std::process::exit(1);
        }
    }
}
