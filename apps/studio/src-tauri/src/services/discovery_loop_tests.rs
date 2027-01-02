use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mm3a_daemon::DaemonRpcBackend;

use super::*;

fn default_test_schedule(handoff_ms: u64) -> HostPollSchedule {
    HostPollSchedule {
        usb_poll_interval: Duration::from_secs(3),
        pure_ble_poll_interval: Duration::from_secs(12),
        handoff_poll_interval: Duration::from_millis(handoff_ms),
        ble_scan_backoff_schedule: DISCONNECTED_BLE_SCAN_BACKOFF_SECS.map(Duration::from_secs),
    }
}

#[tokio::test]
async fn host_connection_loop_shortens_sleep_and_skips_initial_ble_while_usb_settling() {
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let calls = Arc::new(AtomicUsize::new(0));
    let ble_calls = Arc::new(AtomicUsize::new(0));
    let settle_checks = Arc::new(AtomicUsize::new(0));
    let calls_ref = Arc::clone(&calls);
    let ble_ref = Arc::clone(&ble_calls);
    let settle_ref = Arc::clone(&settle_checks);
    let shutdown_trigger = shutdown_tx.clone();
    let handoff = HandoffSignal::new();

    let missing_daemon = DaemonRpcBackend::new(
        std::path::PathBuf::from("/tmp/mm3a-nonexistent-w125b-discovery-test.sock"),
        "mm3a-studio-test",
    );

    let schedule = default_test_schedule(HANDOFF_REATTACH_POLL_INTERVAL_MS);

    let started = Instant::now();
    run_host_connection_loop_with_handoff(
        missing_daemon,
        None,
        || false,
        || true,
        move |trigger| {
            if trigger.allow_ble_scan {
                ble_ref.fetch_add(1, Ordering::AcqRel);
            }
            let n = calls_ref.fetch_add(1, Ordering::AcqRel) + 1;
            if n >= 2 {
                let _ = shutdown_trigger.send(true);
            }
            async move { PollTransportState::Disconnected }
        },
        || false,
        move || {
            let idx = settle_ref.fetch_add(1, Ordering::AcqRel);
            if idx < 2 {
                Some(Duration::from_millis(25))
            } else {
                None
            }
        },
        schedule,
        &handoff,
        Some(shutdown_rx),
    )
    .await;
    let elapsed = started.elapsed();

    assert_eq!(
        ble_calls.load(Ordering::Acquire),
        0,
        "首轮探测发现 USB 处于避让窗口时不得立即抢跑 BLE 扫描"
    );
    assert!(calls.load(Ordering::Acquire) >= 2);
    assert!(
        elapsed < Duration::from_millis(500),
        "后台轮询必须按避让剩余时间短唤醒（远小于 3,000 ms），实际耗时：{elapsed:?}"
    );
}

#[tokio::test]
async fn host_connection_loop_handoff_reattach_and_proactive_ble_bypass_backoff() {
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let handoff = Arc::new(HandoffSignal::new());
    let non_ble_calls = Arc::new(AtomicUsize::new(0));
    let ble_calls = Arc::new(AtomicUsize::new(0));
    let non_ble_ref = Arc::clone(&non_ble_calls);
    let ble_ref = Arc::clone(&ble_calls);
    let shutdown_trigger = shutdown_tx.clone();
    let handoff_trigger = Arc::clone(&handoff);

    let missing_daemon = DaemonRpcBackend::new(
        std::path::PathBuf::from("/tmp/mm3a-nonexistent-w132b-handoff-test.sock"),
        "mm3a-studio-test",
    );

    let trigger_task = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(20)).await;
        handoff_trigger.request_reattach(120);
        handoff_trigger.schedule_proactive_ble_after(35);
    });

    let schedule = default_test_schedule(25);

    let started = Instant::now();
    run_host_connection_loop_with_handoff(
        missing_daemon,
        None,
        || false,
        || true,
        move |trigger| {
            if trigger.allow_ble_scan {
                ble_ref.fetch_add(1, Ordering::AcqRel);
            } else {
                non_ble_ref.fetch_add(1, Ordering::AcqRel);
            }
            if non_ble_ref.load(Ordering::Acquire) >= 3 && ble_ref.load(Ordering::Acquire) >= 1 {
                let _ = shutdown_trigger.send(true);
            }
            async move { PollTransportState::UsbHidActive }
        },
        // 模拟用户控制退避窗激活：普通 3 s 轮询必须让路，但切源交接快速重挂与主动 BLE 补扫必须穿透唤醒。
        || true,
        || None,
        schedule,
        &handoff,
        Some(shutdown_rx),
    )
    .await;
    let _ = trigger_task.await;
    let elapsed = started.elapsed();

    assert!(
        non_ble_calls.load(Ordering::Acquire) >= 3,
        "切源交接宽限期内应按快速重挂间隔持续复查"
    );
    assert!(
        ble_calls.load(Ordering::Acquire) >= 1,
        "桌面无 BLE 切离 USB 后预约的主动 BLE 发现必须按时触发"
    );
    assert!(
        elapsed < Duration::from_millis(800),
        "快速交接重挂与主动 BLE 扫描绝不得卡在 3 s / 9 s 慢周期，实际耗时：{elapsed:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn disconnected_ble_scan_backoff_progresses_9_18_36_60_and_resets_cleanly() {
    let t0 = tokio::time::Instant::now();
    let mut backoff = BleScanBackoff::new(t0);
    assert_eq!(backoff.current_interval(), Duration::from_secs(9));
    assert!(!backoff.take_due(t0 + Duration::from_secs(8)));

    // 9s -> 触发第 1 次并切至 18s
    let t1 = t0 + Duration::from_secs(9);
    assert!(backoff.take_due(t1));
    assert_eq!(backoff.current_interval(), Duration::from_secs(18));
    assert!(!backoff.take_due(t1 + Duration::from_secs(17)));

    // +18s -> 触发第 2 次并切至 36s
    let t2 = t1 + Duration::from_secs(18);
    assert!(backoff.take_due(t2));
    assert_eq!(backoff.current_interval(), Duration::from_secs(36));
    assert!(!backoff.take_due(t2 + Duration::from_secs(35)));

    // +36s -> 触发第 3 次并切至 60s 封顶
    let t3 = t2 + Duration::from_secs(36);
    assert!(backoff.take_due(t3));
    assert_eq!(backoff.current_interval(), Duration::from_secs(60));
    assert!(!backoff.take_due(t3 + Duration::from_secs(59)));

    // +60s -> 触发第 4 次并保持 60s 封顶
    let t4 = t3 + Duration::from_secs(60);
    assert!(backoff.take_due(t4));
    assert_eq!(backoff.current_interval(), Duration::from_secs(60));

    // 重置（手动刷新/聚焦/USB 插拔/主动交接）-> 立即归零至 9s
    backoff.reset(t4);
    assert_eq!(backoff.current_interval(), Duration::from_secs(9));
    assert!(!backoff.take_due(t4 + Duration::from_secs(8)));
    assert!(backoff.take_due(t4 + Duration::from_secs(9)));
}

async fn advance_virtual_secs(secs: u64) {
    for _ in 0..secs {
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(1)).await;
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn adaptive_poll_uses_3s_for_usb_12s_for_pure_ble_and_pauses_when_hidden_until_wake() {
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let handoff = Arc::new(HandoffSignal::new());
    let visible = Arc::new(AtomicBool::new(true));
    let mode = Arc::new(Mutex::new(PollTransportState::UsbHidActive));
    let poll_times: Arc<Mutex<Vec<(tokio::time::Instant, bool)>>> =
        Arc::new(Mutex::new(Vec::new()));

    let start = tokio::time::Instant::now();
    let mode_for_cb = Arc::clone(&mode);
    let times_for_cb = Arc::clone(&poll_times);
    let visible_for_loop = Arc::clone(&visible);
    let handoff_for_loop = Arc::clone(&handoff);
    let missing_daemon = DaemonRpcBackend::new(
        std::path::PathBuf::from("/tmp/mm3a-nonexistent-w149b-adaptive-test.sock"),
        "mm3a-studio-test",
    );

    let loop_task = tokio::spawn(async move {
        run_host_connection_loop_with_handoff(
            missing_daemon,
            None,
            || false,
            move || visible_for_loop.load(Ordering::Acquire),
            move |trigger| {
                let current_mode = *mode_for_cb
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                times_for_cb
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((tokio::time::Instant::now(), trigger.allow_ble_scan));
                async move { current_mode }
            },
            || false,
            || None,
            default_test_schedule(300),
            &handoff_for_loop,
            Some(shutdown_rx),
        )
        .await;
    });

    // 1. USB HID 在线：t=0 首轮 + t=3s + t=6s -> 共 3 次且 0 次 BLE 扫描。
    advance_virtual_secs(7).await;
    {
        let log = poll_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(log.len(), 3, "USB HID 模式应保持 3s 轮询（t=0,3,6）");
        assert!(log.iter().all(|(_, ble)| !ble));
        assert_eq!(log[1].0.duration_since(log[0].0), Duration::from_secs(3));
        assert_eq!(log[2].0.duration_since(log[1].0), Duration::from_secs(3));
    }

    // 2. 切换至纯 BLE（窗口可见）：在 t=9s 触发后切至 12s 周期（下一次在 t=21s）。
    *mode
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = PollTransportState::PureBleOnly;
    advance_virtual_secs(15).await;
    {
        let log = poll_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let offsets: Vec<Duration> = log.iter().map(|(t, _)| t.duration_since(start)).collect();
        assert_eq!(log.len(), 5, "纯 BLE 应放宽至 12s 轮询，实际：{offsets:?}");
        assert_eq!(log[4].0.duration_since(log[3].0), Duration::from_secs(12));
        assert!(log.iter().all(|(_, ble)| !ble));
    }

    // 3. 隐藏全部 Studio 窗口：纯 BLE 后台轮询必须完全暂停（前进 60s 仍 0 次新轮询）。
    visible.store(false, Ordering::Release);
    handoff.notify_visibility_changed();
    tokio::task::yield_now().await;
    let count_before_hide = poll_times
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .len();
    advance_virtual_secs(60).await;
    assert_eq!(
        poll_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len(),
        count_before_hide,
        "全窗隐藏期间纯 BLE 后台轮询必须完全暂停（0 次 GATT 轮询）"
    );

    // 4. 恢复前景：必须立刻唤醒执行一次新鲜轮询，无需等待 12s。
    let wake_t = tokio::time::Instant::now();
    visible.store(true, Ordering::Release);
    handoff.request_foreground_resume();
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_millis(10)).await;
    tokio::task::yield_now().await;
    {
        let log = poll_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(log.len(), count_before_hide + 1);
        assert!(log[count_before_hide].0.duration_since(wake_t) < Duration::from_secs(1));
    }

    let _ = shutdown_tx.send(true);
    let _ = loop_task.await;
}

#[tokio::test(start_paused = true)]
async fn disconnected_loop_backs_off_ble_scans_and_resets_on_manual_refresh_and_usb_unplug() {
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let handoff = Arc::new(HandoffSignal::new());
    let mode = Arc::new(Mutex::new(PollTransportState::Disconnected));
    let ble_scan_times: Arc<Mutex<Vec<tokio::time::Instant>>> = Arc::new(Mutex::new(Vec::new()));

    let start = tokio::time::Instant::now();
    let mode_for_cb = Arc::clone(&mode);
    let scans_for_cb = Arc::clone(&ble_scan_times);
    let handoff_for_loop = Arc::clone(&handoff);

    let missing_daemon = DaemonRpcBackend::new(
        std::path::PathBuf::from("/tmp/mm3a-nonexistent-w149b-backoff-test.sock"),
        "mm3a-studio-test",
    );
    let schedule = HostPollSchedule {
        usb_poll_interval: Duration::from_secs(3),
        pure_ble_poll_interval: Duration::from_secs(12),
        handoff_poll_interval: Duration::from_millis(300),
        ble_scan_backoff_schedule: DISCONNECTED_BLE_SCAN_BACKOFF_SECS.map(Duration::from_secs),
    };

    let loop_task = tokio::spawn(async move {
        run_host_connection_loop_with_handoff(
            missing_daemon,
            None,
            || false,
            || true,
            move |trigger| {
                let current_mode = *mode_for_cb
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if trigger.allow_ble_scan {
                    scans_for_cb
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(tokio::time::Instant::now());
                }
                async move { current_mode }
            },
            || false,
            || None,
            schedule,
            &handoff_for_loop,
            Some(shutdown_rx),
        )
        .await;
    });

    // t=0 首轮补扫 + t=9s (+9) + t=27s (+18) + t=63s (+36) + t=123s (+60)
    advance_virtual_secs(125).await;
    {
        let scans = ble_scan_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let offsets: Vec<u64> = scans
            .iter()
            .map(|t| t.duration_since(start).as_secs())
            .collect();
        assert_eq!(
            offsets,
            vec![0, 9, 27, 63, 123],
            "断连主动 BLE 扫描必须严格按 9s->18s->36s->60s 指数退避，实际偏移：{offsets:?}"
        );
    }

    // 手动刷新触发退避归零：9s 后即再次扫描（t=125 + 9 = 134s），而非等待 60s（t=183s）。
    handoff.request_ble_scan_backoff_reset();
    advance_virtual_secs(10).await;
    {
        let scans = ble_scan_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(
            scans.len(),
            6,
            "手动刷新重置退避后应在 9s 内触发下一次主动 BLE 扫描"
        );
        assert_eq!(scans[5].duration_since(start).as_secs(), 134);
    }

    // 模拟 USB 插入再拔出：插拔过渡必须重置退避至 9s。
    *mode
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = PollTransportState::UsbHidActive;
    advance_virtual_secs(4).await; // USB 接入探测
    *mode
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = PollTransportState::Disconnected;
    advance_virtual_secs(13).await; // 3s 发现拔出 + 9s 退避重置触发扫描
    {
        let scans = ble_scan_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(
            scans.len(),
            7,
            "USB 拔出后必须重置退避并在 9s 后触发新一轮 BLE 发现"
        );
    }

    let _ = shutdown_tx.send(true);
    let _ = loop_task.await;
}

#[test]
fn med04_handoff_signal_take_expiry_check_due_preserves_newer_reattach_deadline() {
    let signal = HandoffSignal::new();
    // 预约极短到期检查并等待其到期。
    signal.schedule_expiry_check_after(1);
    std::thread::sleep(Duration::from_millis(5));
    assert!(signal.take_expiry_check_due());
    assert!(!signal.take_expiry_check_due());

    // 若在到期后重新请求 3_500 ms 切源快速重挂，立即调用 `take_expiry_check_due()` 绝不能误清重挂窗口。
    signal.request_reattach(3_500);
    assert!(signal.is_reattach_active());
    assert!(
        !signal.take_expiry_check_due(),
        "MED-04 回归：未到期的最新重挂窗口绝不能被 take_expiry_check_due 误清"
    );
    assert!(signal.is_reattach_active());
}

#[cfg(unix)]
async fn spawn_discovery_test_daemon(
    endpoint: &std::path::Path,
) -> (
    mm3a_daemon::DaemonRpcBackend,
    tokio::sync::watch::Sender<bool>,
    tokio::task::JoinHandle<Result<(), mm3a_daemon::DaemonError>>,
) {
    use mm3a_core::{ControllerTiming, Mm3aController};
    use mm3a_daemon::{DaemonConfig, DaemonRpcBackend, DaemonRuntime, DaemonServer};
    use mm3a_protocol::{FirmwareTrack, InputSource};
    use mm3a_transport::InMemoryMockTransport;

    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    mock.set_input_source_for_test(InputSource::Usb);
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let _ = ctrl.probe_capabilities().await.unwrap();
    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: endpoint.to_path_buf(),
            ..DaemonConfig::default()
        },
        ctrl,
    ));
    let (srv_shutdown_tx, srv_shutdown_rx) = tokio::sync::watch::channel(false);
    let server = DaemonServer::new(runtime);
    let server_task = tokio::spawn(async move { server.serve_until(srv_shutdown_rx).await });

    let backend = DaemonRpcBackend::new(endpoint, "mm3a-discovery-test");
    let mut ping_ok = false;
    for _ in 0..80 {
        if backend.ping().await.is_ok() {
            ping_ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    assert!(ping_ok, "test daemon failed to start");
    (backend, srv_shutdown_tx, server_task)
}

#[cfg(unix)]
#[tokio::test]
async fn high01_high02_daemon_event_session_never_busy_spins_and_preserves_frames() {
    use mm3a_daemon::EventTopic;
    use std::sync::atomic::AtomicBool;

    let endpoint =
        std::path::PathBuf::from(format!("/tmp/mm3a-r08b-dl-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&endpoint);
    let (backend, srv_shutdown_tx, server_task) = spawn_discovery_test_daemon(&endpoint).await;

    let mut client = backend.connect_client().await.unwrap();
    client
        .subscribe(&[
            EventTopic::DeviceSnapshotUpdated,
            EventTopic::DeviceConnectionChanged,
        ])
        .await
        .unwrap();

    let handoff = Arc::new(HandoffSignal::new());
    handoff.schedule_proactive_ble_after(10);
    let ota_active = Arc::new(AtomicBool::new(true));
    handoff.schedule_expiry_check_after(10);

    let refresh_count = Arc::new(AtomicUsize::new(0));
    let (session_shutdown_tx, mut session_shutdown_rx) = tokio::sync::watch::channel(false);
    let handoff_for_session = Arc::clone(&handoff);
    let ota_for_session = Arc::clone(&ota_active);
    let refresh_for_session = Arc::clone(&refresh_count);
    let session_task = tokio::spawn(async move {
        let mut on_refresh = move |_trigger: HostRefreshTrigger| {
            let cnt = Arc::clone(&refresh_for_session);
            async move {
                cnt.fetch_add(1, Ordering::AcqRel);
                PollTransportState::UsbHidActive
            }
        };
        run_daemon_event_session(
            client,
            &|| ota_for_session.load(Ordering::Acquire),
            &|| true,
            &mut on_refresh,
            &handoff_for_session,
            Duration::from_millis(20),
            Some(&mut session_shutdown_rx),
        )
        .await
    });

    tokio::time::sleep(Duration::from_millis(60)).await;
    assert_eq!(
        handoff.next_wake_delay(Duration::from_millis(20)),
        None,
        "HIGH-01 回归：守护进程会话到期后必须无条件消费 proactive_ble 与 OTA 期间 expiry_check，绝不能陷入 0 ms 忙旋"
    );

    ota_active.store(false, Ordering::Release);
    for step in 15_u8..20_u8 {
        handoff.notify_visibility_changed();
        backend
            .set_master_volume(step, Some(false), None)
            .await
            .unwrap();
        handoff.notify_visibility_changed();
    }
    for _ in 0..40 {
        if refresh_count.load(Ordering::Acquire) >= 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(refresh_count.load(Ordering::Acquire) >= 1);
    assert!(!session_task.is_finished());

    let _ = session_shutdown_tx.send(true);
    let stopped_by_shutdown = tokio::time::timeout(Duration::from_secs(2), session_task)
        .await
        .expect("daemon event session must exit promptly on shutdown")
        .unwrap();
    assert!(stopped_by_shutdown);

    let _ = srv_shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_file(&endpoint);
}

#[tokio::test(start_paused = true)]
async fn cold_boot_hidden_preserves_first_probe_until_visible() {
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let handoff = Arc::new(HandoffSignal::new());
    let visible = Arc::new(AtomicBool::new(false));
    let events: Arc<Mutex<Vec<(Duration, HostRefreshTrigger)>>> = Arc::new(Mutex::new(Vec::new()));

    let start = tokio::time::Instant::now();
    let visible_for_loop = Arc::clone(&visible);
    let events_for_cb = Arc::clone(&events);
    let handoff_for_loop = Arc::clone(&handoff);
    let missing_daemon = DaemonRpcBackend::new(
        std::path::PathBuf::from("/tmp/mm3a-nonexistent-w170c-coldboot-test.sock"),
        "mm3a-studio-test",
    );

    let loop_task = tokio::spawn(async move {
        run_host_connection_loop_with_handoff(
            missing_daemon,
            None,
            || false,
            move || visible_for_loop.load(Ordering::Acquire),
            move |trigger| {
                events_for_cb
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((tokio::time::Instant::now().duration_since(start), trigger));
                async move { PollTransportState::Disconnected }
            },
            || false,
            || None,
            default_test_schedule(300),
            &handoff_for_loop,
            Some(shutdown_rx),
        )
        .await;
    });

    // t=0 窗口尚隐藏：仅执行快速 USB 探测（bypass_usb_settle=true, skip_daemon_probe=true），
    // 不做主动 BLE 扫描，也不永久消耗 `first_offline_probe`。
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_millis(50)).await;
    tokio::task::yield_now().await;
    {
        let log = events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(log.len(), 1);
        assert!(!log[0].1.allow_ble_scan);
        assert!(log[0].1.bypass_usb_settle);
        assert!(log[0].1.skip_daemon_probe);
    }

    // t=100ms 窗口完成显现并触发 foreground_resume：必须在 0 ms 内立即触发主动 BLE 扫描（绝不推迟到 +9s）。
    tokio::time::advance(Duration::from_millis(50)).await;
    let resume_at = tokio::time::Instant::now().duration_since(start);
    visible.store(true, Ordering::Release);
    handoff.request_foreground_resume();
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_millis(20)).await;
    tokio::task::yield_now().await;
    {
        let log = events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let first_ble = log
            .iter()
            .find(|(_, trig)| trig.allow_ble_scan)
            .expect("冷启动恢复前景后必须立即触发主动 BLE 扫描");
        assert!(
            first_ble.0.saturating_sub(resume_at) < Duration::from_secs(1),
            "恢复前景后必须 0 ms 立即扫 BLE，实际延迟：{:?}",
            first_ble.0.saturating_sub(resume_at)
        );
        assert!(first_ble.1.bypass_usb_settle);
        assert!(first_ble.1.skip_daemon_probe);
    }

    let _ = shutdown_tx.send(true);
    let _ = loop_task.await;
}

#[tokio::test(start_paused = true)]
async fn foreground_resume_while_disconnected_triggers_immediate_ble_scan_not_9s_backoff() {
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let handoff = Arc::new(HandoffSignal::new());
    let visible = Arc::new(AtomicBool::new(true));
    let events: Arc<Mutex<Vec<(Duration, HostRefreshTrigger)>>> = Arc::new(Mutex::new(Vec::new()));

    let start = tokio::time::Instant::now();
    let visible_for_loop = Arc::clone(&visible);
    let events_for_cb = Arc::clone(&events);
    let handoff_for_loop = Arc::clone(&handoff);
    let missing_daemon = DaemonRpcBackend::new(
        std::path::PathBuf::from("/tmp/mm3a-nonexistent-w170c-fg-resume-test.sock"),
        "mm3a-studio-test",
    );

    let loop_task = tokio::spawn(async move {
        run_host_connection_loop_with_handoff(
            missing_daemon,
            None,
            || false,
            move || visible_for_loop.load(Ordering::Acquire),
            move |trigger| {
                events_for_cb
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((tokio::time::Instant::now().duration_since(start), trigger));
                async move { PollTransportState::Disconnected }
            },
            || false,
            || None,
            default_test_schedule(300),
            &handoff_for_loop,
            Some(shutdown_rx),
        )
        .await;
    });

    // 首轮冷启完成后隐藏窗口，2 秒后再切回前台：此时退避尚未到 9 s，但前景恢复必须 0 ms 立即扫 BLE！
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_millis(20)).await;
    tokio::task::yield_now().await;
    visible.store(false, Ordering::Release);
    handoff.notify_visibility_changed();
    advance_virtual_secs(2).await;

    let count_before = events
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .len();
    let resume_at = tokio::time::Instant::now().duration_since(start);
    visible.store(true, Ordering::Release);
    handoff.request_foreground_resume();
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_millis(20)).await;
    tokio::task::yield_now().await;
    {
        let log = events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let immediate_ble = log[count_before..]
            .iter()
            .find(|(_, trig)| trig.allow_ble_scan)
            .expect("离线态前景恢复必须 0 ms 立即触发 BLE 扫描而非推迟到 +9s");
        assert!(immediate_ble.0.saturating_sub(resume_at) < Duration::from_secs(1));
        assert!(immediate_ble.1.bypass_usb_settle);
        assert!(immediate_ble.1.skip_daemon_probe);
    }

    let _ = shutdown_tx.send(true);
    let _ = loop_task.await;
}
