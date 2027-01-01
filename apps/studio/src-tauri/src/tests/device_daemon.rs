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

#[cfg(unix)]
async fn assert_daemon_disconnect_broadcasts_offline(
    state: Arc<StudioState>,
    backend: mm3a_daemon::DaemonRpcBackend,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    server_task: tokio::task::JoinHandle<Result<(), mm3a_daemon::DaemonError>>,
    sock_path: &std::path::Path,
) {
    use crate::state::{SnapshotNotifier, run_daemon_event_loop};

    let broadcasts = Arc::new(std::sync::Mutex::new(Vec::<(u64, bool, String)>::new()));
    let broadcasts_clone = Arc::clone(&broadcasts);
    let notifier: SnapshotNotifier = Arc::new(move |snap| {
        if let Ok(mut list) = broadcasts_clone.lock() {
            list.push((snap.revision, snap.connected, snap.transport_mode.clone()));
        }
    });

    let (sub_stop_tx, sub_stop_rx) = tokio::sync::watch::channel(false);
    let state_for_sub = Arc::clone(&state);
    let notifier_for_sub = Arc::clone(&notifier);
    let sub_task = tokio::spawn(async move {
        run_daemon_event_loop(
            backend,
            move || {
                let st = Arc::clone(&state_for_sub);
                let cb = Arc::clone(&notifier_for_sub);
                async move {
                    let _ = st.refresh_snapshot_with_notifier(Some(&cb)).await;
                }
            },
            Some(sub_stop_rx),
        )
        .await;
    });

    tokio::time::sleep(Duration::from_millis(80)).await;
    let rev_before_drop = state.snapshot().unwrap().revision;
    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_file(sock_path);

    let mut saw_disconnected = false;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let current = state.snapshot().unwrap();
        if !current.connected {
            assert_eq!(current.transport_mode, "disconnected");
            assert_eq!(current.firmware_track, FirmwareTrack::Stock125);
            assert!(current.revision > rev_before_drop);
            assert_eq!(current.preferences.theme, StudioTheme::SakuraSky);
            assert_eq!(current.preferences.locale, StudioLocale::EnUs);
            saw_disconnected = true;
            break;
        }
    }
    assert!(
        saw_disconnected,
        "守护进程断开后应自动回退为 Fail-Closed 离线态并保留偏好"
    );
    assert!(
        broadcasts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, c, mode)| !c && mode == "disconnected"),
        "断连回退离线时必须广播 studio://snapshot-updated"
    );
    let _ = sub_stop_tx.send(true);
    let _ = sub_task.await;
}

#[cfg(unix)]
#[tokio::test]
async fn daemon_disconnect_falls_back_fail_closed_and_syncs_eq_peq_and_events() {
    let tmp_dir = unique_temp_dir("daemon-disconnect-sync");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let sock_guard = ShortUdsPath::new("dc");
    let sock_path = sock_guard.path().to_path_buf();

    let transport = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(transport.clone()),
        Some(transport),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let (backend, shutdown_tx, server_task) = spawn_test_daemon_uds(sock_path.clone(), ctrl).await;

    let state = Arc::new(StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend.clone()),
        tmp_dir.join("out"),
    ));
    let _ = state
        .set_visual_preferences_async(VisualPreferencesDto {
            theme: StudioTheme::SakuraSky,
            locale: StudioLocale::EnUs,
            overdrive_unlocked: false,
            pure_monitor_mode: true,
            minimize_to_tray: false,
            launch_at_login: false,
            auto_reconnect_on_wake: true,
            ..VisualPreferencesDto::default()
        })
        .await
        .unwrap();

    let online = state.refresh_snapshot_async().await.unwrap();
    assert!(online.connected && online.transport_mode == "usb_hid+ble_gaia");
    assert_eq!(online.firmware_track, FirmwareTrack::V2Full);

    let after_music = state.set_eq_preset_async(EqPreset::Music).await.unwrap();
    assert_eq!(after_music.eq_preset, EqPreset::Music);
    assert_eq!(after_music.peq_bands, online.peq_bands);
    assert!((after_music.pre_gain_db - online.pre_gain_db).abs() < 1e-4);

    let mut bands = default_peq_bands();
    bands[0].gain_db = 2.0;
    let after_peq = state
        .apply_peq_bands_async(bands, -6.0, false)
        .await
        .unwrap();
    assert_eq!(after_peq.eq_preset, EqPreset::CustomPeq);
    assert!((after_peq.pre_gain_db - (-6.0)).abs() < 0.05);

    assert_daemon_disconnect_broadcasts_offline(
        state,
        backend,
        shutdown_tx,
        server_task,
        &sock_path,
    )
    .await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn daemon_unavailable_falls_back_to_in_process_controller_for_read_and_write() {
    #[cfg(unix)]
    let missing_sock = ShortUdsPath::new("fb");
    #[cfg(unix)]
    let missing_path = missing_sock.path().to_path_buf();
    #[cfg(not(unix))]
    let missing_path = unique_temp_dir("fb-missing").join("missing.sock");

    let unreachable_daemon =
        mm3a_daemon::DaemonRpcBackend::new(missing_path, "mm3a-studio-fallback-test");

    // 1. 纯 USB HID 挂载：daemon 不可达时自动回退进程内控制器读写并回报 "usb_hid"
    let usb_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(usb_mock.clone()),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        Some(unreachable_daemon),
        unique_temp_dir("fb-dual"),
        false,
        false,
    );

    let snap = state.refresh_snapshot_async().await.unwrap();
    assert!(snap.connected);
    assert_eq!(snap.transport_mode, "usb_hid");
    assert_eq!(snap.firmware_track, FirmwareTrack::V2Full);
    assert!(snap.vu.is_some());

    // 二次刷新内容未变化时 revision 保持稳定（避免后台 3s 轮询冗余广播）
    let snap_again = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(snap_again.revision, snap.revision);

    // 经进程内控制器真实写入并回读状态（退 USB 切源会主动卸载 HID，先完成 USB HID 音量写入）
    let after_vol = state.set_master_volume_async(13, false).await.unwrap();
    assert_eq!(after_vol.master_volume, 13);

    // 2. 补挂 BLE 后自动回报双通道 "usb_hid+ble_gaia"
    ctrl.attach_ble(usb_mock.clone()).await;
    let dual_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(dual_snap.connected);
    assert_eq!(dual_snap.transport_mode, "usb_hid+ble_gaia");

    // 3. 拔除 USB 仅剩 BLE 时自动回报 "ble_gaia"，切源仍可经进程内 BLE 控制器成功写入
    ctrl.detach_hid().await;
    let ble_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(ble_snap.connected);
    assert_eq!(ble_snap.transport_mode, "ble_gaia");
    let after_input = state
        .set_input_source_async(InputSource::Optical)
        .await
        .unwrap();
    assert_eq!(after_input.input_source, InputSource::Optical);
    assert_eq!(after_input.transport_mode, "ble_gaia");

    // 4. 全断开后严格保持 Fail-Closed 离线态，写命令返回 DEVICE_NOT_FOUND
    ctrl.detach_ble().await;
    let off_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(!off_snap.connected);
    assert_eq!(off_snap.transport_mode, "disconnected");
    let write_err = state
        .set_input_source_async(InputSource::Aux)
        .await
        .unwrap_err();
    assert_eq!(write_err.code, ErrorCode::DeviceNotFound);
}

#[cfg(unix)]
#[tokio::test]
async fn daemon_online_takes_priority_and_releases_in_process_controller_handles() {
    let sock_guard = ShortUdsPath::new("prio");
    let sock_path = sock_guard.path().to_path_buf();
    let backend_endpoint =
        mm3a_daemon::DaemonRpcBackend::new(&sock_path, "mm3a-studio-priority-test");

    // 进程内控制器先持有 Stock125 USB HID 句柄（模拟用户未启动 daemon 时直连状态）
    let local_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::Stock125,
    ));
    let local_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(local_mock),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&local_ctrl)),
        Some(backend_endpoint),
        unique_temp_dir("prio-handoff"),
        false,
        false,
    );

    let direct_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(direct_snap.connected);
    assert_eq!(direct_snap.transport_mode, "usb_hid");
    assert_eq!(direct_snap.firmware_track, FirmwareTrack::Stock125);
    assert_eq!(local_ctrl.transport_status().await, (true, false));

    // 启动运行在 V2Debug 上的真实 DaemonServer UDS
    let daemon_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Debug,
    ));
    let daemon_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(daemon_mock.clone()),
        Some(daemon_mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let (_backend, shutdown_tx, server_task) =
        spawn_test_daemon_uds(sock_path.clone(), daemon_ctrl).await;

    // 再次刷新：必须优先切换至 daemon 托管的真实传输模式，并立即释放进程内控制器句柄防止争抢 HID
    let daemon_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(daemon_snap.connected);
    assert_eq!(daemon_snap.transport_mode, "usb_hid+ble_gaia");
    assert_eq!(daemon_snap.firmware_track, FirmwareTrack::V2Debug);
    assert_eq!(
        local_ctrl.transport_status().await,
        (false, false),
        "切换至 mm3a-daemon 时必须先释放进程内 HID/BLE 句柄避免争抢"
    );

    // 写命令经由 daemon 成功路由
    let after_src = state
        .set_input_source_async(InputSource::Coax)
        .await
        .unwrap();
    assert_eq!(after_src.input_source, InputSource::Coax);

    // 关闭 daemon 后，刷新回到 Fail-Closed 离线态
    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_file(&sock_path);

    let offline_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(!offline_snap.connected);
    assert_eq!(offline_snap.transport_mode, "disconnected");
}

#[tokio::test]
async fn preview_mode_survives_background_refresh_and_user_refresh_restores_hardware() {
    #[cfg(unix)]
    let missing_sock = ShortUdsPath::new("prev");
    #[cfg(unix)]
    let missing_path = missing_sock.path().to_path_buf();
    #[cfg(not(unix))]
    let missing_path = unique_temp_dir("prev-missing").join("missing.sock");

    let unreachable_daemon =
        mm3a_daemon::DaemonRpcBackend::new(missing_path, "mm3a-studio-preview-test");
    let stock_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::Stock125,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(stock_mock),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        Some(unreachable_daemon),
        unique_temp_dir("prev-iso"),
        true,
        false,
    );

    // 1. 初始探测连接真机 Stock125
    let hw_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(hw_snap.connected);
    assert_eq!(hw_snap.transport_mode, "usb_hid");
    assert_eq!(hw_snap.firmware_track, FirmwareTrack::Stock125);

    // 2. 开发态手动切入 V2Debug 预览轨
    let preview_snap = state
        .set_firmware_track_preview(FirmwareTrack::V2Debug)
        .unwrap();
    assert_eq!(preview_snap.firmware_track, FirmwareTrack::V2Debug);
    assert!(preview_snap.transport_mode.starts_with("preview_"));

    // 3. 后台轮询（refresh_snapshot_async）不得覆盖手动预览轨
    let after_bg = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(after_bg.firmware_track, FirmwareTrack::V2Debug);
    assert!(after_bg.transport_mode.starts_with("preview_"));

    // 4. 用户显式点击「立即重试连接 / 刷新设备」后退出预览覆写并恢复真机状态
    let restored = state.refresh_snapshot_for_user_request(None).await.unwrap();
    assert!(restored.connected);
    assert_eq!(restored.transport_mode, "usb_hid");
    assert_eq!(restored.firmware_track, FirmwareTrack::Stock125);
}

#[cfg(desktop)]
#[tokio::test]
async fn cached_daemon_reachable_routes_without_ping_and_falls_back_on_rpc_failure() {
    let missing_path = unique_temp_dir("cached-daemon-fallback").join("missing.sock");
    let unreachable_daemon =
        mm3a_daemon::DaemonRpcBackend::new(missing_path, "mm3a-studio-cached-route-test");

    let usb_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(usb_mock),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        Some(unreachable_daemon),
        unique_temp_dir("cached-route-out"),
        false,
        false,
    );

    // 1. 初始探测将 daemon_reachable 缓存为 false，随后高频写入直接路由至进程内控制器（零 ping）。
    let snap = state.refresh_snapshot_async().await.unwrap();
    assert!(snap.connected);
    assert_eq!(snap.transport_mode, "usb_hid");
    assert!(!state.is_daemon_reachable());

    let vol_direct = state.set_master_volume_async(10, false).await.unwrap();
    assert_eq!(vol_direct.master_volume, 10);
    assert!(!state.is_daemon_reachable());

    // 2. 模拟 daemon 曾在线后突然崩溃（daemon_reachable=true 但 socket 不可达）：
    //    写命令必须立即清零 daemon_reachable 并透明回退至进程内 Mm3aController 成功落效。
    state.set_daemon_reachable(true);
    assert!(state.is_daemon_reachable());

    let vol_fallback = state.set_master_volume_async(14, false).await.unwrap();
    assert_eq!(vol_fallback.master_volume, 14);
    assert!(
        !state.is_daemon_reachable(),
        "守护进程 RPC 失败后必须立即清零 daemon_reachable 原子缓存"
    );
}

#[tokio::test]
async fn user_control_write_triggers_background_poll_backoff_window() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let before_ms = mm3a_core::session::last_user_control_op_ms();

    let updated = state.set_master_volume_async(9, false).await.unwrap();
    assert_eq!(updated.master_volume, 9);

    let after_ms = mm3a_core::session::last_user_control_op_ms();
    assert!(after_ms >= before_ms);
    assert!(after_ms > 0);
    assert!(mm3a_core::session::should_backoff_background_poll());
}

#[tokio::test]
async fn absolute_and_relative_volume_respect_persist_and_unmute_on_up() {
    // 1. 真实控制器接线校验：绝对音量 persist=false 零落盘，persist=true 写 NVRAM 开机默认音量且保持静音态
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        unique_temp_dir("vol-abs-rel-ctrl"),
    );
    let _ = state.refresh_snapshot_async().await.unwrap();

    let temp_vol = state.set_master_volume_async(9, false).await.unwrap();
    assert_eq!(temp_vol.master_volume, 9);
    assert!(!temp_vol.muted);
    assert_eq!(mock.nvram_master_vol(), None);

    let persisted_vol = state.set_master_volume_async(7, true).await.unwrap();
    assert_eq!(persisted_vol.master_volume, 7);
    assert_eq!(mock.nvram_master_vol(), Some(7));

    // 静音状态下执行持久保存绝对音量，保持静音态不被意外解除，仅持久化挡位
    let muted = state.toggle_mute_async().await.unwrap();
    assert!(muted.muted);
    let persisted_while_muted = state.set_master_volume_async(10, true).await.unwrap();
    assert_eq!(persisted_while_muted.master_volume, 10);
    assert!(persisted_while_muted.muted);
    assert_eq!(mock.nvram_master_vol(), Some(10));

    // 相对步进 unmute_on_up=false 时，静音态调大音量仅递增挡位并保持静音
    let step_up_keep_mute = state.step_master_volume_async(2, false).await.unwrap();
    assert_eq!(step_up_keep_mute.master_volume, 12);
    assert!(step_up_keep_mute.muted);
    // 相对步进纯临时，不覆盖已保存的开机默认音量
    assert_eq!(mock.nvram_master_vol(), Some(10));

    // 相对步进 unmute_on_up=true 时，静音态调大音量自动解除静音
    let step_up_unmute = state.step_master_volume_async(1, true).await.unwrap();
    assert_eq!(step_up_unmute.master_volume, 13);
    assert!(!step_up_unmute.muted);

    // 2. 预览模式镜像同样语义
    let preview = StudioState::with_track(FirmwareTrack::V2Full);
    let _ = preview.set_master_volume_async(8, false).await.unwrap();
    let preview_muted = preview.toggle_mute_async().await.unwrap();
    assert!(preview_muted.muted);
    let preview_keep_mute = preview.step_master_volume_async(2, false).await.unwrap();
    assert_eq!(preview_keep_mute.master_volume, 10);
    assert!(preview_keep_mute.muted);
    let preview_unmute = preview.step_master_volume_async(1, true).await.unwrap();
    assert_eq!(preview_unmute.master_volume, 11);
    assert!(!preview_unmute.muted);
}

#[tokio::test]
async fn tracing_emits_structured_logs_for_studio_and_mm3a_core_under_rust_log_filter() {
    use mm3a_community::InMemoryCredentialStore;
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::InMemoryMockTransport;
    use std::io;
    use std::sync::{Arc, Mutex};
    use tracing_subscriber::fmt::MakeWriter;

    #[derive(Clone, Default)]
    struct SharedLogBuffer(Arc<Mutex<Vec<u8>>>);

    struct SharedLogWriter(Arc<Mutex<Vec<u8>>>);

    impl io::Write for SharedLogWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if let Ok(mut guard) = self.0.lock() {
                guard.extend_from_slice(buf);
            }
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for SharedLogBuffer {
        type Writer = SharedLogWriter;

        fn make_writer(&'a self) -> Self::Writer {
            SharedLogWriter(Arc::clone(&self.0))
        }
    }

    let buffer = SharedLogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("info,mm3a_core=debug"))
        .with_ansi(false)
        .with_writer(buffer.clone())
        .finish();
    let dispatch = tracing::Dispatch::new(subscriber);

    let mock_transport = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock_transport.clone()),
        Some(mock_transport),
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends_and_prefs(
        Arc::new(InMemoryPreferenceStore::default()),
        None,
        Arc::new(InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        unique_temp_dir("w86a-tracing-test"),
        false,
        false,
    );

    let dispatch_guard = tracing::dispatcher::set_default(&dispatch);
    let _ = ctrl.probe_capabilities().await.expect("probe capabilities");
    let _ = state
        .set_input_source_async(InputSource::Usb)
        .await
        .expect("set input source");
    let _ = state
        .set_debug_agent_armed_async(true)
        .await
        .expect("arm debug agent");
    drop(dispatch_guard);

    let output = String::from_utf8(buffer.0.lock().expect("lock log buffer").clone())
        .expect("utf-8 tracing output");

    assert!(
        output.contains("mm3a-core 能力探测完成") || output.contains("开始 USB HID 固件轨道探测"),
        "expected mm3a_core debug log, got:\n{output}"
    );
    assert!(
        output.contains("收到输入源切换请求") && output.contains("切换调试代理武装状态"),
        "expected mm3a_studio_lib info logs, got:\n{output}"
    );
}

#[cfg(all(desktop, unix))]
#[tokio::test]
async fn set_usb_keepalive_async_propagates_daemon_decode_error_without_local_fallback() {
    use mm3a_protocol::V2_FLAG_USB_KEEPALIVE;
    use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
    use tokio::net::UnixListener;

    let tmp_dir = unique_temp_dir("keepalive-bad-json");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let sock_guard = ShortUdsPath::new("ka");
    let sock_path = sock_guard.path().to_path_buf();
    let listener = UnixListener::bind(&sock_path).unwrap();

    // 启动伪造守护进程：对 device.set_boot_config 返回缺少 BootConfig 字段的畸形结果
    let server = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await {
            let (reader, mut writer) = stream.into_split();
            let mut lines = BufReader::new(reader).lines();
            if let Ok(Some(line)) = lines.next_line().await {
                let req: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
                let req_id = req.get("id").cloned().unwrap_or(serde_json::json!(1));
                let malformed_resp = serde_json::json!({
                    "id": req_id,
                    "ok": true,
                    "revision": 2,
                    "result": { "unexpected": "not_a_boot_config" }
                });
                let mut payload = serde_json::to_string(&malformed_resp).unwrap();
                payload.push('\n');
                let _ = writer.write_all(payload.as_bytes()).await;
                let _ = writer.flush().await;
            }
        }
    });

    let backend = mm3a_daemon::DaemonRpcBackend::new(&sock_path, "mm3a-studio-keepalive-test");
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend),
        tmp_dir.join("out"),
    );

    let flags_before = state.snapshot().unwrap().boot_config.v2_flags;
    assert_eq!(flags_before & V2_FLAG_USB_KEEPALIVE, 0);

    let err = state
        .set_usb_keepalive_async(true, true)
        .await
        .expect_err("畸形 BootConfig 响应严禁静默回退本地 bit");
    assert_eq!(err.code, ErrorCode::ProtocolError);
    assert_eq!(
        err.details
            .as_ref()
            .and_then(|d| d.get("reason"))
            .and_then(serde_json::Value::as_str),
        Some("daemon_rpc_protocol_error")
    );
    assert_eq!(
        state.snapshot().unwrap().boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE,
        0,
        "解码失败后不得静默篡改本地 v2_flags"
    );

    let _ = server.await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[cfg(unix)]
#[tokio::test]
async fn refresh_from_daemon_short_circuits_during_input_switch_grace_window_without_poll_storm() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mm3a_transport::{
        BoxFuture, HidTransport, InMemoryMockTransport, PhysicalDeviceIdentity, TransportError,
    };

    struct CountingHid {
        inner: InMemoryMockTransport,
        io_ops: AtomicUsize,
    }

    impl HidTransport for CountingHid {
        fn write_report<'a>(
            &'a self,
            report: &'a [u8; 64],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            self.io_ops.fetch_add(1, Ordering::AcqRel);
            HidTransport::write_report(&self.inner, report)
        }

        fn read_report(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; 64]>, TransportError>> {
            self.io_ops.fetch_add(1, Ordering::AcqRel);
            HidTransport::read_report(&self.inner, timeout_ms)
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            HidTransport::identity(&self.inner)
        }
    }

    let tmp_dir = unique_temp_dir("w132b-daemon-quiet");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let sock_guard = ShortUdsPath::new("dq");
    let sock_path = sock_guard.path().to_path_buf();

    let hid = Arc::new(CountingHid {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        io_ops: AtomicUsize::new(0),
    });
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(hid.clone()),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let (backend, shutdown_tx, server_task) =
        spawn_test_daemon_uds(sock_path.clone(), Arc::clone(&ctrl)).await;

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend),
        tmp_dir.join("out"),
    );

    let online = state.refresh_snapshot_async().await.unwrap();
    assert!(online.connected && online.transport_mode == "usb_hid");

    // 经守护进程切源：自动武装切源宽限期，后续连续 refresh_from_daemon 必须短路返回缓存，零硬件轮询风暴。
    let switched = state
        .set_input_source_async(InputSource::Optical)
        .await
        .unwrap();
    assert_eq!(switched.input_source, InputSource::Optical);
    assert!(state.is_in_input_switch_grace_window());

    let ops_after_switch = hid.io_ops.load(Ordering::Acquire);
    for _ in 0..3 {
        let cached = state.refresh_snapshot_async().await.unwrap();
        assert!(cached.connected);
        assert_eq!(cached.input_source, InputSource::Optical);
    }
    assert_eq!(
        hid.io_ops.load(Ordering::Acquire),
        ops_after_switch,
        "切源静默保护窗内的 refresh_from_daemon 必须直接返回乐观缓存，零新增守护进程/硬件轮询"
    );

    // 宽限期到期且守护进程侧真实无链路后，刷新必须立即 Fail-Closed 收敛为离线态。
    state.set_input_switch_grace_window_for_test(0);
    ctrl.detach_hid().await;
    let offline = state.refresh_snapshot_async().await.unwrap();
    assert!(!offline.connected);
    assert_eq!(offline.transport_mode, "disconnected");

    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
