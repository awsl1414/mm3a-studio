#![allow(unused_imports)]
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mm3a_core::{
    AmbientEffectIntensity, AmbientVisualEffect, CoreError, NotificationCategoryPreferences,
    NotificationPreferences, OtaError, StudioLocale, StudioTheme,
};
use mm3a_fot::FotError;
use mm3a_protocol::{
    DebugRingLog, DeviceCapabilities, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig,
    LedMode, PeqBand, ProtocolError, SleepConfig,
};
use serde::{Deserialize, Serialize};

use super::fixtures::*;
use super::harness::*;
use crate::dto::{
    AiStatusDto, CommunityRegionDto, CommunityRegisterResultDto, DebugRamSnapshotDto,
    DebugRingEventDto, MaintenanceReportDto, NotificationCategoryDto, NotificationPermissionDto,
    NotificationSkipReasonDto, PlatformCapabilities, PlatformFormFactor,
    SendSystemNotificationRequest,
};
use crate::error::{CommandError, ErrorCode};
use crate::notifications::{
    DEVICE_CONNECTION_COOLDOWN_MS, NotificationRuntimeState, TRAY_MINIMIZE_HINT_DEDUPE_KEY,
    evaluate_dispatch_gate,
};
use crate::prefs_store::FilePreferenceStore;
use crate::state::{
    StorageMaintenanceState, StudioSnapshotDto, StudioState, VisualPreferencesDto,
    default_peq_bands, require_daemon_rpc_bool, require_daemon_rpc_u8, require_daemon_rpc_u16,
    volume_step_to_db,
};
use crate::switch_policy::{SwitchPolicyEntry, switch_policy_table_for_track};
#[cfg(desktop)]
use crate::tray::{
    CloseOrQuitDecision, POPOVER_BLUR_DEBOUNCE, POPOVER_BLUR_DEBOUNCE_WAYLAND, POPOVER_WINDOW_SIZE,
    PopoverAction, PopoverToggleTracker, decide_close_or_quit, popover_blur_debounce, tray_strings,
};

#[cfg(target_os = "linux")]
#[test]
fn linux_xdg_autostart_writes_and_cleans_desktop_entry_atomically() {
    use crate::autostart::{
        AUTOSTART_DESKTOP_FILE_NAME, escape_desktop_exec_path, sync_linux_autostart_in_dir,
    };

    let tmp_dir = unique_temp_dir("linux-xdg-autostart");
    let autostart_dir = tmp_dir.join("autostart");
    let exec_path = std::path::PathBuf::from("/opt/MM3A Studio/mm3a-studio");

    assert_eq!(
        escape_desktop_exec_path(&exec_path),
        "\"/opt/MM3A Studio/mm3a-studio\""
    );

    // 开启：原子创建目录并写入标准 .desktop 文件，不残留临时文件。
    let desktop_path = sync_linux_autostart_in_dir(&autostart_dir, true, &exec_path).unwrap();
    assert_eq!(
        desktop_path,
        autostart_dir.join(AUTOSTART_DESKTOP_FILE_NAME)
    );
    assert!(desktop_path.is_file());
    let content = std::fs::read_to_string(&desktop_path).unwrap();
    assert!(content.contains("[Desktop Entry]"));
    assert!(content.contains("Type=Application"));
    assert!(content.contains("Name=MM3A Studio"));
    assert!(content.contains("Exec=\"/opt/MM3A Studio/mm3a-studio\""));
    assert!(content.contains("X-GNOME-Autostart-enabled=true"));

    let entries: Vec<_> = std::fs::read_dir(&autostart_dir)
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(entries.len(), 1, "原子写入后目录内不应残留临时文件");

    // 关闭：安全移除 .desktop 文件，重复关闭保持幂等。
    let _ = sync_linux_autostart_in_dir(&autostart_dir, false, &exec_path).unwrap();
    assert!(!desktop_path.exists());
    assert!(sync_linux_autostart_in_dir(&autostart_dir, false, &exec_path).is_ok());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn automation_config_store_persists_atomically_across_restarts() {
    use mm3a_storage::{StorageEngine, StoragePaths};

    use crate::automation_runtime::{
        AUTOMATION_KV_KEY, AutomationRuntime, DEFAULT_FOREGROUND_DEBOUNCE_MS,
        DesktopEnvironmentProbe,
    };

    let tmp_dir = unique_temp_dir("automation-config-store");
    let paths = StoragePaths::under_root(&tmp_dir);
    let env = DesktopEnvironmentProbe {
        os: "linux".to_owned(),
        is_mobile: false,
        is_wayland: true,
        wayland_compositor: Some("gnome".to_owned()),
    };

    {
        let storage = Arc::new(StorageEngine::open(paths.clone()).unwrap());
        let rt1 = AutomationRuntime::new(
            env.clone(),
            Some(Arc::clone(&storage)),
            DEFAULT_FOREGROUND_DEBOUNCE_MS,
        );
        let mut state1 = rt1.state().unwrap();
        state1.hotkeys[0].enabled = false;
        state1.scene_rules[2].enabled = true;
        rt1.sync_config(state1.hotkeys.clone(), state1.scene_rules.clone())
            .unwrap();
        assert!(storage.get_kv(AUTOMATION_KV_KEY).unwrap().is_some());
    }

    // 模拟重启重新打开 SQLite 库，自动化配置从 L2 app_kv_state 完整恢复
    let storage2 = Arc::new(StorageEngine::open(paths).unwrap());
    let rt2 = AutomationRuntime::new(env, Some(storage2), DEFAULT_FOREGROUND_DEBOUNCE_MS);
    let state2 = rt2.state().unwrap();
    assert!(!state2.hotkeys[0].enabled);
    assert!(state2.scene_rules[2].enabled);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn notification_gate_enforces_prefs_and_natural_day_dedupe() {
    let runtime = NotificationRuntimeState::default();
    let t0 = Instant::now();
    let default_prefs = NotificationPreferences::default();

    let greeting_req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::CareGreetings,
        title: "深夜伴听".to_owned(),
        body: "凌晨时段注意保护听力".to_owned(),
        dedupe_key: Some("2026-12-30:late-night".to_owned()),
        cooldown_ms: None,
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &default_prefs,
            &runtime,
            &greeting_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Ok(())
    );

    // 同日自然日去重命中时必须拦截，防止重开或刷新重复推送。
    let shown_today = NotificationPreferences {
        last_greeting_notice_key: Some("2026-12-30:late-night".to_owned()),
        ..NotificationPreferences::default()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &shown_today,
            &runtime,
            &greeting_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Err(NotificationSkipReasonDto::AlreadyShownToday)
    );

    // 跨自然日新键应重新放行。
    let next_day_req = SendSystemNotificationRequest {
        dedupe_key: Some("2026-12-31:late-night".to_owned()),
        ..greeting_req.clone()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &shown_today,
            &runtime,
            &next_day_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Ok(())
    );

    // 总开关关闭或分类关闭时拦截普通通知。
    let disabled_prefs = NotificationPreferences {
        enabled: false,
        ..NotificationPreferences::default()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &disabled_prefs,
            &runtime,
            &greeting_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Err(NotificationSkipReasonDto::DisabledByUser)
    );

    let category_off = NotificationPreferences {
        categories: NotificationCategoryPreferences {
            care_greetings: false,
            ..NotificationCategoryPreferences::default()
        },
        ..NotificationPreferences::default()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &category_off,
            &runtime,
            &greeting_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Err(NotificationSkipReasonDto::CategoryDisabled)
    );

    // 首次最小化到托盘提示终身仅一次。
    let tray_req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::TrayHints,
        title: "已最小化到托盘".to_owned(),
        body: "应用在托盘后台运行".to_owned(),
        dedupe_key: Some(TRAY_MINIMIZE_HINT_DEDUPE_KEY.to_owned()),
        cooldown_ms: None,
    };
    let tray_shown = NotificationPreferences {
        tray_minimize_hint_shown: true,
        ..NotificationPreferences::default()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &tray_shown,
            &runtime,
            &tray_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Err(NotificationSkipReasonDto::AlreadyShownToday)
    );
}

#[test]
fn notification_gate_enforces_cooldown_and_permissions() {
    let runtime = NotificationRuntimeState::default();
    let t0 = Instant::now();
    let default_prefs = NotificationPreferences::default();
    let disabled_prefs = NotificationPreferences {
        enabled: false,
        ..NotificationPreferences::default()
    };

    // 设备连断 10 秒冷却账本拦截与过期放行。
    let conn_req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::DeviceEvents,
        title: "MM3A 已连接".to_owned(),
        body: "已连接".to_owned(),
        dedupe_key: Some("device-connection-edge".to_owned()),
        cooldown_ms: Some(DEVICE_CONNECTION_COOLDOWN_MS),
    };
    runtime.record_cooldown("device-connection-edge", t0);
    assert_eq!(
        evaluate_dispatch_gate(
            &default_prefs,
            &runtime,
            &conn_req,
            NotificationPermissionDto::Granted,
            t0 + Duration::from_secs(5),
        ),
        Err(NotificationSkipReasonDto::CooldownSuppressed)
    );
    assert_eq!(
        evaluate_dispatch_gate(
            &default_prefs,
            &runtime,
            &conn_req,
            NotificationPermissionDto::Granted,
            t0 + Duration::from_secs(11),
        ),
        Ok(())
    );

    // 权限拒绝与不支持平台必须显式返回对应跳过原因，严禁静默伪装发送成功。
    let test_req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::Test,
        title: "Test".to_owned(),
        body: "Body".to_owned(),
        dedupe_key: None,
        cooldown_ms: None,
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &disabled_prefs,
            &runtime,
            &test_req,
            NotificationPermissionDto::Denied,
            t0,
        ),
        Err(NotificationSkipReasonDto::PermissionDenied)
    );
    assert_eq!(
        evaluate_dispatch_gate(
            &disabled_prefs,
            &runtime,
            &test_req,
            NotificationPermissionDto::Unsupported,
            t0,
        ),
        Err(NotificationSkipReasonDto::Unsupported)
    );
}

#[tokio::test]
async fn notification_runtime_tracks_connection_and_ota_edges_and_persists_once() {
    let runtime = NotificationRuntimeState::default();
    // 首次快照仅建立基线，不触发启动连断风暴。
    assert_eq!(runtime.observe_connection_edge(false), None);
    assert_eq!(runtime.observe_connection_edge(false), None);
    assert_eq!(runtime.observe_connection_edge(true), Some(true));
    assert_eq!(runtime.observe_connection_edge(true), None);
    assert_eq!(runtime.observe_connection_edge(false), Some(false));

    assert_eq!(
        runtime.observe_ota_phase_edge("idle").as_deref(),
        Some("idle")
    );
    assert_eq!(runtime.observe_ota_phase_edge("idle"), None);
    assert_eq!(
        runtime.observe_ota_phase_edge("completed").as_deref(),
        Some("completed")
    );
    assert_eq!(runtime.observe_ota_phase_edge("completed"), None);

    // 持久化幂等校验：首次落盘递增 revision，重复调用不写盘。
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let first_tray = state.mark_tray_minimize_hint_shown().await.unwrap();
    assert!(first_tray.is_some());
    assert!(state.notification_preferences().tray_minimize_hint_shown);
    let second_tray = state.mark_tray_minimize_hint_shown().await.unwrap();
    assert!(second_tray.is_none());

    let first_greeting = state
        .record_greeting_notice_key_async("2026-12-30:late-night")
        .await
        .unwrap();
    assert!(first_greeting.is_some());
    assert_eq!(
        state
            .notification_preferences()
            .last_greeting_notice_key
            .as_deref(),
        Some("2026-12-30:late-night")
    );
    let second_greeting = state
        .record_greeting_notice_key_async("2026-12-30:late-night")
        .await
        .unwrap();
    assert!(second_greeting.is_none());
}

#[test]
fn hotkey_recommended_cli_delta_tracks_live_master_volume_max() {
    use crate::automation_runtime::{
        AutomationRuntime, DEFAULT_FOREGROUND_DEBOUNCE_MS, DesktopEnvironmentProbe, HotkeyAction,
    };

    let env = DesktopEnvironmentProbe {
        os: "linux".to_owned(),
        is_mobile: false,
        is_wayland: true,
        wayland_compositor: Some("gnome".to_owned()),
    };
    let runtime = AutomationRuntime::new(env, None, DEFAULT_FOREGROUND_DEBOUNCE_MS);

    assert_eq!(
        HotkeyAction::VolumeStepDown2.recommended_cli_command(100),
        "mm3a-cli device set-volume --delta -5"
    );
    assert_eq!(
        HotkeyAction::VolumeStepUp2.recommended_cli_command(100),
        "mm3a-cli device set-volume --delta +5"
    );
    assert_eq!(
        HotkeyAction::VolumeStepDown2.recommended_cli_command(16),
        "mm3a-cli device set-volume --delta -2"
    );
    assert_eq!(
        HotkeyAction::VolumeStepUp2.recommended_cli_command(16),
        "mm3a-cli device set-volume --delta +2"
    );

    let state_fine = runtime.state().unwrap();
    assert!(
        state_fine
            .status
            .recommended_cli_commands
            .iter()
            .any(|c| c.action_key == HotkeyAction::VolumeStepUp2
                && c.cli_command == "mm3a-cli device set-volume --delta +5")
    );
    assert!(
        state_fine
            .status
            .recommended_cli_commands
            .iter()
            .any(|c| c.action_key == HotkeyAction::VolumeStepDown2
                && c.cli_command == "mm3a-cli device set-volume --delta -5")
    );

    runtime.sync_master_volume_max(16);
    let state_legacy = runtime.state().unwrap();
    assert!(
        state_legacy
            .status
            .recommended_cli_commands
            .iter()
            .any(|c| c.action_key == HotkeyAction::VolumeStepUp2
                && c.cli_command == "mm3a-cli device set-volume --delta +2")
    );
    assert!(
        state_legacy
            .status
            .recommended_cli_commands
            .iter()
            .any(|c| c.action_key == HotkeyAction::VolumeStepDown2
                && c.cli_command == "mm3a-cli device set-volume --delta -2")
    );
}

#[tokio::test]
async fn hotkey_volume_step_honors_persisted_unmute_on_up() {
    use mm3a_storage::{KvNamespace, StorageEngine, StoragePaths, now_unix_ms};

    use crate::automation_runtime::{
        AutomationRuntime, CONSOLE_VOLUME_UNMUTE_ON_UP_KV_KEY, DEFAULT_FOREGROUND_DEBOUNCE_MS,
        DesktopEnvironmentProbe, HotkeyAction,
    };

    let tmp_dir = unique_temp_dir("automation-unmute-on-up");
    let storage = Arc::new(StorageEngine::open(StoragePaths::under_root(&tmp_dir)).unwrap());
    let runtime = AutomationRuntime::new(
        DesktopEnvironmentProbe {
            os: "linux".to_owned(),
            is_mobile: false,
            is_wayland: false,
            wayland_compositor: None,
        },
        Some(Arc::clone(&storage)),
        DEFAULT_FOREGROUND_DEBOUNCE_MS,
    );

    let studio = StudioState::with_track(FirmwareTrack::V2Full);
    let muted = studio.toggle_mute_async().await.unwrap();
    assert!(muted.muted);
    let vol_before = muted.master_volume;

    storage
        .set_kv(
            CONSOLE_VOLUME_UNMUTE_ON_UP_KV_KEY,
            KvNamespace::Console,
            &serde_json::json!(false),
            now_unix_ms(),
        )
        .unwrap();
    let after_keep_mute = runtime
        .execute_hotkey_action(&studio, HotkeyAction::VolumeStepUp2)
        .await
        .unwrap();
    assert_eq!(after_keep_mute.master_volume, (vol_before + 5).min(100));
    assert!(
        after_keep_mute.muted,
        "volumeUnmuteOnUp=false 时快捷键上调音量不应擅自取消静音"
    );

    storage
        .set_kv(
            CONSOLE_VOLUME_UNMUTE_ON_UP_KV_KEY,
            KvNamespace::Console,
            &serde_json::json!(true),
            now_unix_ms(),
        )
        .unwrap();
    let after_unmute = runtime
        .execute_hotkey_action(&studio, HotkeyAction::VolumeStepUp1)
        .await
        .unwrap();
    assert_eq!(
        after_unmute.master_volume,
        (after_keep_mute.master_volume + 1).min(100)
    );
    assert!(!after_unmute.muted);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
