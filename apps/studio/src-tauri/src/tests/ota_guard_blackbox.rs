//! W152-FIX-R08B 跨功能黑盒回归测试套件（独立于 `tests/ota.rs`）。
//!
//! 覆盖全部已确认的 Critical / High / Medium 真实缺陷回归：
//! - CRIT-01: `RunEvent::ExitRequested` OTA 退出硬拦截门禁
//! - CRIT-02 / MED-29: `open_app_update_url` Windows 命令注入载荷阻断 & `per_page=50`
//! - CRIT-03: `HoldingPostCommit` 5 秒保连期间取消 IPC Future 绝不击穿 OTA 锁或永久冻结 `post_commit_hold`
//! - HIGH-03: iOS `MobileMonitorGate` 零丢唤醒并发竞态与 `resume_epoch` 时序
//! - HIGH-04 / HIGH-13 / HIGH-14 / MED-25: 桌面 Daemon 活跃态错误对账、双链切源降级、控制器断连防僵尸态
//! - HIGH-11 / MED-11 / FG-11: OTA 活动期阻断全量 22 个硬件控制 / Debug / Preflight 入口且零非 OTA 帧泄漏
//! - HIGH-12 / MED-22: `InputSwitchCoalescer` Leader 取消保留最新目标 & 跨批次结果隔离
//! - MED-01 / MED-03 / MED-05 / MED-12 / MED-13 / MED-23 / MED-24 / MED-27 / MED-30 / LOW-06

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
use mm3a_protocol::{EqPreset, FirmwareTrack, InputSource, LedConfig, LedMode, SleepConfig};
use mm3a_storage::{KvNamespace, StorageEngine, StoragePaths};
use mm3a_transport::InMemoryMockTransport;
use tokio::sync::Notify;

use super::fixtures::build_synthetic_stock_fot_for_tests;
use super::harness::{error_reason, unique_temp_dir};
use crate::ai::AiRuntimeState;
use crate::automation_runtime::{AutomationRuntime, DesktopEnvironmentProbe, default_scene_rules};
use crate::autostart::{escape_desktop_exec_path, sync_linux_autostart_in_dir};
use crate::bridge::inspect_fot_file_command;
use crate::commands::validate_frontend_kv_write;
use crate::dto::{OtaTargetProfile, PlatformCapabilities, StartBleOtaRequest};
use crate::error::{CommandError, ErrorCode};
use crate::services::device::InputSwitchCoalescer;
use crate::services::mobile_discovery::MobileMonitorGate;
use crate::snapshot::{SnapshotNotifier, StudioSnapshotDto, StudioState};
use crate::updater::{
    GITHUB_RELEASES_API_URL, open_app_update_url_blocking, validate_browser_open_update_url,
};
use mm3a_community::KeyringBackend;

#[cfg(desktop)]
#[test]
fn crit01_exit_requested_ota_guard_blocks_user_quit_in_all_active_phases() {
    let state = StudioState::default();
    assert!(!crate::tray::should_prevent_exit_requested(
        state.is_ota_active(),
        None
    ));

    for active_phase in ["handshaking", "streaming", "post_commit_hold"] {
        state.set_ota_phase_for_test(active_phase);
        assert!(
            crate::tray::should_prevent_exit_requested(state.is_ota_active(), None),
            "OTA 阶段 `{active_phase}` 下用户 Cmd+Q / ExitRequested(code=None) 必须被拦截"
        );
        assert!(
            !crate::tray::should_prevent_exit_requested(state.is_ota_active(), Some(0)),
            "显式程序退出码 code=Some(0) 不应误判为普通用户退出"
        );
    }

    for terminal_phase in ["idle", "completed", "failed", "preview_simulated"] {
        state.set_ota_phase_for_test(terminal_phase);
        assert!(
            !crate::tray::should_prevent_exit_requested(state.is_ota_active(), None),
            "OTA 终态/空闲态 `{terminal_phase}` 下必须放行正常退出"
        );
    }
}

#[test]
fn crit02_open_app_update_url_rejects_windows_command_injection_and_med29_per_page() {
    assert!(
        GITHUB_RELEASES_API_URL.contains("per_page=50"),
        "MED-29：GitHub Releases 列表应拉取 >= 50 条以防连续 RC 挤出最新稳定版"
    );

    let injection_payloads = [
        "https://github.com/awsl1414/mm3a-studio/releases?a=1&calc.exe",
        "https://github.com/awsl1414/mm3a-studio/releases|whoami",
        "https://github.com/awsl1414/mm3a-studio/releases^&calc",
        "https://github.com/awsl1414/mm3a-studio/releases/%COMSPEC%",
        "https://github.com/awsl1414/mm3a-studio/releases!evil!",
        "https://github.com/awsl1414/mm3a-studio/releases;id",
        "https://github.com/awsl1414/mm3a-studio/releases$(id)",
        "https://github.com/awsl1414/mm3a-studio/releases`id`",
        "https://github.com/awsl1414/mm3a-studio/releases\n--evil",
        "https://github.com/awsl1414/mm3a-studio/releases\"&calc",
        "https://github.com/awsl1414/mm3a-studio/releases,calc.exe",
        "https://objects.githubusercontent.com/untrusted-bucket/evil.exe",
        "https://release-assets.githubusercontent.com/other/asset?a=1&calc.exe",
    ];

    for payload in injection_payloads {
        let err = validate_browser_open_update_url(payload).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidArgs, "必须拒绝载荷 `{payload}`");
        assert_eq!(error_reason(&err), Some("app_update_url_rejected"));

        // `open_app_update_url_blocking` 必须在调用任何 OS 启动器之前直接报错返回。
        let open_err = open_app_update_url_blocking(payload).unwrap_err();
        assert_eq!(open_err.code, ErrorCode::InvalidArgs);
        assert_eq!(error_reason(&open_err), Some("app_update_url_rejected"));
    }

    // 合法官方 Release 页面与 APK 直链仍须通过校验。
    assert!(
        validate_browser_open_update_url("https://github.com/awsl1414/mm3a-studio/releases")
            .is_ok()
    );
    assert!(
        validate_browser_open_update_url(
            "https://github.com/awsl1414/mm3a-studio/releases/download/v1.0.0/MM3A-Studio-v1.0.0-arm64-v8a.apk"
        )
        .is_ok()
    );
    assert!(
        validate_browser_open_update_url(
            "https://objects.githubusercontent.com/github-production-release-asset-2e65be/12345"
        )
        .is_ok()
    );
}

#[tokio::test(start_paused = true)]
async fn crit03_ota_cancellation_during_holding_post_commit_preserves_lock_and_completes() {
    let tmp_dir = unique_temp_dir("crit03-ota-hold-cancel");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("valid-stock.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    let mock_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    mock_ble.set_input_source_for_test(InputSource::Bluetooth);
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(mock_ble.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let state = Arc::new(StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        tmp_dir.join("out"),
    ));
    state.set_peq_bands_hydrated(true);

    let entered_hold = Arc::new(Notify::new());
    let reached_terminal = Arc::new(Notify::new());
    let entered_flag = Arc::new(AtomicBool::new(false));
    let terminal_flag = Arc::new(AtomicBool::new(false));
    let (e_cb, t_cb, e_f, t_f) = (
        Arc::clone(&entered_hold),
        Arc::clone(&reached_terminal),
        Arc::clone(&entered_flag),
        Arc::clone(&terminal_flag),
    );
    let notifier: SnapshotNotifier = Arc::new(move |snap| {
        if snap.ota.phase == "post_commit_hold" && !e_f.swap(true, Ordering::AcqRel) {
            e_cb.notify_one();
        }
        if matches!(snap.ota.phase.as_str(), "completed" | "failed")
            && !t_f.swap(true, Ordering::AcqRel)
        {
            t_cb.notify_one();
        }
    });

    let req = StartBleOtaRequest {
        fot_path: fot_path.display().to_string(),
        target_profile: OtaTargetProfile::Stock125,
        safety_checklist: vec![true; 5],
    };

    // 模拟 WebView 重载/取消：一进入 `post_commit_hold` 立即 drop 掉 IPC Future。
    {
        let ota_fut = state.start_ble_ff15_ota_with_notifier(&req, Some(notifier));
        tokio::pin!(ota_fut);
        tokio::select! {
            _ = &mut ota_fut => panic!("OTA 不应在尚未收到 post_commit_hold 信号前提前结束"),
            () = entered_hold.notified() => {}
        }
    }

    assert!(state.is_ota_active());
    assert_eq!(state.ota_status().phase, "post_commit_hold");
    assert_eq!(
        state
            .set_master_volume_async(40, false)
            .await
            .unwrap_err()
            .code,
        ErrorCode::OtaInProgressBlocked
    );
    assert_eq!(
        state.get_debug_agent_armed_async().await.unwrap_err().code,
        ErrorCode::OtaInProgressBlocked
    );
    assert_eq!(
        state
            .run_ota_preflight(&req.fot_path)
            .await
            .unwrap_err()
            .code,
        ErrorCode::OtaInProgressBlocked
    );

    if !terminal_flag.load(Ordering::Acquire) {
        tokio::time::timeout(Duration::from_secs(15), reached_terminal.notified())
            .await
            .expect("CRIT-03 回归：后台 OTA 必须在保连结束后推进至终态");
    }
    for _ in 0..10 {
        if !state.is_ota_active() {
            break;
        }
        tokio::time::advance(Duration::from_millis(10)).await;
        tokio::task::yield_now().await;
    }

    assert_eq!(state.ota_status().phase, "completed");
    assert!(!state.is_ota_active());
    assert!(!state.is_peq_bands_hydrated());
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

fn assert_all_blocked(cases: &[(&str, ErrorCode)]) {
    for &(name, code) in cases {
        assert_eq!(
            code,
            ErrorCode::OtaInProgressBlocked,
            "接口 `{name}` 在 OTA 活动期必须硬拦截返回 OTA_IN_PROGRESS_BLOCKED"
        );
    }
}

async fn collect_ota_blocked_audio_and_system(
    state: &StudioState,
) -> Vec<(&'static str, ErrorCode)> {
    vec![
        (
            "set_input_source",
            state
                .set_input_source_async(InputSource::Usb)
                .await
                .unwrap_err()
                .code,
        ),
        (
            "set_master_volume",
            state
                .set_master_volume_async(50, false)
                .await
                .unwrap_err()
                .code,
        ),
        (
            "step_master_volume",
            state
                .step_master_volume_async(2, true)
                .await
                .unwrap_err()
                .code,
        ),
        (
            "set_mute",
            state.set_mute_async(true).await.unwrap_err().code,
        ),
        (
            "toggle_mute",
            state.toggle_mute_async().await.unwrap_err().code,
        ),
        (
            "set_lr_balance",
            state.set_lr_balance_async(1.5).await.unwrap_err().code,
        ),
        (
            "set_mono_downmix",
            state.set_mono_downmix_async(true).await.unwrap_err().code,
        ),
        (
            "set_lr_reverse",
            state.set_lr_reverse_async(true).await.unwrap_err().code,
        ),
        (
            "set_auto_sleep",
            state
                .set_auto_sleep_async(SleepConfig {
                    auto_sleep_enabled: true,
                    timeout_sec: 1_200,
                    off_timer_enabled: false,
                    off_timer_minutes: 0,
                })
                .await
                .unwrap_err()
                .code,
        ),
        (
            "set_off_timer",
            state.set_off_timer_async(true, 30).await.unwrap_err().code,
        ),
        (
            "set_led_state",
            state
                .set_led_state_async(LedConfig::from_mode(
                    LedMode::Stock,
                    80,
                    [255, 128, 64],
                    false,
                ))
                .await
                .unwrap_err()
                .code,
        ),
    ]
}

async fn collect_ota_blocked_bt_and_debug(
    state: &StudioState,
    fot_path: &str,
) -> Vec<(&'static str, ErrorCode)> {
    vec![
        (
            "set_boot_default_input",
            state
                .set_boot_default_input_async(Some(InputSource::Usb))
                .await
                .unwrap_err()
                .code,
        ),
        (
            "set_usb_keepalive",
            state
                .set_usb_keepalive_async(true, false)
                .await
                .unwrap_err()
                .code,
        ),
        (
            "set_prompt_tone_muted",
            state
                .set_prompt_tone_muted_async(true)
                .await
                .unwrap_err()
                .code,
        ),
        (
            "set_ldac_enabled",
            state.set_ldac_enabled_async(true).await.unwrap_err().code,
        ),
        (
            "set_bt_game_mode",
            state.set_bt_game_mode_async(true).await.unwrap_err().code,
        ),
        (
            "set_multipoint_labs",
            state
                .set_multipoint_labs_async(true, true, true)
                .await
                .unwrap_err()
                .code,
        ),
        (
            "set_eq_preset",
            state
                .set_eq_preset_async(EqPreset::Cinema)
                .await
                .unwrap_err()
                .code,
        ),
        (
            "bt_enter_pairing",
            state.bt_enter_pairing_async().await.unwrap_err().code,
        ),
        (
            "bt_clear_pdl",
            state.bt_clear_pdl_async().await.unwrap_err().code,
        ),
        (
            "clear_bt_pair_and_power_off",
            state
                .clear_bt_pair_and_power_off_async(true)
                .await
                .unwrap_err()
                .code,
        ),
        (
            "get_debug_agent_armed",
            state.get_debug_agent_armed_async().await.unwrap_err().code,
        ),
        (
            "run_ota_preflight",
            state.run_ota_preflight(fot_path).await.unwrap_err().code,
        ),
    ]
}

#[tokio::test]
async fn high11_med11_fg11_ota_active_blocks_all_23_control_debug_and_preflight_apis() {
    let tmp_dir = unique_temp_dir("ota-blocks-all-23");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    mock.set_input_source_for_test(InputSource::Bluetooth);
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        tmp_dir.join("out"),
    );
    state.refresh_snapshot_async().await.unwrap();

    let hid_before = mock.hid_tx_log().len();
    let gaia_before = mock.gaia_tx_log().len();
    let _ota_guard = state.try_acquire_ota_guard().unwrap();
    state.set_ota_phase_for_test("streaming");

    let audio_sys = collect_ota_blocked_audio_and_system(&state).await;
    let bt_dbg = collect_ota_blocked_bt_and_debug(&state, &fot_path.display().to_string()).await;
    assert_all_blocked(&audio_sys);
    assert_all_blocked(&bt_dbg);

    assert_eq!(mock.hid_tx_log().len(), hid_before);
    assert_eq!(mock.gaia_tx_log().len(), gaia_before);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn high03_mobile_monitor_gate_zero_lost_wakeup_and_epoch_ordering() {
    let gate = Arc::new(MobileMonitorGate::new());

    // 1. 并发压力回归：500 轮后台挂起与前台唤醒高速交错，验证 enable() 后零丢唤醒死锁。
    for iter in 0..500_u32 {
        gate.set_backgrounded(true);
        let gate_w = Arc::clone(&gate);
        let waiter = tokio::spawn(async move {
            gate_w.wait_until_foreground().await;
        });
        let gate_r = Arc::clone(&gate);
        let resumer = tokio::spawn(async move {
            if iter % 2 == 0 {
                tokio::task::yield_now().await;
            }
            gate_r.set_backgrounded(false);
        });
        tokio::time::timeout(Duration::from_secs(2), async {
            waiter.await.unwrap();
            resumer.await.unwrap();
        })
        .await
        .unwrap_or_else(|_| panic!("HIGH-03 回归：第 {iter} 轮发生 MobileMonitorGate 丢唤醒死锁"));
    }

    // 2. 若在扫描/刷新期间已发生前后台切换并回前台，进入 sleep_or_foreground_resume_since 必须立即返回 true 零 12s 延迟。
    let epoch_before = gate.resume_epoch();
    gate.set_backgrounded(true);
    gate.set_backgrounded(false);
    let started = std::time::Instant::now();
    let resumed = gate
        .sleep_or_foreground_resume_since(Duration::from_secs(30), epoch_before)
        .await;
    assert!(resumed);
    assert!(started.elapsed() < Duration::from_millis(200));

    // 3. 在未发生新前台恢复且超时窗口极短时，正常返回 false，且 epoch 未被误增。
    let epoch_stable = gate.resume_epoch();
    let resumed_timeout = gate
        .sleep_or_foreground_resume_since(Duration::from_millis(10), epoch_stable)
        .await;
    assert!(!resumed_timeout);
    assert_eq!(gate.resume_epoch(), epoch_stable);
}

fn sample_snap_for_source(target: InputSource) -> StudioSnapshotDto {
    let mut snap =
        StudioSnapshotDto::for_track(FirmwareTrack::V2Full, PlatformCapabilities::current());
    snap.input_source = target;
    snap
}

#[tokio::test]
async fn high12_input_switch_coalescer_leader_cancel_preserves_latest_target() {
    let coalescer = Arc::new(InputSwitchCoalescer::new());
    let executed = Arc::new(Mutex::new(Vec::<InputSource>::new()));
    let aux_started = Arc::new(Notify::new());
    let release_usb = Arc::new(Notify::new());
    let block_aux_once = Arc::new(AtomicBool::new(true));

    let (c_a, ex_a, rel_usb, aux_sig, block_aux_a) = (
        Arc::clone(&coalescer),
        Arc::clone(&executed),
        Arc::clone(&release_usb),
        Arc::clone(&aux_started),
        Arc::clone(&block_aux_once),
    );
    let leader_a = tokio::spawn(async move {
        c_a.run(
            InputSource::Usb,
            move |target| {
                let (ex, rel, sig, block) = (
                    Arc::clone(&ex_a),
                    Arc::clone(&rel_usb),
                    Arc::clone(&aux_sig),
                    Arc::clone(&block_aux_a),
                );
                async move {
                    ex.lock().unwrap().push(target);
                    if target == InputSource::Usb {
                        rel.notified().await;
                    } else if target == InputSource::Aux && block.swap(false, Ordering::AcqRel) {
                        sig.notify_one();
                        std::future::pending::<()>().await;
                    }
                    Ok(sample_snap_for_source(target))
                }
            },
            |_| async {},
        )
        .await
    });

    for _ in 0..50 {
        if !executed.lock().unwrap().is_empty() {
            break;
        }
        tokio::task::yield_now().await;
    }

    let (c_b, ex_b) = (Arc::clone(&coalescer), Arc::clone(&executed));
    let waiter_b = tokio::spawn(async move {
        c_b.run(
            InputSource::Bluetooth,
            move |target| {
                let ex = Arc::clone(&ex_b);
                async move {
                    ex.lock().unwrap().push(target);
                    Ok(sample_snap_for_source(target))
                }
            },
            |_| async {},
        )
        .await
    });
    tokio::task::yield_now().await;

    let (c_c, ex_c) = (Arc::clone(&coalescer), Arc::clone(&executed));
    let waiter_c = tokio::spawn(async move {
        c_c.run(
            InputSource::Aux,
            move |target| {
                let ex = Arc::clone(&ex_c);
                async move {
                    ex.lock().unwrap().push(target);
                    Ok(sample_snap_for_source(target))
                }
            },
            |_| async {},
        )
        .await
    });
    tokio::task::yield_now().await;

    release_usb.notify_one();
    aux_started.notified().await;
    leader_a.abort();
    let _ = leader_a.await;

    assert_eq!(
        waiter_b.await.unwrap().unwrap().input_source,
        InputSource::Aux
    );
    assert_eq!(
        waiter_c.await.unwrap().unwrap().input_source,
        InputSource::Aux
    );
    let seq = executed.lock().unwrap().clone();
    assert!(!seq.contains(&InputSource::Bluetooth));
    assert_eq!(seq.last().copied(), Some(InputSource::Aux));
}

#[tokio::test]
async fn med22_input_switch_coalescer_isolates_batch_results() {
    let coalescer = Arc::new(InputSwitchCoalescer::new());
    let batch1_gate = Arc::new(Notify::new());
    let b1_started = Arc::new(Notify::new());
    let (c1, g1, s1) = (
        Arc::clone(&coalescer),
        Arc::clone(&batch1_gate),
        Arc::clone(&b1_started),
    );
    let b1_leader = tokio::spawn(async move {
        c1.run(
            InputSource::Optical,
            move |target| {
                let (g, s) = (Arc::clone(&g1), Arc::clone(&s1));
                async move {
                    if target == InputSource::Optical {
                        s.notify_one();
                        g.notified().await;
                    }
                    Ok(sample_snap_for_source(target))
                }
            },
            |_| async {},
        )
        .await
    });
    b1_started.notified().await;

    let c1_waiter = Arc::clone(&coalescer);
    let b1_waiter = tokio::spawn(async move {
        c1_waiter
            .run(
                InputSource::Coax,
                |target| async move { Ok(sample_snap_for_source(target)) },
                |_| async {},
            )
            .await
    });
    tokio::task::yield_now().await;

    batch1_gate.notify_one();
    assert_eq!(
        b1_leader.await.unwrap().unwrap().input_source,
        InputSource::Coax
    );

    let b2_err = coalescer
        .run(
            InputSource::Usb,
            |_| async { Err(CommandError::ota_in_progress_blocked("set_input_source")) },
            |_| async {},
        )
        .await
        .unwrap_err();
    assert_eq!(b2_err.code, ErrorCode::OtaInProgressBlocked);

    let b1_waiter_res = b1_waiter
        .await
        .unwrap()
        .expect("MED-22 回归：Batch 1 等待者绝不能被 Batch 2 错误覆盖");
    assert_eq!(b1_waiter_res.input_source, InputSource::Coax);
}

#[cfg(all(unix, desktop))]
#[tokio::test]
async fn high04_high14_desktop_daemon_reconciliation_and_dual_link_switch() {
    use super::harness::spawn_test_daemon_uds;

    let tmp_dir = unique_temp_dir("h04-14");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let endpoint =
        std::path::PathBuf::from(format!("/tmp/mm3a-r08b-h04-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&endpoint);

    // 1. 纯 BLE 守护进程 + 空进程内 Controller（精确复刻桌面生产环境：controller=Some && daemon=Some）。
    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    ble_mock.set_input_source_for_test(InputSource::Bluetooth);
    let daemon_ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble_mock.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let (daemon_backend, shutdown_tx, server_task) =
        spawn_test_daemon_uds(endpoint.clone(), Arc::clone(&daemon_ctrl)).await;

    let empty_in_process_ctrl = Arc::new(Mm3aController::with_timing(
        None,
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(empty_in_process_ctrl),
        Some(daemon_backend),
        tmp_dir.join("out"),
    );

    let snap = state.refresh_snapshot_async().await.unwrap();
    assert!(snap.connected);
    assert_eq!(snap.transport_mode, "ble_gaia");
    assert!(state.is_daemon_reachable());

    // HIGH-04: 单次 ble_timeout 必须路由到守护进程 3-strike 分支而非空 Controller，绝不踢掉在线 BLE！
    let ble_timeout_err = CommandError::transport_io(
        "ble timeout",
        Some(serde_json::json!({ "reason": "ble_timeout", "channel": "ble" })),
    );
    assert!(
        state
            .reconcile_after_control_error(&ble_timeout_err)
            .await
            .is_none(),
        "HIGH-04 回归：单次 ble_timeout 绝不能因误走空 Controller 分支而立刻把守护进程纯 BLE 踢离线"
    );
    assert!(state.snapshot().unwrap().connected);

    // HIGH-04: 纯 BLE 下触发 hid_not_connected 也不得误把在线 BLE 踢离线。
    let hid_missing_err = CommandError::device_not_found(
        "hid not connected",
        Some(serde_json::json!({ "reason": "hid_not_connected" })),
    );
    assert!(
        state
            .reconcile_after_control_error(&hid_missing_err)
            .await
            .is_none()
    );
    assert!(state.snapshot().unwrap().connected);

    // HIGH-14: 双链路切离 USB 时，守护进程分支必须即时将快照降级为 `ble_gaia` 与 `can_control_off_timer = false`。
    let hid_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    hid_mock.set_input_source_for_test(InputSource::Usb);
    daemon_ctrl.attach_hid(hid_mock.clone()).await;
    ble_mock.set_input_source_for_test(InputSource::Usb);
    let dual_snap = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(dual_snap.transport_mode, "usb_hid+ble_gaia");
    assert!(dual_snap.can_control_off_timer);

    let after_switch = state
        .set_input_source_async(InputSource::Bluetooth)
        .await
        .unwrap();
    assert_eq!(after_switch.input_source, InputSource::Bluetooth);
    assert_eq!(
        after_switch.transport_mode, "ble_gaia",
        "HIGH-14 回归：守护进程双链切离 USB 后必须立刻降级为 ble_gaia，不可永久滞留 usb_hid+ble_gaia"
    );
    assert!(!after_switch.can_control_off_timer);

    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_file(&endpoint);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

struct ProbeCountingKeyring {
    probes: Arc<AtomicUsize>,
}

impl KeyringBackend for ProbeCountingKeyring {
    fn name(&self) -> &'static str {
        "counting-test"
    }
    fn is_available(&self) -> bool {
        self.probes.fetch_add(1, Ordering::AcqRel);
        false
    }
    fn get_secret(
        &self,
        _: &str,
        _: &str,
    ) -> Result<Option<String>, mm3a_community::CommunityError> {
        Ok(None)
    }
    fn set_secret(&self, _: &str, _: &str, _: &str) -> Result<(), mm3a_community::CommunityError> {
        Err(mm3a_community::CommunityError::CredentialStore {
            operation: "set_secret",
            message: "unavailable".to_owned(),
        })
    }
    fn delete_secret(&self, _: &str, _: &str) -> Result<(), mm3a_community::CommunityError> {
        Ok(())
    }
}

#[tokio::test]
async fn med01_med03_med05_med12_med30_security_and_ai_regressions() {
    let tmp_dir = unique_temp_dir("med-sec-ai");
    std::fs::create_dir_all(&tmp_dir).unwrap();

    // 1. MED-01: 超大文件与目录在 read_bounded_fot_bytes 阶段立即拦截（零全量读入）。
    assert_eq!(
        inspect_fot_file_command(&tmp_dir.display().to_string())
            .unwrap_err()
            .code,
        ErrorCode::FotValidationFailed
    );
    let huge_path = tmp_dir.join("huge.fot");
    std::fs::File::create(&huge_path)
        .unwrap()
        .set_len(3 * 1024 * 1024)
        .unwrap();
    let huge_err = inspect_fot_file_command(&huge_path.display().to_string()).unwrap_err();
    assert_eq!(huge_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&huge_err), Some("invalid_size"));

    // 2. MED-03: Linux .desktop 拒绝换行注入，并正确执行两遍转义。
    let autostart_dir = tmp_dir.join("autostart");
    assert!(
        sync_linux_autostart_in_dir(
            &autostart_dir,
            true,
            Path::new("/opt/mm3a\nExec=/bin/sh -c evil")
        )
        .is_err()
    );
    let escaped = escape_desktop_exec_path(Path::new(r#"/opt/MM3A "$HOME"/mm3a"#));
    assert!(escaped.starts_with('"') && escaped.ends_with('"'));
    assert!(escaped.contains(r#"\\""#) && escaped.contains(r"\\$"));

    // 3. MED-05 & MED-12: 冷启动懒构造零 Keyring IPC；持久化失败回滚内存配置。
    let storage =
        Arc::new(StorageEngine::open(StoragePaths::under_root(tmp_dir.join("storage"))).unwrap());
    let probes = Arc::new(AtomicUsize::new(0));
    let blocked_secret_dir = tmp_dir.join("secret-is-a-dir");
    std::fs::create_dir_all(&blocked_secret_dir).unwrap();
    let ai_state = AiRuntimeState::new_lazy_with_keyring(
        Arc::clone(&storage),
        Arc::new(ProbeCountingKeyring {
            probes: Arc::clone(&probes),
        }),
        Some(blocked_secret_dir),
    );
    assert_eq!(probes.load(Ordering::Acquire), 0);
    let before_profiles = ai_state.status_async().await.profiles.len();
    let save_err = ai_state
        .upsert_profile_async(mm3a_ai::UpsertAiProfileRequest {
            id: Some("rollback-test".to_owned()),
            name: "Rollback Test".to_owned(),
            provider_kind: mm3a_ai::AiProviderKind::OpenAiResponses,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4.1-mini".to_owned(),
            available_models: vec!["gpt-4.1-mini".to_owned()],
            timeout_ms: mm3a_ai::DEFAULT_AI_TIMEOUT_MS,
            api_key: Some("sk-test-rollback-canary-123456".to_owned()),
            clear_api_key: false,
            set_active: true,
        })
        .await;
    assert!(save_err.is_err());
    assert_eq!(ai_state.status().profiles.len(), before_profiles);

    // 4. MED-30: `storage_set_kv_entry` 硬拦截 Rust 托管的 AI 与自动化保留键。
    assert_eq!(
        validate_frontend_kv_write(KvNamespace::Ai, "ai.providers_config")
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgs
    );
    assert_eq!(
        validate_frontend_kv_write(KvNamespace::Desktop, "desktop.automation_config")
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgs
    );
    assert!(validate_frontend_kv_write(KvNamespace::Console, "ui.sidebar_collapsed").is_ok());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn med13_med23_med24_med27_hardware_and_automation_regressions() {
    let tmp_dir = unique_temp_dir("med-hw-auto");
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    mock.set_input_source_for_test(InputSource::Usb);
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        tmp_dir.join("out"),
    );
    state.refresh_snapshot_async().await.unwrap();

    // MED-13: 旧版 8 段 `v2-full` 快照不被覆写成 18 段。
    let mut hw = ctrl.read_device_snapshot("2.0.0-full").await.unwrap();
    hw.max_peq_bands = Some(8);
    let mut snap_dto = StudioSnapshotDto::disconnected(PlatformCapabilities::current());
    snap_dto.apply_hardware_snapshot(&hw, None, "usb_hid", true);
    assert_eq!(snap_dto.capabilities.max_peq_bands, 8);

    // MED-23: 切换 USB 保活时读取硬件实时 `boot_default_source`，不因本地空缓存擦除 NVRAM。
    ctrl.set_boot_config(
        Some(InputSource::Optical),
        mm3a_protocol::V2_FLAG_BOOT_SOURCE_OVERRIDE,
        mm3a_protocol::V2_FLAG_BOOT_SOURCE_OVERRIDE,
    )
    .await
    .unwrap();
    let _ = state.mutate(|s| {
        s.boot_config.boot_default_source = None;
        Ok(())
    });
    let after_ka = state.set_usb_keepalive_async(true, true).await.unwrap();
    assert_eq!(
        after_ka.boot_config.boot_default_source,
        Some(InputSource::Optical)
    );

    // MED-24: `clear_bt_pair_and_power_off_async` 卸载句柄并重置 PEQ 水合标记。
    state.set_peq_bands_hydrated(true);
    let off = state.clear_bt_pair_and_power_off_async(true).await.unwrap();
    assert!(!off.connected && off.transport_mode == "powered_off");
    assert_eq!(ctrl.transport_status().await, (false, false));
    assert!(!state.is_peq_bands_hydrated());

    // MED-27: 音箱离线时场景规则全部写入失败回滚引擎激活状态。
    let offline_state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        tmp_dir.join("offline"),
    );
    let auto_rt = AutomationRuntime::new(DesktopEnvironmentProbe::detect_current(), None, 0);
    let _ = auto_rt.sync_config(vec![], default_scene_rules());
    let (dto_fail, snap_fail) = auto_rt
        .evaluate_foreground_process(&offline_state, "reaper", None, Some(1_000))
        .await
        .unwrap();
    assert!(snap_fail.is_none());
    assert_eq!(dto_fail.status.active_scene_rule_id, None);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[cfg(feature = "dev-debug")]
#[test]
fn low06_dev_debug_redacts_api_key_variants_and_credentials() {
    let payload = serde_json::json!({
        "apiKey": "sk-secret-1",
        "api_key": "sk-secret-2",
        "x-api-key": "sk-secret-3",
        "credential": "cred-secret-4",
        "safeField": "visible"
    });
    let redacted = crate::dev_debug::sanitize_trace_value(payload);
    assert_eq!(redacted["apiKey"], "[REDACTED]");
    assert_eq!(redacted["api_key"], "[REDACTED]");
    assert_eq!(redacted["x-api-key"], "[REDACTED]");
    assert_eq!(redacted["credential"], "[REDACTED]");
    assert_eq!(redacted["safeField"], "visible");
}
