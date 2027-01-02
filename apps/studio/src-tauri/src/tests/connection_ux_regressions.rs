//! 冷启动竞争修复、手动重试清理、瞬态超时防抖与连接阶段投影回归测试。

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use mm3a_community::InMemoryCredentialStore;
use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
use mm3a_protocol::FirmwareTrack;
use mm3a_protocol::constants::HID_REPORT_LEN;
use mm3a_transport::{
    BoxFuture, HidTransport, InMemoryMockTransport, PhysicalDeviceIdentity, TransportError,
};

use crate::bridge::default_offline_builds_dir;
use crate::error::{CommandError, ErrorCode};
use crate::snapshot::{ConnectionPhase, SnapshotNotifier, StudioState};

/// 模拟首轮或前 N 次读取返回 `TransportError::Timeout`，随后恢复正常的 USB HID 传输。
struct FlakyTimeoutHid {
    inner: InMemoryMockTransport,
    fail_writes_remaining: AtomicUsize,
    write_attempts: AtomicUsize,
}

impl FlakyTimeoutHid {
    fn new(track: FirmwareTrack, fail_count: usize) -> Self {
        Self {
            inner: InMemoryMockTransport::new(track),
            fail_writes_remaining: AtomicUsize::new(fail_count),
            write_attempts: AtomicUsize::new(0),
        }
    }
}

impl HidTransport for FlakyTimeoutHid {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>> {
        self.write_attempts.fetch_add(1, Ordering::AcqRel);
        let prev = self.fail_writes_remaining.load(Ordering::Acquire);
        if prev > 0
            && self
                .fail_writes_remaining
                .compare_exchange(prev, prev - 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            return Box::pin(async { Err(TransportError::Timeout { timeout_ms: 250 }) });
        }
        self.inner.write_report(frame)
    }

    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
        self.inner.read_report(timeout_ms)
    }

    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        HidTransport::identity(&self.inner)
    }
}

#[cfg(desktop)]
#[test]
fn hidden_cold_boot_window_events_never_flip_main_visibility_false_before_ready() {
    use crate::services::discovery_signal::resolve_main_window_visibility_on_event;

    // 冷启动阶段主窗口尚未 `notify_main_window_ready()`，系统发出的隐藏态 Resized/Moved
    // 必须返回 `None`（跳过写 false），避免扼杀首轮 BLE 发现。
    assert_eq!(resolve_main_window_visibility_on_event(false, false), None);
    // 若冷启动期间窗口实际已显式展示，允许同步为 true。
    assert_eq!(
        resolve_main_window_visibility_on_event(false, true),
        Some(true)
    );
    // 窗口完成首帧展示后，真正的最小化/隐藏到托盘事件可正常同步为 false。
    assert_eq!(
        resolve_main_window_visibility_on_event(true, false),
        Some(false)
    );
    assert_eq!(
        resolve_main_window_visibility_on_event(true, true),
        Some(true)
    );
}

#[cfg(desktop)]
#[test]
fn cold_boot_state_starts_connecting_when_native_discovery_enabled_and_passive_read_is_pure() {
    let state = StudioState::new_with_backends(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(InMemoryCredentialStore::new()),
        Some(Arc::new(Mm3aController::with_timing(
            None,
            None,
            ControllerTiming::fast_for_tests(),
        ))),
        None,
        default_offline_builds_dir(None),
        false,
        true,
    );

    let initial = state.snapshot().expect("initial snapshot");
    assert!(!initial.connected);
    assert_eq!(initial.connection_phase, ConnectionPhase::Connecting);
    let rev_before = initial.revision;

    // 副窗口（popover / mascot）被动缓存读取绝不改变 revision、不触发发现、不改连接阶段。
    let passive = state.snapshot().expect("passive snapshot");
    assert_eq!(passive.revision, rev_before);
    assert_eq!(passive.connection_phase, ConnectionPhase::Connecting);
}

#[cfg(desktop)]
#[tokio::test]
async fn manual_retry_clears_ble_negative_cache_and_hid_quarantine_and_emits_phases() {
    let key = mm3a_daemon::discovery::canonical_hid_quarantine_key("/dev/hidraw0", Some("SN001"));
    let _ = mm3a_daemon::discovery::record_global_hid_failure(&key);
    assert!(mm3a_daemon::is_any_hid_health_quarantined());

    let state = StudioState::new_with_backends(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(InMemoryCredentialStore::new()),
        Some(Arc::new(Mm3aController::with_timing(
            None,
            None,
            ControllerTiming::fast_for_tests(),
        ))),
        None,
        default_offline_builds_dir(None),
        false,
        true,
    );

    let phases = Arc::new(Mutex::new(Vec::<ConnectionPhase>::new()));
    let phases_cb = Arc::clone(&phases);
    let notifier: SnapshotNotifier = Arc::new(move |snap| {
        phases_cb.lock().unwrap().push(snap.connection_phase);
    });

    let final_snap = state
        .refresh_snapshot_for_user_request(Some(&notifier))
        .await
        .expect("manual retry must settle cleanly");

    assert!(
        !mm3a_daemon::is_any_hid_health_quarantined(),
        "手动重试必须立即清空 HID 故障隔离表"
    );
    assert!(!final_snap.connected);
    assert_eq!(
        final_snap.connection_phase,
        ConnectionPhase::Disconnected,
        "完整重试无设备后必须最终收口至 Disconnected"
    );
    let recorded = phases.lock().unwrap();
    assert!(
        recorded.contains(&ConnectionPhase::Scanning)
            && recorded.last() == Some(&ConnectionPhase::Disconnected),
        "手动重试应依次广播 Scanning -> Disconnected，实际：{recorded:?}"
    );
}

#[tokio::test]
async fn single_transient_probe_timeout_retries_after_180ms_and_connects_without_evicting() {
    let flaky_hid = Arc::new(FlakyTimeoutHid::new(FirmwareTrack::V2Full, 1));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(flaky_hid.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        default_offline_builds_dir(None),
    );

    let snap = state
        .refresh_snapshot_async()
        .await
        .expect("single transient timeout must recover on retry");
    assert!(snap.connected);
    assert_eq!(snap.connection_phase, ConnectionPhase::Connected);
    assert_eq!(snap.firmware_track, FirmwareTrack::V2Full);
    assert_eq!(ctrl.transport_status().await, (true, false));
    assert!(
        flaky_hid.write_attempts.load(Ordering::Acquire) >= 2,
        "首次超时后必须执行 180 ms 复探而非直接驱逐句柄"
    );
}

#[tokio::test]
async fn single_transient_hid_timeout_does_not_disconnect_and_second_timeout_evicts() {
    let hid = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(hid),
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        default_offline_builds_dir(None),
    );

    let online = state.refresh_snapshot_async().await.unwrap();
    assert!(online.connected);

    let transient_hid_err =
        CommandError::from(mm3a_core::CoreError::Transport(TransportError::Timeout {
            timeout_ms: 250,
        }));
    assert_eq!(transient_hid_err.code, ErrorCode::TransportIo);

    // 第 1 次单链 USB HID 瞬态超时：防抖抑制，保持在线且不拆卸句柄。
    let first_reconcile = state
        .reconcile_after_control_error(&transient_hid_err)
        .await;
    assert!(
        first_reconcile.is_none(),
        "单次瞬态 HID 超时不得立即翻转 connected=false"
    );
    assert!(state.snapshot().unwrap().connected);
    assert_eq!(ctrl.transport_status().await, (true, false));

    // 第 2 次连续瞬态 HID 超时：达到阈值 >= 2，安全卸载句柄并收敛离线态。
    let second_reconcile = state
        .reconcile_after_control_error(&transient_hid_err)
        .await;
    let offline = second_reconcile.expect("连续第 2 次 HID 超时应收敛离线");
    assert!(!offline.connected);
    assert_eq!(offline.connection_phase, ConnectionPhase::Disconnected);
    assert_eq!(ctrl.transport_status().await, (false, false));
}
