//! CUJ-5 回归测试：系统休眠/唤醒离线收敛与轻态对账、偏好并发三路合并与 `preferences_revision` 单调递增、桌宠工作区重钳位。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use mm3a_community::InMemoryCredentialStore;
use mm3a_core::{InMemoryPreferenceStore, Mm3aController, StudioTheme};
use mm3a_protocol::FirmwareTrack;

use crate::mascot::{MascotLogicalRectDto, MascotWindowManager};
use crate::snapshot::{SnapshotNotifier, StudioSnapshotDto, StudioState, VisualPreferencesDto};

#[tokio::test]
async fn will_sleep_and_did_wake_without_auto_reconnect_converge_offline_and_broadcast() {
    let pref_store = Arc::new(InMemoryPreferenceStore::default());
    let controller = Arc::new(Mm3aController::new(None, None));
    let state = StudioState::new_with_backends(
        pref_store,
        Arc::new(InMemoryCredentialStore::new()),
        Some(controller),
        None,
        std::env::temp_dir().join("mm3a-power-test"),
        false,
        false,
    );

    // 模拟休眠前快照仍处于在线僵尸态且 daemon_reachable 为 true。
    {
        let mut guard = state.lock().expect("lock snapshot");
        guard.connected = true;
        guard.transport_mode = "ble".to_owned();
        guard.firmware_track = FirmwareTrack::V2Full;
    }
    #[cfg(desktop)]
    state.set_daemon_reachable(true);

    let events: Arc<Mutex<Vec<StudioSnapshotDto>>> = Arc::new(Mutex::new(Vec::new()));
    let events_cb = Arc::clone(&events);
    let notifier: SnapshotNotifier = Arc::new(move |snap| {
        if let Ok(mut list) = events_cb.lock() {
            list.push(snap.clone());
        }
    });

    // 1. 收到 WillSleep：立即收敛为离线态、标记 daemon_reachable = false 并广播快照。
    let sleep_snap = state
        .transition_state_on_sleep(Some(&notifier))
        .expect("transition_state_on_sleep");
    assert!(!sleep_snap.connected);
    assert_eq!(sleep_snap.transport_mode, "disconnected");
    #[cfg(desktop)]
    assert!(!state.is_daemon_reachable());
    assert_eq!(events.lock().expect("lock events").len(), 1);

    // 2. 收到 DidWake(auto_reconnect = false)：即使 revision 未变化，也必须强制推送一次快照供副窗对账。
    let rev_before_wake = state.snapshot().expect("snapshot before wake").revision;
    let wake_snap = state
        .reconcile_state_on_wake(false, Some(&notifier))
        .await
        .expect("reconcile_state_on_wake");
    assert!(!wake_snap.connected);
    assert_eq!(wake_snap.transport_mode, "disconnected");
    assert_eq!(wake_snap.revision, rev_before_wake);
    let emitted = events.lock().expect("lock events");
    assert_eq!(emitted.len(), 2);
    assert!(!emitted[1].connected);
}

#[tokio::test]
async fn concurrent_visual_preferences_updates_merge_fields_and_advance_revision_monotonically() {
    let state = Arc::new(StudioState::with_track_and_store(
        FirmwareTrack::V2Full,
        Arc::new(InMemoryPreferenceStore::default()),
    ));
    let baseline = state.snapshot().expect("initial snapshot").preferences;
    assert_eq!(baseline.preferences_revision, 0);

    // 主窗改 theme，托盘浮窗同时基于同一 baseline (rev=0) 改 popover_pinned。
    let mut main_update = baseline.clone();
    main_update.theme = StudioTheme::StarlightMonitor;

    let mut popover_update = baseline.clone();
    popover_update.popover_pinned = false;

    let (res_main, res_popover) = tokio::join!(
        state.set_visual_preferences_with_change_async(main_update),
        state.set_visual_preferences_with_change_async(popover_update),
    );
    let out_main = res_main.expect("main update ok");
    let out_popover = res_popover.expect("popover update ok");
    assert!(out_main.changed);
    assert!(out_popover.changed);
    assert_ne!(
        out_main.preferences.preferences_revision,
        out_popover.preferences.preferences_revision
    );

    let final_prefs = state.snapshot().expect("final snapshot").preferences;
    assert_eq!(final_prefs.theme, StudioTheme::StarlightMonitor);
    assert!(!final_prefs.popover_pinned);
    assert_eq!(final_prefs.preferences_revision, 2);

    // 无实际内容变更时短路，不递增 preferences_revision。
    let noop_outcome = state
        .set_visual_preferences_with_change_async(VisualPreferencesDto {
            preferences_revision: 2,
            ..final_prefs.clone()
        })
        .await
        .expect("noop update ok");
    assert!(!noop_outcome.changed);
    assert_eq!(noop_outcome.preferences.preferences_revision, 2);
}

#[test]
fn mascot_reclamp_to_work_area_moves_offscreen_pet_inside_shrunk_display() {
    let mgr = MascotWindowManager::default();
    let calls = AtomicUsize::new(0);
    // 模拟双屏下桌宠停留在外接副屏坐标 (2400, 1200)。
    let _ = mgr.mutate_and_snapshot(|guard| {
        guard.active = true;
        guard.dragging = false;
        guard.logical_x = Some(2400.0);
        guard.logical_y = Some(1200.0);
        guard.pre_dock_pos = Some((2600.0, 1300.0));
        calls.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // 外接副屏在休眠期间断开，工作区收缩为 1440×900。
    let shrunk = MascotLogicalRectDto {
        x: 0.0,
        y: 0.0,
        width: 1440.0,
        height: 900.0,
    };
    let clamped = mgr
        .reclamp_to_work_area(shrunk)
        .expect("offscreen mascot must be reclamped");
    assert_eq!(clamped.logical_x, Some(1180.0));
    assert_eq!(clamped.logical_y, Some(620.0));

    // 已在安全区内再次调用应保持幂等返回 None。
    assert!(mgr.reclamp_to_work_area(shrunk).is_none());
}
