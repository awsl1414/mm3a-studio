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
        move |allow_ble_scan| {
            if allow_ble_scan {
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
        move |allow_ble_scan| {
            if allow_ble_scan {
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
            move |allow_ble_scan| {
                let current_mode = *mode_for_cb
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                times_for_cb
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((tokio::time::Instant::now(), allow_ble_scan));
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
            move |allow_ble_scan| {
                let current_mode = *mode_for_cb
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if allow_ble_scan {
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
