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

#[tokio::test]
async fn inspect_build_preflight_and_start_ble_ota_enforce_e10_and_5_item_checklist() {
    use crate::dto::{BuildPatchFotRequest, OtaTargetProfile, PatchProfileId, StartBleOtaRequest};

    let tmp_dir = unique_temp_dir("fot-ota");
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        tmp_dir.join("out"),
    );

    // 1. 伪固件：错误尺寸
    let bad_size_path = tmp_dir.join("bad_size.fot");
    std::fs::write(&bad_size_path, vec![0x46, 0x4F, 0x54, 0x00, 0x01, 0x02]).unwrap();
    let bad_size_err = state
        .inspect_fot_file(&bad_size_path.display().to_string())
        .unwrap_err();
    assert_eq!(bad_size_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&bad_size_err), Some("invalid_size"));

    // 2. 伪固件：错误魔数（尺寸恰好 857,088 B 但非 FOT\0）
    let bad_magic_path = tmp_dir.join("bad_magic.fot");
    std::fs::write(&bad_magic_path, vec![0xAA_u8; mm3a_fot::FOT_SIZE]).unwrap();
    let bad_magic_err = state
        .inspect_fot_file(&bad_magic_path.display().to_string())
        .unwrap_err();
    assert_eq!(bad_magic_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&bad_magic_err), Some("invalid_magic"));

    // 3. 伪固件：误标高通 1.2.2（APPUHDR5, E-10）
    let mut fake_qcc = vec![0_u8; 1_701_412];
    fake_qcc[..8].copy_from_slice(mm3a_fot::QUALCOMM_APPUHDR5_MAGIC);
    let qcc_path = tmp_dir.join("MM3A-1.2.2.bin");
    std::fs::write(&qcc_path, &fake_qcc).unwrap();
    let qcc_err = state
        .inspect_fot_file(&qcc_path.display().to_string())
        .unwrap_err();
    assert_eq!(qcc_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&qcc_err), Some("mislabeled_qualcomm_e10"));

    // 4. 合成伪装基线 `.fot`（即便命名为 MM3A-1.2.5.fot）必须被离线构建拒绝（强制锁定官方 1.2.5 SHA-256）
    let synthetic_path = tmp_dir.join("MM3A-1.2.5.fot");
    std::fs::write(&synthetic_path, build_synthetic_stock_fot_for_tests()).unwrap();

    let synthetic_build_err = state
        .build_offline_patch_fot(&BuildPatchFotRequest {
            profile: PatchProfileId::V2Full,
            baseline_fot_path: synthetic_path.display().to_string(),
            xres_silent_pack: true,
        })
        .unwrap_err();
    assert_eq!(synthetic_build_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(
        error_reason(&synthetic_build_err),
        Some("baseline_version_mismatch")
    );

    let inspected = state
        .inspect_fot_file(&synthetic_path.display().to_string())
        .unwrap();
    assert!(inspected.valid);
    assert!(inspected.magic_valid);
    assert!(inspected.crc_valid);
    assert_eq!(inspected.size_bytes, mm3a_fot::FOT_SIZE);
    assert_eq!(inspected.boot_tag, "QUEN");
    assert_eq!(inspected.rom_product_id, "0xC6A3A868");

    // 5. 离线未连接下预检必须 Fail-Closed (`ready == false`)
    let preflight = state
        .run_ota_preflight(&synthetic_path.display().to_string())
        .await
        .unwrap();
    assert!(!preflight.ready);
    assert!(preflight.fot_verified);
    assert!(!preflight.ble_connected);

    // 6. 5 项安全清单缺任一项立即拒绝并返回 OTA_PREFLIGHT_FAILED
    for missing_idx in 0..5 {
        let mut checklist = vec![true; 5];
        checklist[missing_idx] = false;
        let err = state
            .start_ble_ff15_ota(&StartBleOtaRequest {
                fot_path: synthetic_path.display().to_string(),
                target_profile: OtaTargetProfile::V2Full,
                safety_checklist: checklist,
            })
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::OtaPreflightFailed);
        assert_eq!(error_reason(&err), Some("ota_preflight_failed"));
    }

    // 7. 5 项全勾选但生产未连接 BLE 时仍 Fail-Closed 拒绝（返回 DEVICE_NOT_FOUND）
    let offline_ota_err = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: synthetic_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Full,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(offline_ota_err.code, ErrorCode::DeviceNotFound);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn build_offline_patch_fot_enforces_stock_125_baseline_and_uses_full_builtin_bundles() {
    use crate::dto::{BuildPatchFotRequest, DetectedFotProfile, PatchProfileId};

    let lite_bundle = mm3a_fot::builtin_patch_bundle("v2-lite", false).unwrap();
    let full_bundle = mm3a_fot::builtin_patch_bundle("v2-full", false).unwrap();
    let debug_bundle = mm3a_fot::builtin_patch_bundle("v2-debug", false).unwrap();
    assert_eq!(lite_bundle.patches.len(), 80);
    assert_eq!(full_bundle.patches.len(), 115);
    assert_eq!(debug_bundle.patches.len(), 120);

    let tmp_dir = unique_temp_dir("m3-baseline-lock");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_dir = tmp_dir.join("out");

    // 合成伪装基线（即使命名为 MM3A-1.2.5.fot）必须被严格拒绝。
    let fake_125 = tmp_dir.join("MM3A-1.2.5.fot");
    std::fs::write(&fake_125, build_synthetic_stock_fot_for_tests()).unwrap();
    let err = crate::bridge::build_offline_patch_fot_command(
        &BuildPatchFotRequest {
            profile: PatchProfileId::V2Full,
            baseline_fot_path: fake_125.display().to_string(),
            xres_silent_pack: false,
        },
        &out_dir,
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&err), Some("baseline_version_mismatch"));

    // 若本机存在官方 MM3A-1.2.5.fot，进一步端到端构建并断言精确 SHA-256。
    if let Some(official_125) = find_local_official_125_fot() {
        let built = crate::bridge::build_offline_patch_fot_command(
            &BuildPatchFotRequest {
                profile: PatchProfileId::V2Full,
                baseline_fot_path: official_125.display().to_string(),
                xres_silent_pack: false,
            },
            &out_dir,
        )
        .unwrap();
        assert!(built.valid);
        assert_eq!(built.detected_profile, DetectedFotProfile::V2Full);
        assert!(!built.xres_silent_pack);
        let expected_sha = mm3a_fot::apply_patch_bundle(
            &std::fs::read(&official_125).unwrap(),
            &mm3a_fot::builtin_patch_bundle("v2-full", false).unwrap(),
        )
        .unwrap()
        .output_sha256;
        assert_eq!(built.sha256, expected_sha);
        assert_eq!(
            built.sha256,
            "51bb670cf7c955093ee777a26cdc314b7e384fa3f98f588b95b51578c500c22c"
        );
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn inspect_fot_file_detects_profile_from_bytes_never_filename() {
    use crate::dto::DetectedFotProfile;

    let tmp_dir = unique_temp_dir("m3-no-filename-guess");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let synthetic = build_synthetic_stock_fot_for_tests();

    for misleading_name in [
        "MM3A-v2-full.fot",
        "MM3A-v2-lite.fot",
        "MM3A-v2-debug.fot",
        "custom-v2-full-silent.fot",
    ] {
        let path = tmp_dir.join(misleading_name);
        std::fs::write(&path, &synthetic).unwrap();
        let inspected =
            crate::bridge::inspect_fot_file_command(&path.display().to_string()).unwrap();
        assert!(inspected.valid);
        assert_eq!(
            inspected.detected_profile,
            DetectedFotProfile::Unknown,
            "文件名 `{misleading_name}` 不得误导档位识别结果"
        );
        assert!(!inspected.xres_silent_pack);
    }

    if let Some(official_125) = find_local_official_125_fot() {
        let renamed_stock = tmp_dir.join("MM3A-v2-full-spoofed.fot");
        std::fs::copy(&official_125, &renamed_stock).unwrap();
        let inspected =
            crate::bridge::inspect_fot_file_command(&renamed_stock.display().to_string()).unwrap();
        assert_eq!(inspected.detected_profile, DetectedFotProfile::Stock125);
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[cfg(unix)]
#[tokio::test]
async fn daemon_uds_ota_preflight_blocks_unreachable_and_usb_connected() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};
    use mm3a_daemon::DaemonRpcBackend;

    let tmp_dir = unique_temp_dir("m3-daemon-ota-preflight");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    // 场景 0：daemon 不可达 -> Fail-Closed (ready=false, ble_connected=false, usb_disconnected=false)
    let missing_sock = ShortUdsPath::new("m0");
    let unreachable_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(DaemonRpcBackend::new(
            missing_sock.path(),
            "mm3a-studio-test",
        )),
        tmp_dir.join("out-unreachable"),
    );
    let unreachable_preflight = unreachable_state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(!unreachable_preflight.ready);
    assert!(!unreachable_preflight.ble_connected);
    assert!(!unreachable_preflight.usb_disconnected);
    assert_eq!(
        unreachable_preflight.blocking_reason.as_deref(),
        Some("daemon_unavailable")
    );

    // 场景 1：真实 DaemonServer UDS + HID & BLE 同时在线 -> 必须识别 usbDisconnected=false 并拦截预检与刷机
    let transport = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(transport.clone()),
        Some(transport),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let usb_ble_sock = ShortUdsPath::new("ub");
    let (backend, shutdown_tx, server_task) =
        spawn_test_daemon_uds(usb_ble_sock.path().to_path_buf(), ctrl).await;

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend),
        tmp_dir.join("out-usb-ble"),
    );
    let preflight = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(!preflight.ready);
    assert!(preflight.ble_connected);
    assert!(!preflight.usb_disconnected);
    assert_eq!(
        preflight.blocking_reason.as_deref(),
        Some("usb_still_connected")
    );

    let start_err = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Full,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(start_err.code, ErrorCode::OtaPreflightFailed);
    assert_eq!(error_reason(&start_err), Some("usb_still_connected"));

    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[cfg(unix)]
#[tokio::test]
async fn daemon_uds_ble_only_ota_starts_in_handshaking_and_streams_real_progress() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};
    use crate::state::SnapshotNotifier;

    let tmp_dir = unique_temp_dir("m3-daemon-ota-ble-only");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    // 真实 DaemonServer UDS + 仅 BLE 在线（hidConnected=false, bleConnected=true）
    let transport = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::Stock125,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(transport),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let ble_only_sock = ShortUdsPath::new("bo");
    let (backend, shutdown_tx, server_task) =
        spawn_test_daemon_uds(ble_only_sock.path().to_path_buf(), ctrl).await;

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend),
        tmp_dir.join("out-ble-only"),
    );

    let preflight = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(preflight.ready);
    assert!(preflight.ble_connected);
    assert!(preflight.usb_disconnected);
    assert!(preflight.fot_verified);
    assert_eq!(preflight.blocking_reason, None);

    let notified_phases = Arc::new(std::sync::Mutex::new(Vec::<(String, usize, u64)>::new()));
    let notified_clone = Arc::clone(&notified_phases);
    let notifier: SnapshotNotifier = Arc::new(move |snap| {
        if let Ok(mut log) = notified_clone.lock() {
            log.push((
                snap.ota.phase.clone(),
                snap.ota.blocks_sent,
                snap.ota.hold_remaining_ms,
            ));
        }
    });

    let (initial_snap_opt, initial_status) = state
        .start_ble_ff15_ota_with_notifier(
            &StartBleOtaRequest {
                fot_path: fot_path.display().to_string(),
                target_profile: OtaTargetProfile::V2Full,
                safety_checklist: vec![true; 5],
            },
            Some(notifier),
        )
        .await
        .unwrap();

    // 必须返回真实的初始进行态，绝不立即伪造 1674/1674 post_commit_hold 或提前切换固件轨道！
    assert_eq!(initial_status.phase, "handshaking");
    assert_eq!(initial_status.blocks_sent, 0);
    assert_eq!(initial_status.total_blocks, mm3a_fot::FOT_BLOCKS);
    assert_eq!(initial_status.hold_remaining_ms, 0);
    assert_eq!(
        initial_status.min_post_commit_hold_ms,
        mm3a_protocol::constants::OTA_MIN_POST_COMMIT_HOLD_MS
    );

    let initial_snap = initial_snap_opt.unwrap();
    assert_eq!(initial_snap.ota, initial_status);
    assert_eq!(initial_snap.firmware_track, FirmwareTrack::Stock125);

    // 等待后台进度追踪器从真实守护进程接收到 streaming 进度并推送快照通知
    let mut saw_real_streaming = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let current = state.snapshot().unwrap();
        if current.ota.phase == "streaming" && current.ota.blocks_sent > 0 {
            assert_eq!(current.ota.hold_remaining_ms, 0);
            assert_eq!(current.firmware_track, FirmwareTrack::Stock125);
            saw_real_streaming = true;
            break;
        }
    }
    assert!(
        saw_real_streaming,
        "后台进度追踪器应从真实 DaemonServer 接收到 streaming 进度更新"
    );
    assert!(
        !notified_phases.lock().unwrap().is_empty(),
        "OTA 进度变更应经回调广播 studio://snapshot-updated"
    );

    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[cfg(desktop)]
#[test]
fn ota_active_exit_guard_and_wayland_popover_sizing_enforced() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    assert!(!state.is_ota_active());

    for active_phase in ["handshaking", "streaming", "post_commit_hold"] {
        state.set_ota_phase_for_test(active_phase);
        assert!(
            state.is_ota_active(),
            "阶段 {active_phase} 必须被判定为 OTA 活动保护期"
        );
        assert_eq!(
            decide_close_or_quit(state.is_ota_active(), false, false),
            CloseOrQuitDecision::BlockForActiveOta
        );
        assert_eq!(
            decide_close_or_quit(state.is_ota_active(), true, false),
            CloseOrQuitDecision::BlockForActiveOta
        );
        assert_eq!(
            decide_close_or_quit(state.is_ota_active(), false, true),
            CloseOrQuitDecision::BlockForActiveOta
        );
    }

    for inactive_phase in ["idle", "completed", "failed", "preview_simulated"] {
        state.set_ota_phase_for_test(inactive_phase);
        assert!(
            !state.is_ota_active(),
            "阶段 {inactive_phase} 不应阻塞正常关闭或退出"
        );
    }
    assert_eq!(
        decide_close_or_quit(false, true, false),
        CloseOrQuitDecision::HideMainToTray
    );
    assert_eq!(
        decide_close_or_quit(false, false, false),
        CloseOrQuitDecision::AllowClose
    );
    assert_eq!(
        decide_close_or_quit(false, false, true),
        CloseOrQuitDecision::ExitApp
    );

    // 尺寸升级至 360×520，Wayland 失焦防抖放宽至 320 ms。
    assert_eq!(POPOVER_WINDOW_SIZE, (360.0, 520.0));
    assert_eq!(popover_blur_debounce(false), POPOVER_BLUR_DEBOUNCE);
    assert_eq!(popover_blur_debounce(true), POPOVER_BLUR_DEBOUNCE_WAYLAND);
    assert_eq!(POPOVER_BLUR_DEBOUNCE_WAYLAND, Duration::from_millis(320));

    let mut wayland_tracker = PopoverToggleTracker::with_debounce(popover_blur_debounce(true));
    let t0 = Instant::now();
    wayland_tracker.mark_shown(t0);
    // 菜单触发打开后 250 ms 内的瞬态失焦在 Wayland 下必须忽略。
    assert!(!wayland_tracker.should_hide_on_blur(t0 + Duration::from_millis(250)));
    // 超过 320 ms 后正常失焦隐藏。
    assert!(wayland_tracker.should_hide_on_blur(t0 + Duration::from_millis(350)));
}

#[tokio::test]
async fn start_ble_ff15_ota_blocks_target_profile_mismatch_from_fot_bytes() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};
    use mm3a_fot::{builtin_patch_bundle, detect_fot_profile_from_bytes, repack_fot, unpack_fot};

    let tmp_dir = unique_temp_dir("ota-profile-mismatch");
    std::fs::create_dir_all(&tmp_dir).unwrap();

    // 基于合成合法 .fot 注入全部 v2-debug 字节补丁并重打包，使字节级检测识别为 v2-debug。
    let base = build_synthetic_stock_fot_for_tests();
    let image = unpack_fot(&base).unwrap();
    let mut xcod = image.xcod;
    let debug_bundle = builtin_patch_bundle("v2-debug", false).unwrap();
    for chunk in &debug_bundle.patches {
        let start = chunk.xcod_offset as usize;
        let end = start + chunk.patch_bytes.len();
        xcod[start..end].copy_from_slice(&chunk.patch_bytes);
    }
    let debug_fot = repack_fot(&base, &xcod, Some(&image.xres)).unwrap();
    let (detected, _) = detect_fot_profile_from_bytes(&debug_fot).unwrap();
    assert_eq!(detected, Some("v2-debug"));

    let debug_path = tmp_dir.join("pretend-stock-1.2.5.fot");
    std::fs::write(&debug_path, &debug_fot).unwrap();

    let state = StudioState::with_track(FirmwareTrack::V2Full);
    // 选了回滚 stock-1.2.5，但文件字节实测为 v2-debug -> 必须立即拦截！
    let mismatch_err = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: debug_path.display().to_string(),
            target_profile: OtaTargetProfile::Stock125,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(mismatch_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(
        error_reason(&mismatch_err),
        Some("ota_target_profile_mismatch")
    );
    assert_eq!(
        mismatch_err
            .details
            .as_ref()
            .and_then(|d| d.get("targetProfile"))
            .and_then(serde_json::Value::as_str),
        Some("stock-1.2.5")
    );
    assert_eq!(
        mismatch_err
            .details
            .as_ref()
            .and_then(|d| d.get("detectedProfile"))
            .and_then(serde_json::Value::as_str),
        Some("v2-debug")
    );

    // 当目标档位与字节实测一致（v2-debug == v2-debug）时放行进入后续流程。
    let (_, matched_status) = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: debug_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Debug,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap();
    assert_eq!(matched_status.phase, "preview_simulated");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn controller_ble_ota_failure_transitions_snapshot_to_failed_and_unlocks_exit_guard() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};

    let tmp_dir = unique_temp_dir("controller-ota-fail-unlock");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    // 纯 BLE 在线但处于非蓝牙输入模式（V2Full 默认 Usb，真实支持 F31/F23 读源）→ 触发 NotInBluetoothMode，验证 reason 与 failed 终态
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(mock.clone()),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        tmp_dir.join("out"),
    );

    let err = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Lite,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::OtaPreflightFailed);
    assert_eq!(error_reason(&err), Some("not_in_bluetooth_mode"));
    assert_eq!(state.ota_status().phase, "failed");
    assert!(
        !state.is_ota_active(),
        "OTA 失败后必须立即解除 is_ota_active 保护，绝不永久阻塞退出或锁死控件"
    );

    // 校验 run_ota_preflight 文案不含底层内部术语外泄
    let preflight = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    for item in &preflight.checks {
        assert!(
            !item.detail.contains("BLE FF15"),
            "泄露内部术语：{}",
            item.detail
        );
        assert!(
            !item.detail.contains("GAIA F0 CORE"),
            "泄露内部术语：{}",
            item.detail
        );
        assert!(
            !item.detail.contains("Fail-Closed"),
            "泄露内部术语：{}",
            item.detail
        );
        assert!(
            !item.detail.contains("0xC6A3A868"),
            "泄露内部术语：{}",
            item.detail
        );
    }

    // 同时插着 USB HID 时直接触发 UsbCableStillConnected → 映射为精准 reason="usb_still_connected"
    let usb_ble_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let usb_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(usb_ble_ctrl),
        None,
        tmp_dir.join("out-usb"),
    );
    let usb_err = usb_state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Lite,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(usb_err.code, ErrorCode::OtaPreflightFailed);
    assert_eq!(error_reason(&usb_err), Some("usb_still_connected"));
    assert_eq!(usb_state.ota_status().phase, "failed");
    assert!(!usb_state.is_ota_active());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn ota_preflight_blocks_non_bluetooth_input_source_over_ble() {
    let tmp_dir = unique_temp_dir("w84a-ota-preflight-aux");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    mock.set_input_source_for_test(InputSource::Aux);
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(mock.clone()),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        tmp_dir.join("out"),
    );

    let preflight_aux = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(!preflight_aux.ready, "AUX 输入源下必须拦截 OTA 预检");
    assert_eq!(
        preflight_aux.blocking_reason.as_deref(),
        Some("not_in_bluetooth_mode")
    );
    let ble_check = preflight_aux
        .checks
        .iter()
        .find(|c| c.id == "ble_link")
        .expect("ble_link check must exist");
    assert!(!ble_check.passed, "非蓝牙输入源时 ble_link 必须为失败");
    assert!(
        ble_check.detail.contains("蓝牙"),
        "应提示先切回蓝牙模式，实际：{}",
        ble_check.detail
    );

    // 切回蓝牙输入源后再次运行预检，应立即就绪通过
    mock.set_input_source_for_test(InputSource::Bluetooth);
    let preflight_bt = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(preflight_bt.ready, "切回蓝牙模式后纯 BLE 预检必须通过");
    assert_eq!(preflight_bt.blocking_reason, None);
    let ble_check_bt = preflight_bt
        .checks
        .iter()
        .find(|c| c.id == "ble_link")
        .expect("ble_link check must exist");
    assert!(ble_check_bt.passed);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn controller_toctou_blocks_ota_after_preflight_when_source_or_link_changes() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};

    let tmp_dir = unique_temp_dir("w111-ctrl-toctou");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    // 先在纯蓝牙 + Bluetooth 输入源跑通预检
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    mock.set_input_source_for_test(InputSource::Bluetooth);
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(mock.clone()),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl.clone()),
        None,
        tmp_dir.join("out"),
    );

    let ok_preflight = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(ok_preflight.ready, "纯蓝牙预检应先通过");

    // 紧接着直接切换硬件输入源为 Usb / Aux / Optical / Coax，不刷新 StudioState 缓存快照直接调用 start_ble_ff15_ota
    for source in [
        InputSource::Usb,
        InputSource::Aux,
        InputSource::Optical,
        InputSource::Coax,
    ] {
        mock.set_input_source_for_test(source);
        let err = state
            .start_ble_ff15_ota(&StartBleOtaRequest {
                fot_path: fot_path.display().to_string(),
                target_profile: OtaTargetProfile::V2Full,
                safety_checklist: vec![true; 5],
            })
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::OtaPreflightFailed, "source={source:?}");
        assert_eq!(
            error_reason(&err),
            Some("not_in_bluetooth_mode"),
            "source={source:?}"
        );
        assert_eq!(state.ota_status().phase, "failed");
    }

    // 保持输入源为 Bluetooth，但插入 USB-C HID -> 必须以 usb_still_connected 拦截
    mock.set_input_source_for_test(InputSource::Bluetooth);
    let usb_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let usb_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(usb_ctrl),
        None,
        tmp_dir.join("out-usb"),
    );
    let usb_err = usb_state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Full,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(usb_err.code, ErrorCode::OtaPreflightFailed);
    assert_eq!(error_reason(&usb_err), Some("usb_still_connected"));
    assert_eq!(usb_state.ota_status().phase, "failed");

    // 断开 BLE（controller 仍挂载但无传输句柄）-> 必须以 OTA_PREFLIGHT_FAILED (ble_not_connected) 拦截
    let disconnected_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let disc_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(disconnected_ctrl),
        None,
        tmp_dir.join("out-disc"),
    );
    let disc_err = disc_state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Full,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(disc_err.code, ErrorCode::OtaPreflightFailed);
    assert_eq!(error_reason(&disc_err), Some("ble_not_connected"));
    assert_eq!(disc_state.ota_status().phase, "failed");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[cfg(unix)]
#[tokio::test]
async fn daemon_uds_toctou_blocks_ota_after_preflight_when_source_or_link_changes() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};

    let tmp_dir = unique_temp_dir("w111-daemon-toctou");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    mock.set_input_source_for_test(InputSource::Bluetooth);
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(mock.clone()),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let sock = ShortUdsPath::new("w11");
    let (backend, shutdown_tx, server_task) =
        spawn_test_daemon_uds(sock.path().to_path_buf(), ctrl).await;

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend),
        tmp_dir.join("out"),
    );

    let ok_preflight = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(ok_preflight.ready, "daemon 纯蓝牙预检应先通过");

    // 紧接着切为 Usb / Aux 后直接调用 start_ble_ff15_ota -> daemon 实时拦截
    for source in [InputSource::Usb, InputSource::Aux] {
        mock.set_input_source_for_test(source);
        let err = state
            .start_ble_ff15_ota(&StartBleOtaRequest {
                fot_path: fot_path.display().to_string(),
                target_profile: OtaTargetProfile::V2Full,
                safety_checklist: vec![true; 5],
            })
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::OtaPreflightFailed, "source={source:?}");
        assert_eq!(
            error_reason(&err),
            Some("not_in_bluetooth_mode"),
            "source={source:?}"
        );
        assert_eq!(state.ota_status().phase, "failed");
    }

    // 断开 daemon 服务 -> 立即以 DAEMON_UNAVAILABLE 拦截
    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let offline_err = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Full,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(offline_err.code, ErrorCode::DaemonUnavailable);

    // 新起一个同时挂载 USB HID 与 BLE 的 daemon -> 即使输入源为 Bluetooth 也必须拦截
    let usb_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    usb_mock.set_input_source_for_test(InputSource::Bluetooth);
    let usb_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(usb_mock.clone()),
        Some(usb_mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let hid_uds = ShortUdsPath::new("w1u");
    let (usb_backend, usb_tx, usb_task) =
        spawn_test_daemon_uds(hid_uds.path().to_path_buf(), usb_ctrl).await;
    let usb_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(usb_backend),
        tmp_dir.join("out-usb"),
    );
    let usb_err = usb_state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Full,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(usb_err.code, ErrorCode::OtaPreflightFailed);
    assert_eq!(error_reason(&usb_err), Some("usb_still_connected"));
    assert_eq!(usb_state.ota_status().phase, "failed");

    let _ = usb_tx.send(true);
    let _ = usb_task.await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

fn set_test_ota_status(
    state: &StudioState,
    phase: &str,
    blocks_sent: usize,
    hold_ms: u64,
    err: Option<&str>,
) {
    state
        .mutate(|snap| {
            snap.ota.phase = phase.to_owned();
            snap.ota.blocks_sent = blocks_sent;
            snap.ota.total_blocks = mm3a_fot::FOT_BLOCKS;
            snap.ota.hold_remaining_ms = hold_ms;
            snap.ota.last_error = err.map(str::to_owned);
            Ok(())
        })
        .unwrap();
}

fn assert_ota_status_idle(state: &StudioState) {
    let ota = state.snapshot().unwrap().ota;
    assert_eq!(ota.phase, "idle");
    assert_eq!(ota.blocks_sent, 0);
    assert_eq!(ota.total_blocks, mm3a_fot::FOT_BLOCKS);
    assert_eq!(ota.hold_remaining_ms, 0);
    assert_eq!(ota.last_error, None);
}

#[tokio::test]
async fn new_round_ota_entrypoints_reset_terminal_status_to_idle() {
    use crate::dto::{BuildPatchFotRequest, PatchProfileId};

    let tmp_dir = unique_temp_dir("w112-terminal-ota-reset");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();
    let fot_path_str = fot_path.display().to_string();

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        tmp_dir.join("out"),
    );

    // 1. completed (1674/1674) -> inspect_fot_file_async 立即复位为 idle
    set_test_ota_status(&state, "completed", mm3a_fot::FOT_BLOCKS, 0, None);
    let rev_before = state.snapshot().unwrap().revision;
    assert!(
        state
            .inspect_fot_file_async(fot_path_str.clone())
            .await
            .unwrap()
            .valid
    );
    assert_ota_status_idle(&state);
    assert!(state.snapshot().unwrap().revision > rev_before);

    // 2. failed (837/1674, last_error) -> run_ota_preflight 立即复位为 idle
    set_test_ota_status(&state, "failed", 837, 0, Some("BLE link dropped"));
    let _ = state.run_ota_preflight(&fot_path_str).await.unwrap();
    assert_ota_status_idle(&state);

    // 3. preview_simulated -> build_offline_patch_fot_async（即便基线校验失败）仍立即复位为 idle
    #[cfg(desktop)]
    {
        set_test_ota_status(&state, "preview_simulated", mm3a_fot::FOT_BLOCKS, 0, None);
        let _ = state
            .build_offline_patch_fot_async(BuildPatchFotRequest {
                profile: PatchProfileId::V2Full,
                baseline_fot_path: fot_path_str.clone(),
                xres_silent_pack: false,
            })
            .await;
        assert_ota_status_idle(&state);
    }

    // 4. 同步 inspect_fot_file 与 build_offline_patch_fot 测试入口同样复位终态
    set_test_ota_status(&state, "completed", mm3a_fot::FOT_BLOCKS, 0, None);
    assert!(state.inspect_fot_file(&fot_path_str).is_ok());
    assert_ota_status_idle(&state);

    set_test_ota_status(&state, "failed", 500, 0, Some("err"));
    let _ = state.build_offline_patch_fot(&BuildPatchFotRequest {
        profile: PatchProfileId::V2Lite,
        baseline_fot_path: fot_path_str.clone(),
        xres_silent_pack: false,
    });
    assert_ota_status_idle(&state);

    // 5. prepare_official_firmware 入口同样复位终态（即便后续无本地缓存或网络不可达）
    let offline_fw_state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        "http://127.0.0.1:1".to_owned(),
    )
    .with_firmware_dir(tmp_dir.join("empty-fw-cache"));
    set_test_ota_status(
        &offline_fw_state,
        "completed",
        mm3a_fot::FOT_BLOCKS,
        0,
        None,
    );
    let _ = offline_fw_state
        .prepare_official_firmware(
            crate::dto_official_firmware::PrepareOfficialFirmwareRequest {
                target_profile: crate::dto::OtaTargetProfile::Stock125,
                xres_silent_pack: false,
                force_redownload: false,
                prefer_latest_stock: false,
            },
        )
        .await;
    assert_ota_status_idle(&offline_fw_state);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn new_round_ota_entrypoints_preserve_active_ota_phases() {
    let tmp_dir = unique_temp_dir("w112-active-ota-preserve");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();
    let fot_path_str = fot_path.display().to_string();

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        tmp_dir.join("out"),
    );

    for (active_phase, sent, hold_ms) in [
        ("handshaking", 0, 0),
        ("streaming", 420, 0),
        ("post_commit_hold", mm3a_fot::FOT_BLOCKS, 4_500),
    ] {
        set_test_ota_status(&state, active_phase, sent, hold_ms, None);
        assert!(!state.reset_terminal_ota_status_if_idle());
        let _ = state.inspect_fot_file_async(fot_path_str.clone()).await;
        let _ = state.run_ota_preflight(&fot_path_str).await;
        let ota = state.snapshot().unwrap().ota;
        assert_eq!(ota.phase, active_phase);
        assert_eq!(ota.blocks_sent, sent);
        assert_eq!(ota.hold_remaining_ms, hold_ms);
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn ota_active_blocks_all_control_and_automation_writes_in_all_three_phases() {
    use crate::automation_runtime::{AutomationRuntime, DesktopEnvironmentProbe, HotkeyAction};

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        unique_temp_dir("w112b-ota-mutex-matrix"),
    );
    let runtime = AutomationRuntime::new(DesktopEnvironmentProbe::detect_current(), None, 0);

    for (active_phase, sent, hold_ms) in [
        ("handshaking", 0, 0),
        ("streaming", 512, 0),
        ("post_commit_hold", mm3a_fot::FOT_BLOCKS, 4_000),
    ] {
        set_test_ota_status(&state, active_phase, sent, hold_ms, None);
        assert!(state.is_ota_active());

        let errs = vec![
            state
                .set_input_source_async(InputSource::Usb)
                .await
                .unwrap_err(),
            state.set_master_volume_async(8, false).await.unwrap_err(),
            state.toggle_mute_async().await.unwrap_err(),
            state
                .set_eq_preset_async(EqPreset::Monitor)
                .await
                .unwrap_err(),
            state
                .apply_peq_bands_async(default_peq_bands(), 0.0, false)
                .await
                .unwrap_err(),
            state
                .clear_bt_pair_and_power_off_async(true)
                .await
                .unwrap_err(),
            runtime
                .execute_hotkey_action(&state, HotkeyAction::ToggleMute)
                .await
                .unwrap_err(),
            runtime
                .evaluate_foreground_process(&state, "cs2", None, Some(1_000))
                .await
                .unwrap_err(),
            state.set_debug_agent_armed_async(true).await.unwrap_err(),
        ];
        for err in errs {
            assert_eq!(
                err.code,
                ErrorCode::OtaInProgressBlocked,
                "phase={active_phase} msg={}",
                err.message
            );
        }
    }

    // DaemonError::Rpc 映射测试：ota_in_progress_blocked / ota_already_in_progress -> OtaInProgressBlocked
    for reason in ["ota_in_progress_blocked", "ota_already_in_progress"] {
        let mapped = CommandError::from(mm3a_daemon::DaemonError::Rpc {
            code: mm3a_daemon::RpcErrorCode::OtaPreflightFailed,
            message: "blocked".to_owned(),
            recoverable: true,
            details: Some(serde_json::json!({ "reason": reason })),
        });
        assert_eq!(mapped.code, ErrorCode::OtaInProgressBlocked);
    }
}

#[tokio::test(start_paused = true)]
async fn concurrent_controller_ota_start_rejects_second_call_with_ota_in_progress_blocked() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};

    let tmp_dir = unique_temp_dir("w112b-concurrent-ota");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    let mock_ble = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    mock_ble.set_input_source_for_test(InputSource::Bluetooth);
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(mock_ble),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        tmp_dir.join("out"),
    );

    let req = StartBleOtaRequest {
        fot_path: fot_path.display().to_string(),
        target_profile: OtaTargetProfile::V2Full,
        safety_checklist: vec![true; 5],
    };

    // 预占锁模拟首条在途 OTA，断言第二条立即返回 OTA_IN_PROGRESS_BLOCKED
    let guard = state.try_acquire_ota_guard().unwrap();
    assert!(state.is_ota_active());
    let second_err = state.start_ble_ff15_ota(&req).await.unwrap_err();
    assert_eq!(second_err.code, ErrorCode::OtaInProgressBlocked);
    drop(guard);
    assert!(!state.is_ota_active());

    // 真实并发双呼 tokio::join!：至少一条必须被原子互斥锁以 OTA_IN_PROGRESS_BLOCKED 拦截
    let (r1, r2) = tokio::join!(
        state.start_ble_ff15_ota(&req),
        state.start_ble_ff15_ota(&req)
    );
    let blocked_count = [r1, r2]
        .iter()
        .filter(|r| matches!(r, Err(e) if e.code == ErrorCode::OtaInProgressBlocked))
        .count();
    assert_eq!(
        blocked_count, 1,
        "并发双呼必须恰有一条被原子 OTA 锁立即拦截"
    );
    assert!(
        !state
            .ota_in_progress
            .load(std::sync::atomic::Ordering::Acquire)
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn import_fot_bytes_validates_and_persists_to_sandbox() {
    let tmp_dir = unique_temp_dir("fot-import-bytes");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let mut state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        tmp_dir.join("out"),
    );
    let fw_dir = tmp_dir.join("firmware");
    state.set_firmware_dir(fw_dir.clone());

    // 1. 非法尺寸拒绝且不写盘
    let err_size = state
        .import_fot_bytes_async("short.fot".to_owned(), vec![1, 2, 3, 4])
        .await
        .unwrap_err();
    assert_eq!(err_size.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&err_size), Some("invalid_size"));
    assert!(!fw_dir.join("imported").exists());

    // 2. 高通误标 1.2.2（E-10）拒绝且不写盘
    let mut fake_qcc = vec![0_u8; 1_701_412];
    fake_qcc[..8].copy_from_slice(mm3a_fot::QUALCOMM_APPUHDR5_MAGIC);
    let err_e10 = state
        .import_fot_bytes_async("MM3A-1.2.2.bin".to_owned(), fake_qcc)
        .await
        .unwrap_err();
    assert_eq!(err_e10.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&err_e10), Some("mislabeled_qualcomm_e10"));
    assert!(!fw_dir.join("imported").exists());

    // 3. 合法 .fot 原子落盘至 firmware_dir/imported/<sha256>.fot 并可被后续预检/校验回读
    let valid_bytes = build_synthetic_stock_fot_for_tests();
    let imported = state
        .import_fot_bytes_async("../evil/MM3A-1.2.5.fot".to_owned(), valid_bytes)
        .await
        .expect("合法 .fot 字节应导入成功并落盘");
    assert!(imported.valid);
    assert_eq!(imported.file_name, "MM3A-1.2.5.fot");
    let imported_path = std::path::PathBuf::from(&imported.path);
    assert!(imported_path.starts_with(fw_dir.join("imported")));
    assert!(imported_path.exists());
    let rechecked = state.inspect_fot_file(&imported.path).unwrap();
    assert!(rechecked.valid);
    assert_eq!(rechecked.sha256, imported.sha256);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn preflight_warns_on_stock125_same_version_reflash_without_blocking() {
    let warnings = crate::services::ota_service::ota_preflight_warnings_for_test(
        Some(FirmwareTrack::Stock125),
        Some("stock-1.2.5"),
    );
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("1.2.5"));
    assert!(warnings[0].contains("E-17"));

    assert_eq!(
        crate::services::ota_service::ota_preflight_warnings_for_test(
            Some(FirmwareTrack::V2Full),
            Some("stock-1.2.5"),
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        crate::services::ota_service::ota_preflight_warnings_for_test(
            Some(FirmwareTrack::Stock125),
            Some("v2-full"),
        ),
        Vec::<String>::new()
    );
}
