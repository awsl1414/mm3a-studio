use std::sync::atomic::AtomicUsize;

use mm3a_core::{ControllerTiming, CoreError, PreGainWritePurpose};
use mm3a_protocol::FirmwareTrack;
use mm3a_transport::InMemoryMockTransport;

use super::*;

#[tokio::test]
async fn five_consecutive_sleep_wake_cycles_enforce_settle_and_monotonic_fence() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        ControllerTiming::fast_for_tests(),
    ));
    let caps = ctrl.probe_capabilities().await.unwrap();
    assert_eq!(caps.track, FirmwareTrack::V2Full);

    let default_coord = PowerLifecycleCoordinator::with_default_settle(
        Some(Arc::clone(&ctrl)),
        "test_default_backend",
    );
    assert_eq!(
        default_coord.status().wake_settle_ms,
        DEFAULT_WAKE_SETTLE_MS
    );
    assert_eq!(DEFAULT_WAKE_SETTLE_MS, 1_000);

    let coord = Arc::new(PowerLifecycleCoordinator::new(
        Some(Arc::clone(&ctrl)),
        Duration::from_millis(40),
        "test_backend",
    ));
    let recovered_callbacks = Arc::new(AtomicUsize::new(0));
    let mut prev_gen = ctrl.session_generation().0;

    for cycle in 1..=5_u64 {
        let gen_before_sleep = ctrl.session_generation();

        let sleep_status = coord.handle_sleep(PowerEventSource::InjectedTest);
        assert!(sleep_status.is_suspended);
        assert!(!coord.is_fence_active());
        assert_eq!(sleep_status.sleep_count, cycle);
        assert!(matches!(
            ctrl.set_pre_gain_db(-1.0, PreGainWritePurpose::PeqHeadroom)
                .await,
            Err(CoreError::StaleGeneration { .. })
        ));

        let dup_sleep = coord.handle_sleep(PowerEventSource::InjectedTest);
        assert_eq!(dup_sleep.sleep_count, cycle);

        let coord_clone = Arc::clone(&coord);
        let ctrl_clone = Arc::clone(&ctrl);
        let cb_counter = Arc::clone(&recovered_callbacks);
        let wake_task = tokio::spawn(async move {
            coord_clone
                .handle_wake_async(
                    PowerEventSource::InjectedTest,
                    true,
                    |_new_gen| async move {
                        let probed = ctrl_clone.probe_capabilities().await.unwrap();
                        assert_eq!(probed.track, FirmwareTrack::V2Full);
                        cb_counter.fetch_add(1, Ordering::SeqCst);
                    },
                )
                .await
        });

        tokio::time::sleep(Duration::from_millis(12)).await;
        assert!(
            !coord.is_fence_active(),
            "cycle {cycle}: 唤醒稳定窗口未届满前不得提前激活围栏"
        );

        let outcome = wake_task.await.unwrap();
        match outcome {
            WakeRecoveryOutcome::Recovered {
                generation,
                auto_reconnected,
            } => {
                assert!(auto_reconnected);
                assert!(
                    generation > prev_gen,
                    "cycle {cycle}: generation 必须严格单调递增 ({generation} <= {prev_gen})"
                );
                prev_gen = generation;
            }
            WakeRecoveryOutcome::CancelledBySubsequentSleep => {
                panic!("cycle {cycle}: 正常唤醒不应被取消");
            }
        }

        assert!(coord.is_fence_active());
        assert_eq!(coord.status().wake_count, cycle);
        ctrl.set_pre_gain_db(
            -f32::from(u8::try_from(cycle).unwrap()),
            PreGainWritePurpose::PeqHeadroom,
        )
        .await
        .unwrap();
        assert!(matches!(
            ctrl.set_pre_gain_db_with_generation(
                gen_before_sleep,
                -0.5,
                PreGainWritePurpose::PeqHeadroom
            )
            .await,
            Err(CoreError::StaleGeneration { .. })
        ));
    }

    let final_status = coord.status();
    assert_eq!(final_status.sleep_count, 5);
    assert_eq!(final_status.wake_count, 5);
    assert!(!final_status.is_suspended);
    assert_eq!(recovered_callbacks.load(Ordering::SeqCst), 5);
}

#[tokio::test]
async fn default_1000ms_wake_settle_holds_fence_inactive_until_elapsed() {
    let coord = Arc::new(PowerLifecycleCoordinator::with_default_settle(
        None,
        "test_1000ms",
    ));
    assert!(coord.is_fence_active());
    let before = Instant::now();
    coord.handle_sleep(PowerEventSource::InjectedTest);
    assert!(!coord.is_fence_active());

    let coord_clone = Arc::clone(&coord);
    let handle = tokio::spawn(async move {
        coord_clone
            .handle_wake_async(PowerEventSource::InjectedTest, false, |_| async {})
            .await
    });

    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(!coord.is_fence_active());

    let outcome = handle.await.unwrap();
    assert!(matches!(
        outcome,
        WakeRecoveryOutcome::Recovered {
            auto_reconnected: false,
            ..
        }
    ));
    assert!(before.elapsed() >= Duration::from_millis(950));
    assert!(coord.is_fence_active());
}

#[tokio::test]
async fn sleep_arriving_during_wake_settle_cancels_stale_recovery() {
    let coord = Arc::new(PowerLifecycleCoordinator::new(
        None,
        Duration::from_millis(80),
        "test_backend",
    ));
    coord.handle_sleep(PowerEventSource::InjectedTest);

    let coord_clone = Arc::clone(&coord);
    let wake_task = tokio::spawn(async move {
        coord_clone
            .handle_wake_async(PowerEventSource::InjectedTest, true, |_| async {
                panic!("被后续休眠中断的唤醒绝不应触发恢复回调");
            })
            .await
    });

    tokio::time::sleep(Duration::from_millis(20)).await;
    coord.handle_sleep(PowerEventSource::InjectedTest);

    let outcome = wake_task.await.unwrap();
    assert_eq!(outcome, WakeRecoveryOutcome::CancelledBySubsequentSleep);
    assert!(!coord.is_fence_active());
    assert_eq!(coord.status().wake_count, 0);
}

#[test]
fn os_power_line_parsers_and_wall_clock_jump_detector_work() {
    assert_eq!(
        parse_linux_login1_line(
            "/org/freedesktop/login1: org.freedesktop.login1.Manager.PrepareForSleep (true,)"
        ),
        Some(PowerEvent {
            kind: PowerEventKind::WillSleep,
            source: PowerEventSource::LinuxLogindDbus,
        })
    );
    assert_eq!(
        parse_linux_login1_line(
            "/org/freedesktop/login1: org.freedesktop.login1.Manager.PrepareForSleep (false,)"
        ),
        Some(PowerEvent {
            kind: PowerEventKind::DidWake,
            source: PowerEventSource::LinuxLogindDbus,
        })
    );

    let mut parser = LinuxDbusLineParser::default();
    assert_eq!(
        parser.feed_line(
            "signal time=1.0 sender=:1.2 -> destination=(null) interface=org.freedesktop.login1.Manager; member=PrepareForSleep"
        ),
        None
    );
    assert_eq!(
        parser.feed_line("   boolean true"),
        Some(PowerEvent {
            kind: PowerEventKind::WillSleep,
            source: PowerEventSource::LinuxLogindDbus,
        })
    );

    assert_eq!(
        parse_windows_power_line("SUSPEND"),
        Some(PowerEvent {
            kind: PowerEventKind::WillSleep,
            source: PowerEventSource::WindowsPowerEvents,
        })
    );
    assert_eq!(
        parse_windows_power_line("RESUME"),
        Some(PowerEvent {
            kind: PowerEventKind::DidWake,
            source: PowerEventSource::WindowsPowerEvents,
        })
    );

    let mono_t0 = Instant::now();
    let mono_t1 = mono_t0 + Duration::from_secs(2);
    let wall_t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let wall_t1_normal = wall_t0 + Duration::from_secs(2);
    let wall_t1_sleep = wall_t0 + Duration::from_secs(60);

    assert!(!detect_wall_clock_sleep_jump(
        mono_t0,
        mono_t1,
        wall_t0,
        wall_t1_normal,
        Duration::from_secs(15)
    ));
    assert!(detect_wall_clock_sleep_jump(
        mono_t0,
        mono_t1,
        wall_t0,
        wall_t1_sleep,
        Duration::from_secs(15)
    ));
}

#[cfg(target_os = "macos")]
#[test]
fn macos_nsworkspace_power_mapping_and_observer_lifecycle_are_clean() {
    assert_eq!(platform_power_backend_name(), "macos_nsworkspace+wallclock");
    assert_eq!(
        map_macos_workspace_power_event(mm3a_macos_glass::MacOsPowerEvent::WillSleep),
        PowerEvent {
            kind: PowerEventKind::WillSleep,
            source: PowerEventSource::MacOsWorkspace,
        }
    );
    assert_eq!(
        map_macos_workspace_power_event(mm3a_macos_glass::MacOsPowerEvent::DidWake),
        PowerEvent {
            kind: PowerEventKind::DidWake,
            source: PowerEventSource::MacOsWorkspace,
        }
    );

    let observer = mm3a_macos_glass::register_power_observer(|_| {});
    assert!(observer.is_active());
    observer.stop();
    assert!(!observer.is_active());
    observer.stop();
}

#[cfg(all(unix, desktop))]
#[test]
fn managed_child_process_kills_and_reaps_child_on_stop_without_orphan_leak() {
    use std::process::{Command, Stdio};

    let managed = desktop::ManagedChildProcess::default();
    let child = Command::new("/bin/sleep")
        .arg("30")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn /bin/sleep for orphan-guard regression");
    let pid = child.id();
    managed.install(child);
    assert!(managed.is_tracking_child());

    let started = Instant::now();
    managed.kill_and_wait();
    assert!(!managed.is_tracking_child());
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "kill_and_wait 必须在秒级内终止并回收子进程"
    );

    let alive = Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("check child pid liveness");
    assert!(
        !alive.success(),
        "托管子进程 pid={pid} 在 kill_and_wait 后不得继续存活"
    );
}
