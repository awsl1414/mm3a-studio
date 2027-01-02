//! Studio → 操作系统 USB 音频端点真实合并队列、防回环与 `max_vol` 守卫黑盒回归测试（W153-T1 FG-04 / MED-26 / LOW-09）。
//!
//! 所有用例均经 `StudioState::set_os_audio_sync_sink_for_test` 注入可控模拟 Sink，
//! 真实驱动 `enqueue_os_usb_audio_sync -> OsAudioSyncQueue -> spawn_blocking(drain_os_usb_audio_sync_queue)` 全链路，
//! 绝不绕过生产队列也绝不触碰开发者宿主机真实音量。

#![cfg(desktop)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
use mm3a_os_audio::OsAudioSyncTarget;
use mm3a_protocol::{FirmwareTrack, InputSource};
use mm3a_transport::InMemoryMockTransport;

use super::harness::unique_temp_dir;
use crate::services::device::{merge_sync_target, should_sync_os_usb_audio};
use crate::snapshot::{PlatformCapabilities, StudioSnapshotDto, StudioState};

fn make_usb_snapshot(
    track: FirmwareTrack,
    transport_mode: &str,
    input: InputSource,
) -> StudioSnapshotDto {
    let mut snap = StudioSnapshotDto::for_track(track, PlatformCapabilities::current());
    snap.connected = true;
    transport_mode.clone_into(&mut snap.transport_mode);
    snap.input_source = input;
    snap
}

async fn wait_for_queue_idle(state: &StudioState) {
    for _ in 0..100 {
        if !state.os_audio_sync.is_in_flight() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("OS audio sync queue did not drain to idle within timeout");
}

#[test]
fn eligibility_guard_allows_only_real_v2_usb_active_source() {
    for track in [
        FirmwareTrack::V2Lite,
        FirmwareTrack::V2Full,
        FirmwareTrack::V2Debug,
    ] {
        let usb_only = make_usb_snapshot(track, "usb_hid", InputSource::Usb);
        let dual_link = make_usb_snapshot(track, "usb_hid+ble_gaia", InputSource::Usb);
        assert!(should_sync_os_usb_audio(true, false, &usb_only));
        assert!(should_sync_os_usb_audio(true, false, &dual_link));
    }

    let stock = make_usb_snapshot(FirmwareTrack::Stock125, "usb_hid", InputSource::Usb);
    assert!(!should_sync_os_usb_audio(true, false, &stock));

    let valid = make_usb_snapshot(FirmwareTrack::V2Full, "usb_hid", InputSource::Usb);
    assert!(!should_sync_os_usb_audio(false, false, &valid));
    assert!(!should_sync_os_usb_audio(true, true, &valid));

    for bad_mode in ["ble_gaia", "disconnected", "powered_off", "preview_usb_hid"] {
        let snap = make_usb_snapshot(FirmwareTrack::V2Full, bad_mode, InputSource::Usb);
        assert!(!should_sync_os_usb_audio(true, false, &snap));
    }
    let mut disconnected = valid.clone();
    disconnected.connected = false;
    assert!(!should_sync_os_usb_audio(true, false, &disconnected));

    for non_usb_input in [
        InputSource::Bluetooth,
        InputSource::Optical,
        InputSource::Coax,
        InputSource::Aux,
    ] {
        let snap = make_usb_snapshot(FirmwareTrack::V2Full, "usb_hid", non_usb_input);
        assert!(!should_sync_os_usb_audio(true, false, &snap));
    }
}

#[test]
fn merge_sync_target_preserves_pending_100_step_max_vol_when_mute_only_update_arrives() {
    let pending_100 = OsAudioSyncTarget {
        volume_step: Some(50),
        max_vol: mm3a_os_audio::MASTER_VOL_MAX_FINE,
        muted: None,
    };
    let mute_only_16 = OsAudioSyncTarget {
        volume_step: None,
        max_vol: mm3a_os_audio::MASTER_VOL_MAX,
        muted: Some(true),
    };
    let merged = merge_sync_target(Some(pending_100), mute_only_16);
    assert_eq!(merged.volume_step, Some(50));
    assert_eq!(
        merged.max_vol,
        mm3a_os_audio::MASTER_VOL_MAX_FINE,
        "MED-26 回归：仅静音更新绝不能把待同步 100 档音量上限覆写为 16 档导致 0 dB 爆音"
    );
    assert_eq!(merged.muted, Some(true));

    let newer_vol_16 = OsAudioSyncTarget {
        volume_step: Some(12),
        max_vol: mm3a_os_audio::MASTER_VOL_MAX,
        muted: Some(false),
    };
    let merged2 = merge_sync_target(Some(merged), newer_vol_16);
    assert_eq!(merged2.volume_step, Some(12));
    assert_eq!(merged2.max_vol, mm3a_os_audio::MASTER_VOL_MAX);
    assert_eq!(merged2.muted, Some(false));
}

#[tokio::test]
async fn real_os_audio_sync_queue_coalesces_rapid_volume_and_mute_updates_end_to_end() {
    let tmp_dir = unique_temp_dir("os-audio-sync-coalesce");
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    mock.set_input_source_for_test(InputSource::Usb);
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
        tmp_dir.clone(),
    );

    let initial = state.refresh_snapshot_async().await.unwrap();
    assert!(initial.connected);
    assert_eq!(initial.transport_mode, "usb_hid+ble_gaia");
    assert_eq!(initial.input_source, InputSource::Usb);

    let entered_first = Arc::new(Barrier::new(2));
    let release_first = Arc::new(Barrier::new(2));
    let first_blocked = Arc::new(AtomicBool::new(false));
    let active_workers = Arc::new(AtomicUsize::new(0));
    let max_concurrency = Arc::new(AtomicUsize::new(0));
    let recorded = Arc::new(Mutex::new(Vec::<OsAudioSyncTarget>::new()));

    let entered_clone = Arc::clone(&entered_first);
    let release_clone = Arc::clone(&release_first);
    let blocked_clone = Arc::clone(&first_blocked);
    let active_clone = Arc::clone(&active_workers);
    let max_clone = Arc::clone(&max_concurrency);
    let rec_clone = Arc::clone(&recorded);
    state.set_os_audio_sync_sink_for_test(Arc::new(move |target| {
        let cur = active_clone.fetch_add(1, Ordering::AcqRel) + 1;
        max_clone.fetch_max(cur, Ordering::AcqRel);
        if !blocked_clone.swap(true, Ordering::AcqRel) {
            entered_clone.wait();
            release_clone.wait();
        }
        rec_clone.lock().unwrap().push(target);
        active_clone.fetch_sub(1, Ordering::AcqRel);
        Ok(())
    }));

    // 第 1 次写入触发后台单飞排空并在屏障处暂停。
    state.set_master_volume_async(20, false).await.unwrap();
    let entered_wait = Arc::clone(&entered_first);
    tokio::task::spawn_blocking(move || entered_wait.wait())
        .await
        .unwrap();

    // 在第 1 次同步在途期间连续触发 19 次混合音量与静音变更，全部必须折叠进同一个待同步槽位。
    for step in 21..=35 {
        state.set_master_volume_async(step, false).await.unwrap();
    }
    state.set_mute_async(true).await.unwrap();
    state.toggle_mute_async().await.unwrap(); // unmute
    state.set_master_volume_async(64, false).await.unwrap();
    state.set_mute_async(true).await.unwrap();

    // 放行第 1 次同步并等待真实队列排空。
    let release_wait = Arc::clone(&release_first);
    tokio::task::spawn_blocking(move || release_wait.wait())
        .await
        .unwrap();
    wait_for_queue_idle(&state).await;

    assert_eq!(
        max_concurrency.load(Ordering::Acquire),
        1,
        "OS USB 音频同步队列必须严格单飞串行，并发数不得超过 1"
    );
    let calls = recorded.lock().unwrap().clone();
    assert_eq!(
        calls.len(),
        2,
        "在途期间的 19 次混合音量/静音请求应折叠为 1 次最终同步，实际调用={calls:?}"
    );
    assert_eq!(calls[0].volume_step, Some(20));
    assert_eq!(calls[1].volume_step, Some(64));
    assert_eq!(calls[1].muted, Some(true));
    assert_eq!(calls[1].max_vol, mm3a_os_audio::MASTER_VOL_MAX_FINE);

    // 切离 USB 输入源后，后续音量写入不得再触碰 OS USB 音频同步 Sink。
    let calls_before_aux = recorded.lock().unwrap().len();
    state
        .set_input_source_async(InputSource::Aux)
        .await
        .unwrap();
    state.set_master_volume_async(42, false).await.unwrap();
    wait_for_queue_idle(&state).await;
    assert_eq!(
        recorded.lock().unwrap().len(),
        calls_before_aux,
        "切离 USB 输入源后绝不能再触发操作系统 USB 音频端点同步"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn os_audio_sync_queue_raii_guard_recovers_after_sink_error_and_panic() {
    let tmp_dir = unique_temp_dir("os-audio-sync-raii");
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
        Some(ctrl),
        None,
        tmp_dir.clone(),
    );
    state.refresh_snapshot_async().await.unwrap();

    // 1. Sink 首次 panic（模拟极端 OS 驱动异常）后，RAII 守卫必须复位 `in_flight`，后续同步不得永久卡死。
    let call_idx = Arc::new(AtomicUsize::new(0));
    let observed = Arc::new(Mutex::new(Vec::<OsAudioSyncTarget>::new()));
    let idx_clone = Arc::clone(&call_idx);
    let obs_clone = Arc::clone(&observed);
    state.set_os_audio_sync_sink_for_test(Arc::new(move |target| {
        let n = idx_clone.fetch_add(1, Ordering::AcqRel);
        assert!(n != 0, "simulated os audio backend panic");
        if n == 1 {
            return Err("transient os audio error".to_owned());
        }
        obs_clone.lock().unwrap().push(target);
        Ok(())
    }));

    state.set_master_volume_async(30, false).await.unwrap();
    wait_for_queue_idle(&state).await;

    state.set_master_volume_async(45, false).await.unwrap();
    wait_for_queue_idle(&state).await;

    state.set_master_volume_async(55, false).await.unwrap();
    wait_for_queue_idle(&state).await;

    let final_calls = observed.lock().unwrap().clone();
    assert_eq!(final_calls.len(), 1);
    assert_eq!(final_calls[0].volume_step, Some(55));
    assert!(!state.os_audio_sync.is_in_flight());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
