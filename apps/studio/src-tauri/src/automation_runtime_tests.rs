use mm3a_protocol::FirmwareTrack;

use super::*;
use crate::error::ErrorCode;

#[test]
fn wayland_graceful_degradation_maps_compositors_and_cli_commands() {
    let gnome_wayland = DesktopEnvironmentProbe {
        os: "linux".to_owned(),
        is_mobile: false,
        is_wayland: true,
        wayland_compositor: Some("gnome".to_owned()),
    };
    let rt_gnome = AutomationRuntime::new(gnome_wayland, None, DEFAULT_FOREGROUND_DEBOUNCE_MS);
    let st_gnome = rt_gnome.state().unwrap();
    assert_eq!(
        st_gnome.status.shortcut_backend,
        ShortcutBackendMode::WaylandPortalFallback
    );
    assert_eq!(
        st_gnome.status.foreground_monitor_mode,
        ForegroundMonitorMode::WaylandLimited
    );
    assert!(st_gnome.status.is_wayland);
    assert_eq!(
        st_gnome.status.degradation_reason.as_deref(),
        Some("wayland_global_hooks_restricted")
    );
    assert!(
        st_gnome
            .status
            .recommended_cli_commands
            .iter()
            .any(|c| c.cli_command.contains("--delta +1"))
    );

    let hyprland_wayland = DesktopEnvironmentProbe {
        os: "linux".to_owned(),
        is_mobile: false,
        is_wayland: true,
        wayland_compositor: Some("hyprland".to_owned()),
    };
    let rt_hypr = AutomationRuntime::new(hyprland_wayland, None, DEFAULT_FOREGROUND_DEBOUNCE_MS);
    let st_hypr = rt_hypr.state().unwrap();
    assert_eq!(
        st_hypr.status.shortcut_backend,
        ShortcutBackendMode::WaylandPortalFallback
    );
    assert_eq!(
        st_hypr.status.foreground_monitor_mode,
        ForegroundMonitorMode::ActivePolling
    );

    let x11 = DesktopEnvironmentProbe {
        os: "linux".to_owned(),
        is_mobile: false,
        is_wayland: false,
        wayland_compositor: None,
    };
    let rt_x11 = AutomationRuntime::new(x11, None, DEFAULT_FOREGROUND_DEBOUNCE_MS);
    let st_x11 = rt_x11.state().unwrap();
    assert_eq!(
        st_x11.status.shortcut_backend,
        ShortcutBackendMode::NativeActive
    );
    assert_eq!(
        st_x11.status.foreground_monitor_mode,
        ForegroundMonitorMode::ActivePolling
    );
}

#[test]
fn validates_conflicting_enabled_hotkeys_and_parses_compositor_json() {
    let mut hotkeys = default_hotkeys();
    hotkeys[1].shortcut = hotkeys[0].shortcut.clone();
    let err = validate_hotkeys(&hotkeys).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArgs);

    // 禁用项与启用项重复时允许保存。
    hotkeys[1].enabled = false;
    assert!(validate_hotkeys(&hotkeys).is_ok());

    assert_eq!(
        parse_hyprland_activewindow_json(r#"{"class":"cs2","title":"Counter-Strike 2"}"#),
        Some("cs2".to_owned())
    );
    assert_eq!(
        parse_sway_tree_focused_app(
            r#"{"nodes":[{"focused":false,"nodes":[{"focused":true,"app_id":"mpv"}]}]}"#
        ),
        Some("mpv".to_owned())
    );
}

#[tokio::test]
async fn hotkey_actions_and_foreground_scheduler_drive_studio_state_safely() {
    let studio = StudioState::with_track(FirmwareTrack::V2Full);
    let runtime = AutomationRuntime::new(
        DesktopEnvironmentProbe {
            os: "linux".to_owned(),
            is_mobile: false,
            is_wayland: false,
            wayland_compositor: None,
        },
        None,
        300,
    );

    // 1. 快捷键相对音量步进（100 档精细模式：-5 / -1 / +1 / +5）与静音翻转
    let initial_vol = studio.snapshot().unwrap().master_volume;
    let after_up2 = runtime
        .execute_hotkey_action(&studio, HotkeyAction::VolumeStepUp2)
        .await
        .unwrap();
    assert_eq!(after_up2.master_volume, (initial_vol + 5).min(100));

    let after_down1 = runtime
        .execute_hotkey_action(&studio, HotkeyAction::VolumeStepDown1)
        .await
        .unwrap();
    assert_eq!(after_down1.master_volume, after_up2.master_volume - 1);

    // 旧版 16 档上限自动按 -2 / -1 / +1 / +2 缩放
    assert_eq!(
        HotkeyAction::VolumeStepUp2.resolve_volume_delta(16),
        Some(2)
    );
    assert_eq!(
        HotkeyAction::VolumeStepDown2.resolve_volume_delta(16),
        Some(-2)
    );
    assert_eq!(
        HotkeyAction::VolumeStepUp2.resolve_volume_delta(100),
        Some(5)
    );
    assert_eq!(
        HotkeyAction::VolumeStepDown2.resolve_volume_delta(100),
        Some(-5)
    );

    let after_mute = runtime
        .execute_hotkey_action(&studio, HotkeyAction::ToggleMute)
        .await
        .unwrap();
    assert!(after_mute.muted);

    let after_unmute = runtime
        .execute_hotkey_action(&studio, HotkeyAction::ToggleMute)
        .await
        .unwrap();
    assert!(!after_unmute.muted);

    // 2. 前台应用防抖与自动触发（0 ms 首次见到 -> 300 ms 确认触发 cs2 规则）
    let (_, snap_t0) = runtime
        .evaluate_foreground_process(&studio, "cs2.exe", None, Some(1_000))
        .await
        .unwrap();
    assert!(snap_t0.is_none());

    let (state_t1, snap_t1) = runtime
        .evaluate_foreground_process(&studio, "cs2.exe", None, Some(1_350))
        .await
        .unwrap();
    let triggered = snap_t1.expect("防抖窗口届满应自动切换至 FPS 场景");
    assert_eq!(triggered.eq_preset, EqPreset::Game);
    assert!(triggered.bt_game_mode);
    assert_eq!(
        state_t1.status.active_scene_rule_id.as_deref(),
        Some("rule-fps")
    );

    // 3. 原厂 1.2.5 下快捷键调音量与静音仍受 ADR-002 磨损防护拦截
    let stock = StudioState::with_track(FirmwareTrack::Stock125);
    let stock_err = runtime
        .execute_hotkey_action(&stock, HotkeyAction::VolumeStepUp1)
        .await
        .unwrap_err();
    assert_eq!(stock_err.code, ErrorCode::FlashProtectionBlocked);
}

#[cfg(target_os = "macos")]
#[test]
fn macos_foreground_detector_queries_nsworkspace_without_subprocess() {
    let env = DesktopEnvironmentProbe {
        os: "macos".to_owned(),
        is_mobile: false,
        is_wayland: false,
        wayland_compositor: None,
    };
    let detector = PlatformForegroundDetector::new(env);

    let direct = detect_macos_foreground();
    let via_trait = detector.detect_foreground_process();
    for candidate in [direct, via_trait].into_iter().flatten() {
        assert_ne!(candidate, "");
        assert_eq!(candidate, candidate.trim());
    }
}

#[tokio::test]
async fn idle_gate_parks_scheduler_with_zero_queries_when_no_scene_rules_enabled() {
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    struct CountingDetector {
        calls: Arc<AtomicUsize>,
    }

    impl ForegroundProcessDetector for CountingDetector {
        fn detect_foreground_process(&self) -> Option<String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Some("cs2".to_owned())
        }
    }

    let runtime = Arc::new(AutomationRuntime::new(
        DesktopEnvironmentProbe {
            os: "macos".to_owned(),
            is_mobile: false,
            is_wayland: false,
            wayland_compositor: None,
        },
        None,
        0,
    ));
    let disabled_rules: Vec<SceneRuleDto> = default_scene_rules()
        .into_iter()
        .map(|mut r| {
            r.enabled = false;
            r
        })
        .collect();
    runtime
        .sync_config_async(default_hotkeys(), disabled_rules.clone())
        .await
        .unwrap();
    assert!(!runtime.has_enabled_scene_rules());

    let calls = Arc::new(AtomicUsize::new(0));
    let detected_count = Arc::new(AtomicUsize::new(0));
    let detector: Arc<dyn ForegroundProcessDetector> = Arc::new(CountingDetector {
        calls: Arc::clone(&calls),
    });
    let detected_for_loop = Arc::clone(&detected_count);
    let rt_for_loop = Arc::clone(&runtime);
    let handle = tokio::spawn(async move {
        desktop::run_foreground_poll_loop(
            rt_for_loop,
            detector,
            Duration::from_millis(15),
            move |_proc_name| {
                let count = Arc::clone(&detected_for_loop);
                async move {
                    count.fetch_add(1, Ordering::SeqCst);
                }
            },
        )
        .await;
    });

    // 无任何已启用规则时，调度器彻底挂起，零 OS 查询。
    tokio::time::sleep(Duration::from_millis(75)).await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(detected_count.load(Ordering::SeqCst), 0);

    // 动态启用一条规则后，调度器立即被 Notify 唤醒并开始查询。
    let mut enabled_rules = disabled_rules.clone();
    enabled_rules[1].enabled = true;
    runtime
        .sync_config_async(default_hotkeys(), enabled_rules)
        .await
        .unwrap();
    assert!(runtime.has_enabled_scene_rules());

    tokio::time::timeout(Duration::from_millis(500), async {
        while detected_count.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("启用规则后空闲门控应立即唤醒调度器");
    assert!(calls.load(Ordering::SeqCst) >= 1);

    // 再次禁用全部规则后，调度器释放定时器并停止产生新查询。
    runtime
        .sync_config_async(default_hotkeys(), disabled_rules)
        .await
        .unwrap();
    assert!(!runtime.has_enabled_scene_rules());
    tokio::time::sleep(Duration::from_millis(30)).await;
    let settled_calls = calls.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(75)).await;
    assert_eq!(calls.load(Ordering::SeqCst), settled_calls);

    handle.abort();
}
