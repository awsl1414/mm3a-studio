//! 真实 Unix Domain Socket 多客户端并发集成测试。
//!
//! 覆盖：
//! - UDS 权限强制 `0600`、陈旧 socket 清理与优雅退出后自动删除；
//! - ≥ 2 个并发客户端同时连接执行 `daemon.ping`/`status` 与设备写操作；
//! - 乐观并发 `expectedRevision` 冲突检测；
//! - 原厂 `Stock125` Flash 磨损防护拦截（`FLASH_PROTECTION_BLOCKED`）；
//! - `HID 0x05`（`device.clear_bt_pair_and_power_off`）未确认拒绝与显式确认放行；
//! - `ACM8625S` 分频相位护栏拦截与合法受控写入放行；
//! - `events.subscribe` 实时事件广播推送接收。

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mm3a_core::{
    ACM8625S_ADDR_MASTER_RIGHT, AcmI2cReadRequest, AcmI2cWriteRequest, ControllerTiming,
    Mm3aController, PreGainWritePurpose, RamSnapshotRegion,
};
use mm3a_daemon::{
    DaemonClient, DaemonConfig, DaemonError, DaemonRpcBackend, DaemonRuntime, DaemonServer,
    EventTopic, RpcErrorCode, RpcMethod,
};
use mm3a_protocol::{FirmwareTrack, FrPoint, InputSource, TargetCurveProfile};
use mm3a_transport::InMemoryMockTransport;
use serde_json::json;
use tokio::sync::watch;
use tokio::task::JoinHandle;

static SOCKET_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_socket_path(tag: &str) -> PathBuf {
    let id = SOCKET_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("mm3a-d-{}-{tag}-{id}.sock", std::process::id()))
}

async fn spawn_daemon(
    endpoint: PathBuf,
    track: FirmwareTrack,
) -> (
    watch::Sender<bool>,
    JoinHandle<Result<(), DaemonError>>,
    Arc<DaemonRuntime>,
) {
    let mock = Arc::new(InMemoryMockTransport::new(track));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        ControllerTiming::fast_for_tests(),
    ));
    ctrl.probe_capabilities().await.unwrap();

    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: endpoint.clone(),
            max_clients: 16,
        },
        ctrl,
    ));
    let server = DaemonServer::new(Arc::clone(&runtime));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let handle = tokio::spawn(async move { server.serve_until(shutdown_rx).await });

    wait_for_socket(&endpoint).await;
    (shutdown_tx, handle, runtime)
}

async fn wait_for_socket(endpoint: &Path) {
    for _ in 0..100 {
        if endpoint.exists() && tokio::net::UnixStream::connect(endpoint).await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("守护进程 socket 未在预期时间内就绪：{}", endpoint.display());
}

#[tokio::test]
async fn uds_0600_stale_cleanup_multi_client_revision_conflict_and_broadcast() {
    let socket_path = unique_socket_path("v2full");
    std::fs::write(&socket_path, b"stale").unwrap();

    let (shutdown_tx, handle, _runtime) =
        spawn_daemon(socket_path.clone(), FirmwareTrack::V2Full).await;

    let mode = std::fs::metadata(&socket_path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "UDS 权限必须为 0600，实际为 {mode:o}");

    let mut subscriber = DaemonClient::connect(&socket_path, "studio-main")
        .await
        .unwrap();
    assert!(
        subscriber
            .subscribe(&[
                EventTopic::DeviceSnapshotUpdated,
                EventTopic::DeviceVuTelemetry,
            ])
            .await
            .unwrap()
            .ok
    );

    let mut client_a = DaemonClient::connect(&socket_path, "mm3a-cli")
        .await
        .unwrap();
    let mut client_b = DaemonClient::connect(&socket_path, "studio-popover")
        .await
        .unwrap();

    let (ping_a, status_b) = tokio::join!(
        client_a.call(RpcMethod::DaemonPing, json!({}), None),
        client_b.call(RpcMethod::DaemonStatus, json!({}), None),
    );
    let initial_rev = ping_a.unwrap().revision;
    assert!(status_b.unwrap().ok);

    let vol_rsp = client_a
        .call(
            RpcMethod::DeviceSetMasterVolume,
            json!({ "volume": 12, "mute": false }),
            Some(initial_rev),
        )
        .await
        .unwrap();
    assert!(vol_rsp.ok);
    assert_eq!(vol_rsp.revision, initial_rev + 1);

    let evt = tokio::time::timeout(Duration::from_secs(2), subscriber.next_event())
        .await
        .expect("等待事件推送超时")
        .unwrap()
        .expect("应收到 snapshot_updated 事件");
    assert_eq!(evt.topic, EventTopic::DeviceSnapshotUpdated);
    assert_eq!(evt.revision, vol_rsp.revision);
    assert_eq!(evt.payload["master_volume"], json!(12));

    // 客户端 B 携带过期 expectedRevision 发起写请求必须被拒绝。
    let stale_rsp = client_b
        .call(
            RpcMethod::DeviceSetMonoDownmix,
            json!({ "enabled": true }),
            Some(initial_rev),
        )
        .await
        .unwrap();
    assert!(!stale_rsp.ok);
    assert_eq!(stale_rsp.error.unwrap().code, RpcErrorCode::InvalidArgs);

    let mono_rsp = client_b
        .call(
            RpcMethod::DeviceSetMonoDownmix,
            json!({ "enabled": true }),
            Some(vol_rsp.revision),
        )
        .await
        .unwrap();
    assert!(mono_rsp.ok);
    assert_eq!(mono_rsp.result.unwrap()["enabled"], json!(true));

    drop(client_a);
    drop(client_b);
    drop(subscriber);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
    assert!(!socket_path.exists(), "优雅退出后应自动清理 socket 文件");
}

#[tokio::test]
async fn uds_enforces_hid_0x05_confirmation_v21_balance_and_blocks_forbidden_methods() {
    let socket_path = unique_socket_path("v2full-safety");
    let (shutdown_tx, handle, _) = spawn_daemon(socket_path.clone(), FirmwareTrack::V2Full).await;

    let mut client = DaemonClient::connect(&socket_path, "mm3a-cli")
        .await
        .unwrap();

    let bal_rsp = client
        .call(
            RpcMethod::DeviceSetLrBalance,
            json!({
                "leftAttenuationDb": -1.5,
                "rightAttenuationDb": -0.25,
                "persist": true
            }),
            None,
        )
        .await
        .unwrap();
    assert!(bal_rsp.ok);

    // 未确认 HID 0x05 清配对关机必须被拒绝，显式 confirmed=true 放行。
    let unconfirmed = client
        .call(
            RpcMethod::DeviceClearBtPairAndPowerOff,
            json!({ "confirmed": false }),
            None,
        )
        .await
        .unwrap();
    assert!(!unconfirmed.ok);
    assert_eq!(unconfirmed.error.unwrap().code, RpcErrorCode::InvalidArgs);

    let confirmed = client
        .call(
            RpcMethod::DeviceClearBtPairAndPowerOff,
            json!({ "confirmed": true }),
            None,
        )
        .await
        .unwrap();
    assert!(confirmed.ok);

    // 永久封锁未登记方法与 HID 0x3A / MSC 0xF0。
    let forbidden = client
        .send_raw_line(
            r#"{"schemaVersion":"1.0.0","kind":"request","id":999,"method":"ota.usb_hid_0x3a","params":{}}"#,
        )
        .await
        .unwrap();
    assert!(!forbidden.ok);
    assert_eq!(forbidden.error.unwrap().code, RpcErrorCode::InvalidArgs);

    drop(client);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn stock125_flash_wear_guard_and_autoeq_apo_over_uds() {
    let stock_sock = unique_socket_path("stock125");
    let (stock_tx, stock_handle, _) =
        spawn_daemon(stock_sock.clone(), FirmwareTrack::Stock125).await;

    let backend = DaemonRpcBackend::new(&stock_sock, "test-stock-client");
    let flash_err = backend
        .set_pre_gain(-6.0, PreGainWritePurpose::InteractiveVolume, None)
        .await
        .unwrap_err();
    assert!(matches!(
        flash_err,
        DaemonError::Rpc {
            code: RpcErrorCode::FlashProtectionBlocked,
            ..
        }
    ));

    // 原厂 Stock125 下 set_master_volume 与 set_mute 同样必须统一返回 FLASH_PROTECTION_BLOCKED。
    let vol_err = backend.set_master_volume(10, None, None).await.unwrap_err();
    assert!(matches!(
        vol_err,
        DaemonError::Rpc {
            code: RpcErrorCode::FlashProtectionBlocked,
            ..
        }
    ));
    let mute_err = backend
        .call_value(RpcMethod::DeviceSetMute, json!({ "muted": true }), None)
        .await
        .unwrap_err();
    assert!(matches!(
        mute_err,
        DaemonError::Rpc {
            code: RpcErrorCode::FlashProtectionBlocked,
            ..
        }
    ));

    let v21_err = backend
        .set_lr_balance(-1.0, 0.0, true, None)
        .await
        .unwrap_err();
    assert!(matches!(
        v21_err,
        DaemonError::Rpc {
            code: RpcErrorCode::UnsupportedCapability,
            ..
        }
    ));

    let curve: Vec<FrPoint> = (0..12)
        .map(|i| FrPoint {
            freq_hz: 50.0 * 1.5_f64.powi(i),
            spl_db: if i == 2 { 80.0 } else { 74.0 },
        })
        .collect();
    let autoeq_res = backend
        .solve_autoeq(&curve, TargetCurveProfile::Monitor, 48_000.0, 6.0)
        .await
        .unwrap();
    assert!(autoeq_res["recommendedPreGainDb"].as_f64().unwrap() <= 0.0);

    let imported = backend
        .import_apo("Preamp: +4.0 dB\nFilter 1: ON PK Fc 120 Hz Gain 3.0 dB Q 1.5\n")
        .await
        .unwrap();
    assert!(imported.safe_pre_gain_db <= 0.0);

    let _ = stock_tx.send(true);
    stock_handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn v2debug_acm_crossover_guard_and_ram_snapshot_over_uds() {
    let debug_sock = unique_socket_path("v2debug");
    let (debug_tx, debug_handle, _) =
        spawn_daemon(debug_sock.clone(), FirmwareTrack::V2Debug).await;

    let backend = DaemonRpcBackend::new(&debug_sock, "test-debug-client");
    let (rev, track, _caps) = backend.probe().await.unwrap();
    assert_eq!(track, FirmwareTrack::V2Debug);
    assert!(rev >= 1);

    // 尝试单独反相 Ch1 高音混音器（Page 0x04: 0x20..0x27）必须被护栏拦截。
    let bad_phase_req = AcmI2cWriteRequest {
        chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
        page: 0x04,
        reg: 0x20,
        data: vec![0xFF, 0x4B, 0x31, 0xF8],
        acknowledge_crossover_guard: true,
    };
    assert!(matches!(
        backend.debug_acm_i2c_write(&bad_phase_req, None).await,
        Err(DaemonError::Rpc {
            code: RpcErrorCode::InvalidArgs,
            ..
        })
    ));

    // 尝试抬高 Page 0x05 保护 DRC 阈值必须被护栏拦截。
    let bad_drc_req = AcmI2cWriteRequest {
        chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
        page: 0x05,
        reg: 0x4C,
        data: vec![0x00, 0x7F, 0xFF, 0xFF],
        acknowledge_crossover_guard: true,
    };
    assert!(matches!(
        backend.debug_acm_i2c_write(&bad_drc_req, None).await,
        Err(DaemonError::Rpc {
            code: RpcErrorCode::InvalidArgs,
            ..
        })
    ));

    // 合法的 Page 0x04: 0x7C..0x83 同步 0 dB 平衡写入必须放行并审计，且可经 debug.acm_i2c_read 读回。
    let good_data = vec![0x00, 0x80, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00];
    let good_req = AcmI2cWriteRequest {
        chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
        page: 0x04,
        reg: 0x7C,
        data: good_data.clone(),
        acknowledge_crossover_guard: true,
    };
    let (_new_rev, wr) = backend.debug_acm_i2c_write(&good_req, None).await.unwrap();
    assert_eq!(wr.bytes_written, 8);
    assert!(wr.audited);

    let rd = backend
        .debug_acm_i2c_read(AcmI2cReadRequest {
            chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
            page: 0x04,
            reg: 0x7C,
            len: 8,
        })
        .await
        .unwrap();
    assert_eq!(rd.data, good_data);

    let ram = backend
        .debug_ram_snapshot(&[RamSnapshotRegion::SysState, RamSnapshotRegion::VuMeters])
        .await
        .unwrap();
    assert_eq!(ram.track, FirmwareTrack::V2Debug);
    assert_eq!(ram.regions.len(), 2);

    let (_src_rev, src_res) = backend
        .set_input_source(InputSource::Optical, None)
        .await
        .unwrap();
    assert_eq!(src_res["applied"], json!(true));

    let _ = debug_tx.send(true);
    debug_handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn device_list_reports_exact_hid_and_ble_connected_flags() {
    let sock = unique_socket_path("devlist");
    let (shutdown_tx, handle, runtime) = spawn_daemon(sock.clone(), FirmwareTrack::V2Full).await;
    let backend = DaemonRpcBackend::new(&sock, "test-devlist-client");

    // 1. USB HID + BLE 同时在线。
    let (_, list_dual) = backend
        .call_value(RpcMethod::DeviceList, json!({}), None)
        .await
        .unwrap();
    assert_eq!(list_dual["devices"].as_array().unwrap().len(), 1);
    assert_eq!(list_dual["devices"][0]["hidConnected"], json!(true));
    assert_eq!(list_dual["devices"][0]["bleConnected"], json!(true));

    // 2. 模拟物理拔出 USB-C 线，仅剩 BLE 在线（满足安全 OTA 前置条件）。
    runtime.controller().detach_hid().await;
    let (_, list_ble) = backend
        .call_value(RpcMethod::DeviceList, json!({}), None)
        .await
        .unwrap();
    assert_eq!(list_ble["devices"].as_array().unwrap().len(), 1);
    assert_eq!(list_ble["devices"][0]["hidConnected"], json!(false));
    assert_eq!(list_ble["devices"][0]["bleConnected"], json!(true));

    // 3. 全部断开时返回空列表（Fail-Closed）。
    runtime.controller().detach_ble().await;
    let (_, list_empty) = backend
        .call_value(RpcMethod::DeviceList, json!({}), None)
        .await
        .unwrap();
    assert_eq!(list_empty["devices"].as_array().unwrap().len(), 0);

    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn concurrent_dual_writes_same_expected_revision_allow_one_and_reject_one_with_conflict() {
    let sock = unique_socket_path("concurrent-rev");
    let (shutdown_tx, handle, _runtime) = spawn_daemon(sock.clone(), FirmwareTrack::V2Full).await;

    let mut client_a = DaemonClient::connect(&sock, "client-a").await.unwrap();
    let mut client_b = DaemonClient::connect(&sock, "client-b").await.unwrap();
    let base_rev = client_a
        .call(RpcMethod::DaemonPing, json!({}), None)
        .await
        .unwrap()
        .revision;

    // 两个客户端携带完全相同的 expectedRevision 并发发起写请求：
    // write_lock 必须保证恰好 1 个成功推进 revision，另 1 个失败并报 revision_conflict。
    let (rsp_a, rsp_b) = tokio::join!(
        client_a.call(
            RpcMethod::DeviceSetMasterVolume,
            json!({ "volume": 11, "mute": false }),
            Some(base_rev),
        ),
        client_b.call(
            RpcMethod::DeviceSetMasterVolume,
            json!({ "volume": 14, "mute": false }),
            Some(base_rev),
        ),
    );
    let rsp_a = rsp_a.unwrap();
    let rsp_b = rsp_b.unwrap();

    let (ok_rsp, err_rsp) = match (rsp_a.ok, rsp_b.ok) {
        (true, false) => (rsp_a, rsp_b),
        (false, true) => (rsp_b, rsp_a),
        other => panic!("并发双写同 expectedRevision 必须恰好 1 成功 1 失败，实际为 {other:?}"),
    };
    assert_eq!(ok_rsp.revision, base_rev + 1);
    let err = err_rsp.error.expect("失败响应必含 error 对象");
    assert_eq!(err.code, RpcErrorCode::InvalidArgs);
    assert_eq!(
        err.details.as_ref().and_then(|d| d.get("reason")),
        Some(&json!("revision_conflict"))
    );

    drop(client_a);
    drop(client_b);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn ota_preflight_and_start_synchronously_reject_hid_attached_even_when_usb_disconnected_claimed()
 {
    let sock = unique_socket_path("ota-hid-guard");
    let (shutdown_tx, handle, runtime) = spawn_daemon(sock.clone(), FirmwareTrack::Stock125).await;

    let fot_path =
        std::env::temp_dir().join(format!("mm3a-d-ota-guard-{}.fot", std::process::id()));
    let receipt_path = std::env::temp_dir().join(format!(
        "mm3a-d-ota-guard-receipt-{}.json",
        std::process::id()
    ));
    std::fs::write(&fot_path, mm3a_fot::build_default_synthetic_fot()).unwrap();

    let mut client = DaemonClient::connect(&sock, "ota-guard-test")
        .await
        .unwrap();
    let params = json!({
        "fotPath": fot_path,
        "currentSource": "Bluetooth",
        "usbCableDisconnected": true,
        "acPowerStable": true,
        "receiptPath": receipt_path,
    });

    // 1. HID 句柄仍在线时，即使请求伪报 usbCableDisconnected=true，ota.preflight 与 ota.start 都必须立即同步拒绝！
    let preflight_rsp = client
        .call(RpcMethod::OtaPreflight, params.clone(), None)
        .await
        .unwrap();
    assert!(!preflight_rsp.ok);
    let pf_err = preflight_rsp.error.unwrap();
    assert_eq!(pf_err.code, RpcErrorCode::OtaPreflightFailed);
    assert_eq!(
        pf_err.details.as_ref().and_then(|d| d.get("reason")),
        Some(&json!("usb_still_connected"))
    );

    let start_rsp = client
        .call(RpcMethod::OtaStart, params.clone(), None)
        .await
        .unwrap();
    assert!(!start_rsp.ok);
    let st_err = start_rsp.error.unwrap();
    assert_eq!(st_err.code, RpcErrorCode::OtaPreflightFailed);
    assert_eq!(
        st_err.details.as_ref().and_then(|d| d.get("reason")),
        Some(&json!("usb_still_connected"))
    );
    // 失败后 RAII 守卫必须回滚 in_progress=false，不残留锁死状态。
    assert!(!runtime.is_ota_in_progress());

    // 2. 拔除 HID 但同时也断开 BLE 时，同样必须同步报 OTA_PREFLIGHT_FAILED (ble_not_connected)。
    runtime.controller().detach_hid().await;
    runtime.controller().detach_ble().await;
    let no_ble_pf = client
        .call(RpcMethod::OtaPreflight, params.clone(), None)
        .await
        .unwrap();
    assert!(!no_ble_pf.ok);
    let no_ble_err = no_ble_pf.error.unwrap();
    assert_eq!(no_ble_err.code, RpcErrorCode::OtaPreflightFailed);
    assert_eq!(
        no_ble_err.details.as_ref().and_then(|d| d.get("reason")),
        Some(&json!("ble_not_connected"))
    );

    let _ = std::fs::remove_file(&fot_path);
    let _ = std::fs::remove_file(&receipt_path);
    let _ = std::fs::remove_file(&receipt_path);
    drop(client);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn uds_parent_dir_is_0700_and_sleep_timeout_dispatches_to_hardware() {
    let id = SOCKET_COUNTER.fetch_add(1, Ordering::Relaxed);
    let parent_dir =
        std::env::temp_dir().join(format!("mm3a-d-private-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&parent_dir);
    let sock = parent_dir.join("mm3a-daemon.sock");

    let (shutdown_tx, handle, _runtime) = spawn_daemon(sock.clone(), FirmwareTrack::V2Full).await;
    let dir_mode = std::fs::metadata(&parent_dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        dir_mode, 0o700,
        "自建 UDS 父目录必须为 0700，实际为 {dir_mode:o}"
    );

    let backend = DaemonRpcBackend::new(&sock, "test-sleep-client");
    let (_, res) = backend.set_auto_sleep(true, Some(900), None).await.unwrap();
    assert_eq!(res["timeoutSec"], json!(900));
    assert_eq!(res["timeoutAppliedViaHid"], json!(true));
    assert_eq!(res["snapshot"]["sleep"]["auto_sleep_enabled"], json!(true));
    assert_eq!(res["snapshot"]["sleep"]["timeout_sec"], json!(900));

    let (_, snap) = backend.snapshot().await.unwrap();
    assert_eq!(snap.sleep.timeout_sec, 900);

    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
    let _ = std::fs::remove_dir_all(&parent_dir);
}

#[tokio::test]
async fn uds_volume_command_persistence_modes_and_debug_agent_0x3e_endpoints() {
    use mm3a_protocol::{PersistenceMode, VolumeCommand};

    let sock = unique_socket_path("v2debug-w3");
    let (shutdown_tx, handle, _runtime) = spawn_daemon(sock.clone(), FirmwareTrack::V2Debug).await;
    let backend = DaemonRpcBackend::new(&sock, "test-w3-client");

    // 1. 强类型 VolumeCommand（相对步进 + 静音翻转 + 精细 0..=100 绝对设定 + 越界拒收）
    let (_, step_res) = backend
        .apply_volume_command(VolumeCommand::relative_step(3, true), None)
        .await
        .unwrap();
    assert_eq!(step_res["volume"], json!(13));
    assert_eq!(step_res["muted"], json!(false));
    assert_eq!(step_res["maxVolume"], json!(100));

    let (_, fine_res) = backend
        .apply_volume_command(
            VolumeCommand::absolute(
                75,
                mm3a_protocol::MuteAction::Unmute,
                PersistenceMode::Temporary,
            ),
            None,
        )
        .await
        .unwrap();
    assert_eq!(fine_res["volume"], json!(75));
    assert_eq!(fine_res["maxVolume"], json!(100));

    let (_, toggle_res) = backend
        .apply_volume_command(VolumeCommand::toggle_mute(), None)
        .await
        .unwrap();
    assert_eq!(toggle_res["muted"], json!(true));
    assert_eq!(toggle_res["maxVolume"], json!(100));

    // delta = 101 越界必须拒绝
    let bad_step = backend
        .apply_volume_command(VolumeCommand::relative_step(101, true), None)
        .await
        .unwrap_err();
    assert!(matches!(
        bad_step,
        DaemonError::Rpc {
            code: RpcErrorCode::InvalidArgs,
            ..
        }
    ));

    // 2. 双模式开关显式 temporary / persistent
    let (_, lr_tmp) = backend
        .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary, None)
        .await
        .unwrap();
    assert_eq!(lr_tmp["applied"], json!(true));
    let (_, gm_persist) = backend
        .set_bt_game_mode_with_persistence(true, PersistenceMode::Persistent, None)
        .await
        .unwrap();
    assert_eq!(gm_persist["persistence"], json!("persistent"));

    // 3. step_pre_gain 零磨损钳位
    let (_, pg_res) = backend
        .step_pre_gain(-2.5, PreGainWritePurpose::InteractiveVolume, None)
        .await
        .unwrap();
    assert!((pg_res["preGainDb"].as_f64().unwrap() - (-2.5)).abs() < 0.05);

    // 4. HID 0x3E 调试代理未武装拦截 -> 武装 -> ring_log / ram_peek / ram_snapshot(rawHex)
    assert!(!backend.debug_agent_status().await.unwrap().armed);
    assert!(backend.debug_ram_peek(0x0002_BBE0, 16).await.is_err());

    let (_, armed_st) = backend.debug_agent_arm(true, None).await.unwrap();
    assert!(armed_st.armed);

    let ring = backend.debug_ring_log().await.unwrap();
    assert_eq!(ring["entriesHex"].as_str().unwrap().len(), 10);

    let peek = backend.debug_ram_peek(0x0002_BBE0, 16).await.unwrap();
    assert_eq!(peek["len"], json!(16));
    assert!(peek["rawHex"].as_str().unwrap().starts_with("5632"));

    // 5. 独立 device.set_off_timer RPC（纯 RAM HID 0x2E，拒绝启用时 minutes=0）
    let (_, off_res) = backend.set_off_timer(true, 30, None).await.unwrap();
    assert_eq!(off_res["action"], json!("set_off_timer"));
    assert_eq!(off_res["enabled"], json!(true));
    assert_eq!(off_res["minutes"], json!(30));
    assert_eq!(off_res["persistence"], json!("temporary"));
    assert_eq!(off_res["transportFrameHex"], json!("4b012e02011e"));

    let bad_off = backend.set_off_timer(true, 0, None).await.unwrap_err();
    assert!(matches!(
        bad_off,
        DaemonError::Rpc {
            code: RpcErrorCode::InvalidArgs,
            ..
        }
    ));

    // 6. device.set_prompt_tone 支持可选 persistence
    let (_, pt_tmp) = backend
        .set_prompt_tone_with_persistence(true, 0, PersistenceMode::Temporary, None)
        .await
        .unwrap();
    assert_eq!(pt_tmp["muted"], json!(true));
    assert_eq!(pt_tmp["persistence"], json!("temporary"));

    let ram = backend.debug_ram_snapshot(&[]).await.unwrap();
    assert_eq!(ram.regions.len(), 5);
    assert!(ram.regions.iter().all(|r| r.raw_hex.is_some()));

    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn peq_preset_returns_refreshed_snapshot_and_device_list_auto_probes_after_hotplug() {
    use mm3a_protocol::{EqPreset, PeqBand};
    use mm3a_transport::BleTransport;

    let sock = unique_socket_path("peq-preset-hotplug");
    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    // 模拟真实纯 BLE 连接且处于蓝牙输入源。
    BleTransport::write_gaia(
        &*ble_mock,
        &mm3a_protocol::gaia::f23_set_input_source(InputSource::Bluetooth),
    )
    .await
    .unwrap();
    let _ = BleTransport::read_gaia_notification(&*ble_mock, 50).await;

    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble_mock.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    ctrl.probe_capabilities().await.unwrap();
    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: sock.clone(),
            max_clients: 8,
        },
        ctrl,
    ));
    let server = DaemonServer::new(Arc::clone(&runtime));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let handle = tokio::spawn(async move { server.serve_until(shutdown_rx).await });
    for _ in 0..50 {
        if DaemonClient::connect(&sock, "probe").await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let backend = DaemonRpcBackend::new(&sock, "test-peq-preset");

    // 1. 先经 BLE 写入 PEQ（使硬件处于 CustomPeq），再切回 Music 预设。
    let _ = backend
        .call_value(
            RpcMethod::PeqApplyBands,
            json!({
                "bands": [PeqBand::flat(0, 100)],
                "sampleRateHz": 48000.0,
                "persist": false,
            }),
            None,
        )
        .await
        .unwrap();

    let (_, preset_res) = backend.set_eq_preset(EqPreset::Music, None).await.unwrap();
    assert_eq!(preset_res["applied"], json!(true));
    let snap: mm3a_protocol::DeviceSnapshot =
        serde_json::from_value(preset_res["snapshot"].clone()).unwrap();
    assert_eq!(snap.eq_preset, EqPreset::Music);
    assert_eq!(snap.source, InputSource::Bluetooth);
    assert_eq!(snap.track, FirmwareTrack::V2Full);
    assert_eq!(snap.firmware_version, "1.2.5-v2-full");

    // 2. 模拟热插拔重连（先挂载新设备但尚未手动调用 device.probe）：
    //    device.list 必须立即自动触发轨道探测并返回真实 V2Lite 而非滞后旧轨道。
    let lite_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    runtime.controller().attach_ble(lite_mock).await;
    assert!(runtime.controller().needs_capability_probe());

    let (_, list_res) = backend
        .call_value(RpcMethod::DeviceList, json!({}), None)
        .await
        .unwrap();
    assert_eq!(list_res["devices"].as_array().unwrap().len(), 1);
    assert_eq!(list_res["devices"][0]["track"], json!("V2Lite"));
    let caps: mm3a_protocol::DeviceCapabilities =
        serde_json::from_value(list_res["devices"][0]["capabilities"].clone()).unwrap();
    assert!(caps.supports_ble_gaia_f23);
    assert!(!caps.supports_ble_gaia_f31);

    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn daemon_read_peq_bands_rpc_roundtrips_8_and_18_band_hardware() {
    use mm3a_protocol::{FilterType, PeqBand};

    let sock = unique_socket_path("read-peq-bands");
    let transport = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(transport.clone()),
        Some(transport),
        ControllerTiming::fast_for_tests(),
    ));
    let cfg = DaemonConfig {
        endpoint: sock.clone(),
        max_clients: 4,
    };
    let runtime = Arc::new(DaemonRuntime::with_controller(cfg, ctrl));
    let server = DaemonServer::new(Arc::clone(&runtime));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let handle = tokio::spawn(async move { server.serve_until(shutdown_rx).await });

    for _ in 0..40 {
        if DaemonClient::connect(&sock, "wait-peq").await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let backend = DaemonRpcBackend::new(&sock, "test-read-peq");
    let (_, track, caps) = backend.probe().await.unwrap();
    assert_eq!(track, FirmwareTrack::V2Full);
    assert_eq!(caps.max_peq_bands, 18);

    // 写入 8 段调音（硬件自动补齐 8..=17 为 Off）并通过 device.read_peq_bands 完整回读
    let written_bands: Vec<PeqBand> = [
        (0, 62, 1.2, -1.5),
        (1, 125, 1.4, -2.0),
        (2, 250, 1.0, -1.0),
        (3, 500, 1.0, 0.0),
        (4, 1_000, 1.0, 0.5),
        (5, 2_500, 1.2, 1.3),
        (6, 6_000, 1.0, 0.8),
        (7, 12_000, 0.9, 0.4),
    ]
    .into_iter()
    .map(|(index, freq_hz, q, gain_db)| PeqBand {
        index,
        freq_hz,
        q,
        gain_db,
        filter_type: FilterType::Peaking,
    })
    .collect();

    let _ = backend
        .call_value(
            RpcMethod::PeqApplyBands,
            json!({
                "bands": written_bands,
                "sampleRateHz": 48_000.0,
                "preGainDb": -1.3,
                "persist": true,
            }),
            None,
        )
        .await
        .unwrap();

    let (_, readback) = backend.read_peq_bands().await.unwrap();
    assert_eq!(readback.len(), 18);
    assert_eq!(readback[1].freq_hz, 125);
    assert!((readback[1].gain_db - (-2.0)).abs() < 0.05);
    assert!((readback[5].gain_db - 1.3).abs() < 0.05);
    assert!(
        readback[8..]
            .iter()
            .all(|b| b.filter_type == FilterType::Off)
    );

    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

async fn assert_ota_blocked_rpcs(
    client: &mut DaemonClient,
    calls: &[(RpcMethod, serde_json::Value)],
) {
    for (method, params) in calls {
        let rsp = client.call(*method, params.clone(), None).await.unwrap();
        assert!(!rsp.ok, "OTA 活动期间 {method:?} 必须被立即拒绝");
        let err = rsp.error.unwrap();
        assert_eq!(err.code, RpcErrorCode::OtaPreflightFailed);
        assert_eq!(
            err.details.as_ref().and_then(|d| d.get("reason")),
            Some(&json!("ota_in_progress_blocked"))
        );
    }
}

#[tokio::test]
async fn ota_in_progress_immediately_blocks_mutating_rpcs_and_foreground_automation() {
    let sock = unique_socket_path("ota-mutex");
    let (shutdown_tx, handle, runtime) = spawn_daemon(sock.clone(), FirmwareTrack::V2Full).await;

    runtime.set_automation_rules(vec![mm3a_core::SceneRule {
        id: "rule-cs2".to_owned(),
        app_name: "CS2".to_owned(),
        process_hint: "cs2".to_owned(),
        audio_output_hint: None,
        input_source: Some(InputSource::Usb),
        eq_preset: Some(mm3a_protocol::EqPreset::Game),
        bt_game_mode: Some(true),
        priority: 10,
        cooldown_ms: 0,
        enabled: true,
    }]);

    let mut client = DaemonClient::connect(&sock, "ota-mutex-client")
        .await
        .unwrap();
    let ota_fot =
        std::env::temp_dir().join(format!("mm3a-daemon-ota-mutex-{}.fot", std::process::id()));
    let receipt =
        std::env::temp_dir().join(format!("mm3a-daemon-ota-mutex-{}.json", std::process::id()));
    std::fs::write(&ota_fot, mm3a_fot::build_default_synthetic_fot()).unwrap();

    let ctrl = runtime.controller();
    // 严格遵循 ADR-005：先将实机模拟源切至蓝牙模式再卸载 HID，确保 live source == Bluetooth。
    ctrl.set_input_source(InputSource::Bluetooth).await.unwrap();
    ctrl.detach_hid().await;
    let start_rsp = client
        .call(
            RpcMethod::OtaStart,
            json!({
                "fotPath": ota_fot,
                "currentSource": "Bluetooth",
                "usbCableDisconnected": true,
                "acPowerStable": true,
                "receiptPath": receipt,
                "packetPacingMs": 1,
                "postCommitHoldMs": 5000,
            }),
            None,
        )
        .await
        .unwrap();
    assert!(start_rsp.ok, "ota.start 失败：{start_rsp:?}");
    assert!(runtime.is_ota_in_progress());

    assert_ota_blocked_rpcs(
        &mut client,
        &[
            (RpcMethod::DeviceSetInputSource, json!({ "source": "Usb" })),
            (RpcMethod::DevicePowerOff, json!({})),
            (
                RpcMethod::PeqApplyBands,
                json!({
                    "bands": [],
                    "sampleRateHz": 48_000.0,
                    "preGainDb": 0.0,
                    "persist": false,
                }),
            ),
        ],
    )
    .await;

    let auto_err = runtime
        .evaluate_foreground_process("cs2")
        .await
        .unwrap_err();
    assert!(auto_err.to_string().contains("ota_in_progress_blocked"));

    // P0-01: OTA 期间全部触碰会话锁的只读硬件 RPC 也必须立即返回 ota_in_progress_blocked，
    // 而 DeviceList / OtaStatus / DaemonPing 必须 100% 畅通无死锁。
    let t_ota = std::time::Instant::now();
    assert_ota_blocked_rpcs(
        &mut client,
        &[
            (RpcMethod::DeviceProbe, json!({})),
            (RpcMethod::DeviceSnapshot, json!({})),
            (RpcMethod::DeviceReadVuTelemetry, json!({})),
            (RpcMethod::DeviceReadPeqBands, json!({})),
            (RpcMethod::DebugAgentStatus, json!({})),
            (RpcMethod::DebugRingLog, json!({})),
            (RpcMethod::DebugRamSnapshot, json!({ "regions": [] })),
        ],
    )
    .await;
    let ping_rsp = client
        .call(RpcMethod::DaemonPing, json!({}), None)
        .await
        .unwrap();
    let status_rsp = client
        .call(RpcMethod::OtaStatus, json!({}), None)
        .await
        .unwrap();
    let list_rsp = client
        .call(RpcMethod::DeviceList, json!({}), None)
        .await
        .unwrap();
    assert!(ping_rsp.ok && status_rsp.ok && list_rsp.ok);
    assert!(t_ota.elapsed() < Duration::from_millis(500));

    let _ = std::fs::remove_file(&ota_fot);
    let _ = std::fs::remove_file(&receipt);
    drop(client);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn daemon_concurrent_bind_allows_exactly_one_instance() {
    let sock = unique_socket_path("concurrent-lock");
    let lock_path = sock.with_file_name(format!(
        "{}.lock",
        sock.file_name().unwrap().to_string_lossy()
    ));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let mut handles = Vec::new();
    for _ in 0..4 {
        let ep = sock.clone();
        let rx = shutdown_rx.clone();
        handles.push(tokio::spawn(async move {
            let runtime = Arc::new(DaemonRuntime::new(DaemonConfig {
                endpoint: ep,
                ..DaemonConfig::default()
            }));
            let server = DaemonServer::new(runtime);
            server.serve_until(rx).await
        }));
    }

    tokio::time::sleep(Duration::from_millis(120)).await;
    let _ = shutdown_tx.send(true);

    let mut ok_count = 0_usize;
    let mut in_use_count = 0_usize;
    for h in handles {
        match h.await.unwrap() {
            Ok(()) => ok_count += 1,
            Err(mm3a_daemon::DaemonError::EndpointInUse { .. }) => in_use_count += 1,
            Err(other) => panic!("非预期守护进程并发绑定错误：{other:?}"),
        }
    }
    let _ = std::fs::remove_file(&sock);
    let _ = std::fs::remove_file(&lock_path);
    assert_eq!(ok_count, 1, "并发双启只能有 1 个实例成功绑定");
    assert_eq!(in_use_count, 3, "其余 3 个实例必须返回 EndpointInUse");
}

struct CountingSnapshotTransport {
    inner: InMemoryMockTransport,
    hid_snapshot_reads: std::sync::atomic::AtomicUsize,
    ble_snapshot_reads: std::sync::atomic::AtomicUsize,
}

impl CountingSnapshotTransport {
    fn new(track: FirmwareTrack) -> Self {
        Self {
            inner: InMemoryMockTransport::new(track),
            hid_snapshot_reads: std::sync::atomic::AtomicUsize::new(0),
            ble_snapshot_reads: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    fn total_snapshot_reads(&self) -> usize {
        self.hid_snapshot_reads.load(Ordering::Acquire)
            + self.ble_snapshot_reads.load(Ordering::Acquire)
    }
}

impl mm3a_transport::HidTransport for CountingSnapshotTransport {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; 64],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        if frame[0] == mm3a_protocol::constants::HID_REPORT_ID
            && frame[1] == mm3a_protocol::constants::HID_OP_READ
            && frame[2] == mm3a_protocol::HidCommand::StatusSnapshot as u8
        {
            self.hid_snapshot_reads.fetch_add(1, Ordering::AcqRel);
        }
        mm3a_transport::HidTransport::write_report(&self.inner, frame)
    }

    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<[u8; 64]>, mm3a_transport::TransportError>>
    {
        mm3a_transport::HidTransport::read_report(&self.inner, timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::PhysicalDeviceIdentity> {
        mm3a_transport::HidTransport::identity(&self.inner)
    }
}

impl mm3a_transport::BleTransport for CountingSnapshotTransport {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        if pdu.len() >= 4
            && pdu[2] == mm3a_protocol::GaiaFeature::UnifiedV2.request_byte()
            && pdu[3] == mm3a_protocol::gaia_ops::F31_GET_COMPACT_SNAPSHOT
        {
            self.ble_snapshot_reads.fetch_add(1, Ordering::AcqRel);
        }
        mm3a_transport::BleTransport::write_gaia(&self.inner, pdu)
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        mm3a_transport::BleTransport::read_gaia_notification(&self.inner, timeout_ms)
    }

    fn write_ota<'a>(
        &'a self,
        data: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        mm3a_transport::BleTransport::write_ota(&self.inner, data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        mm3a_transport::BleTransport::read_ota_notification(&self.inner, timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
        mm3a_transport::BleTransport::identity(&self.inner)
    }

    fn negotiated_mtu(&self) -> usize {
        mm3a_transport::BleTransport::negotiated_mtu(&self.inner)
    }

    fn is_connected(&self) -> bool {
        mm3a_transport::BleTransport::is_connected(&self.inner)
    }

    fn disconnect(
        &self,
    ) -> mm3a_transport::BoxFuture<'_, Result<(), mm3a_transport::TransportError>> {
        mm3a_transport::BleTransport::disconnect(&self.inner)
    }
}

#[tokio::test]
async fn daemon_set_input_source_updates_optimistic_snapshot_without_post_mutation_read_storm() {
    let sock = unique_socket_path("optimistic-switch");
    let transport = Arc::new(CountingSnapshotTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(transport.clone()),
        Some(transport.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    ctrl.probe_capabilities().await.unwrap();

    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: sock.clone(),
            max_clients: 8,
        },
        ctrl,
    ));
    let server = DaemonServer::new(Arc::clone(&runtime));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let handle = tokio::spawn(async move { server.serve_until(shutdown_rx).await });
    wait_for_socket(&sock).await;

    let mut subscriber = DaemonClient::connect(&sock, "studio-sub").await.unwrap();
    assert!(
        subscriber
            .subscribe(&[EventTopic::DeviceSnapshotUpdated])
            .await
            .unwrap()
            .ok
    );
    let backend = DaemonRpcBackend::new(&sock, "studio-switch");

    // 预热一次快照缓存（保留音量/EQ 等既有字段）。
    let (_, initial_snap) = backend.snapshot().await.unwrap();
    assert_eq!(initial_snap.source, InputSource::Usb);
    let reads_before = transport.total_snapshot_reads();
    assert!(reads_before >= 1);

    // 1. 双链路 USB -> Optical：主动卸载死 HID 且零写后盲读，乐观更新缓存并广播 reason 标记。
    let (rev_opt, opt_res) = backend
        .set_input_source(InputSource::Optical, None)
        .await
        .unwrap();
    assert_eq!(opt_res["applied"], json!(true));
    assert_eq!(opt_res["optimistic"], json!(true));
    assert_eq!(opt_res["snapshot"]["source"], json!("Optical"));
    assert_eq!(
        opt_res["snapshot"]["internal_mode"],
        json!(InputSource::Optical.internal_mode())
    );
    assert_eq!(
        transport.total_snapshot_reads(),
        reads_before,
        "handle_set_input_source 不得触发立即写后快照盲读风暴"
    );

    let evt_opt = tokio::time::timeout(Duration::from_secs(2), subscriber.next_event())
        .await
        .expect("等待乐观快照事件超时")
        .unwrap()
        .expect("应收到 DeviceSnapshotUpdated 事件");
    assert_eq!(evt_opt.revision, rev_opt);
    assert_eq!(evt_opt.payload["source"], json!("Optical"));
    assert_eq!(evt_opt.payload["reason"], json!("input_switch_optimistic"));

    // 2. 纯 BLE（HID 已在上一步卸载）切回 USB：同步乐观置位 usb_keepalive_enabled=true 且仍零快照盲读。
    let (rev_usb, usb_res) = backend
        .set_input_source(InputSource::Usb, None)
        .await
        .unwrap();
    assert_eq!(usb_res["applied"], json!(true));
    assert_eq!(usb_res["snapshot"]["source"], json!("Usb"));
    assert_eq!(
        usb_res["snapshot"]["internal_mode"],
        json!(InputSource::Usb.internal_mode())
    );
    assert_eq!(usb_res["snapshot"]["usb_keepalive_enabled"], json!(true));
    assert_eq!(
        transport.total_snapshot_reads(),
        reads_before,
        "纯 BLE 切回 USB 同样不得触发立即写后快照盲读风暴"
    );

    let evt_usb = tokio::time::timeout(Duration::from_secs(2), subscriber.next_event())
        .await
        .expect("等待切回 USB 乐观快照事件超时")
        .unwrap()
        .expect("应收到切回 USB 的 DeviceSnapshotUpdated 事件");
    assert_eq!(evt_usb.revision, rev_usb);
    assert_eq!(evt_usb.payload["source"], json!("Usb"));
    assert_eq!(evt_usb.payload["usb_keepalive_enabled"], json!(true));
    assert_eq!(evt_usb.payload["reason"], json!("input_switch_optimistic"));

    drop(subscriber);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn h01_volume_command_mute_only_matches_rpc_schema_wire_format() {
    use mm3a_daemon::VolumeCommandRpcParams;
    use mm3a_protocol::{MuteAction, PersistenceMode, VolumeCommand};

    assert_eq!(
        serde_json::to_value(VolumeCommandRpcParams::from(VolumeCommand::toggle_mute())).unwrap(),
        json!({ "kind": "mute_only", "action": "toggle" })
    );
    assert_eq!(
        serde_json::to_value(VolumeCommandRpcParams::from(VolumeCommand::MuteOnly(
            MuteAction::Mute
        )))
        .unwrap(),
        json!({ "kind": "mute_only", "action": "mute" })
    );
    assert_eq!(
        serde_json::to_value(VolumeCommandRpcParams::from(VolumeCommand::absolute(
            42,
            MuteAction::Unmute,
            PersistenceMode::Temporary,
        )))
        .unwrap(),
        json!({
            "kind": "absolute",
            "level": 42,
            "mute": "unmute",
            "persistence": "temporary"
        })
    );

    let sock = unique_socket_path("h01-vol-wire");
    let (shutdown_tx, handle, _runtime) = spawn_daemon(sock.clone(), FirmwareTrack::V2Full).await;
    let mut client = DaemonClient::connect(&sock, "h01-tester").await.unwrap();

    // 直接发送符合 rpc.schema.json 的 {"kind":"mute_only","action":"toggle"} 必须成功。
    let ok_rsp = client
        .call(
            RpcMethod::DeviceApplyVolumeCommand,
            json!({ "kind": "mute_only", "action": "toggle" }),
            None,
        )
        .await
        .unwrap();
    assert!(ok_rsp.ok, "schema-valid mute_only 必须被接受: {ok_rsp:?}");
    assert_eq!(ok_rsp.result.unwrap()["muted"], json!(true));

    // 历史错误格式 {"kind":"mute_only","toggle":null} 与 action="unchanged" 必须被拒。
    for bad_payload in [
        json!({ "kind": "mute_only", "toggle": null }),
        json!({ "kind": "mute_only", "action": "unchanged" }),
    ] {
        let bad_rsp = client
            .call(RpcMethod::DeviceApplyVolumeCommand, bad_payload, None)
            .await
            .unwrap();
        assert!(!bad_rsp.ok);
        assert_eq!(bad_rsp.error.unwrap().code, RpcErrorCode::InvalidArgs);
    }

    drop(client);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn m01_m05_rpc_envelope_and_autoeq_apo_schema_bounds() {
    use mm3a_daemon::{RequestId, UNATTRIBUTED_ERROR_REQUEST_ID};

    let sock = unique_socket_path("m01-m05-bounds");
    let (shutdown_tx, handle, _runtime) = spawn_daemon(sock.clone(), FirmwareTrack::V2Full).await;
    let mut client = DaemonClient::connect(&sock, "schema-tester").await.unwrap();

    // M-05: id=0、超长 clientName、非对象 params 均须被拒且畸形帧返回合规哨兵 id="_error"。
    let zero_id = client
        .send_raw_line(
            r#"{"schemaVersion":"1.0.0","kind":"request","id":0,"method":"daemon.ping","params":{}}"#,
        )
        .await
        .unwrap();
    assert!(!zero_id.ok);
    assert_eq!(
        zero_id.id,
        RequestId::String(UNATTRIBUTED_ERROR_REQUEST_ID.to_owned())
    );
    assert_eq!(zero_id.error.unwrap().code, RpcErrorCode::InvalidArgs);

    let bad_client = client
        .send_raw_line(&format!(
            r#"{{"schemaVersion":"1.0.0","kind":"request","id":2,"method":"daemon.ping","clientName":"{}","params":{{}}}}"#,
            "c".repeat(65)
        ))
        .await
        .unwrap();
    assert!(!bad_client.ok);
    assert_eq!(bad_client.error.unwrap().code, RpcErrorCode::InvalidArgs);

    let null_params = client
        .send_raw_line(
            r#"{"schemaVersion":"1.0.0","kind":"request","id":3,"method":"daemon.ping","params":null}"#,
        )
        .await
        .unwrap();
    assert!(!null_params.ok);
    assert_eq!(null_params.error.unwrap().code, RpcErrorCode::InvalidArgs);

    let malformed = client.send_raw_line("{not-json").await.unwrap();
    assert!(!malformed.ok);
    assert_eq!(
        malformed.id,
        RequestId::String(UNATTRIBUTED_ERROR_REQUEST_ID.to_owned())
    );

    // M-01: peq.solve_autoeq 与 peq.import_apo 边界校验。
    let valid_curve: Vec<_> = (0..8)
        .map(|i| json!({ "freqHz": 50.0 * f64::from(i + 1), "splDb": 80.0 }))
        .collect();
    for bad_autoeq in [
        json!({ "measuredCurve": valid_curve, "targetProfile": "hifi", "sampleRateHz": 32000 }),
        json!({ "measuredCurve": valid_curve, "targetProfile": "hifi", "maxBoostDb": 15.0 }),
        json!({ "measuredCurve": valid_curve, "targetProfile": "hifi", "bandCount": 19 }),
        json!({
            "measuredCurve": [
                { "freqHz": 5.0, "splDb": 80.0 },
                { "freqHz": 100.0, "splDb": 80.0 },
                { "freqHz": 200.0, "splDb": 80.0 },
                { "freqHz": 400.0, "splDb": 80.0 },
                { "freqHz": 800.0, "splDb": 80.0 },
                { "freqHz": 1600.0, "splDb": 80.0 },
                { "freqHz": 3200.0, "splDb": 80.0 },
                { "freqHz": 6400.0, "splDb": 80.0 }
            ],
            "targetProfile": "hifi"
        }),
    ] {
        let rsp = client
            .call(RpcMethod::PeqSolveAutoEq, bad_autoeq, None)
            .await
            .unwrap();
        assert!(!rsp.ok);
        assert_eq!(rsp.error.unwrap().code, RpcErrorCode::InvalidArgs);
    }

    let huge_apo = client
        .call(
            RpcMethod::PeqImportApo,
            json!({ "text": "A".repeat(65_537) }),
            None,
        )
        .await
        .unwrap();
    assert!(!huge_apo.ok);
    assert_eq!(huge_apo.error.unwrap().code, RpcErrorCode::InvalidArgs);

    let ok_autoeq = client
        .call(
            RpcMethod::PeqSolveAutoEq,
            json!({
                "measuredCurve": valid_curve,
                "targetProfile": "monitor",
                "sampleRateHz": 48000,
                "maxBoostDb": 6.0,
                "bandCount": 8
            }),
            None,
        )
        .await
        .unwrap();
    assert!(ok_autoeq.ok, "合法 AutoEQ 求解应成功: {ok_autoeq:?}");

    drop(client);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

async fn recv_next_event_with_timeout(sub: &mut DaemonClient) -> mm3a_daemon::RpcEvent {
    tokio::time::timeout(Duration::from_secs(2), sub.next_event())
        .await
        .expect("等待广播事件超时")
        .unwrap()
        .expect("连接意外关闭")
}

#[tokio::test]
async fn h07_m03_settings_broadcast_and_pure_ble_auto_sleep() {
    use mm3a_protocol::PersistenceMode;

    // 构造纯 BLE（无 HID，处于蓝牙输入源以通过 Guard v2）守护进程验证 H-07 全部 5 项设置广播 + M-03 纯 BLE timeoutAppliedViaHid=false。
    let sock = unique_socket_path("h07-m03-ble");
    let ble_only = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    ble_only.set_input_source_for_test(InputSource::Bluetooth);
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble_only.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let _ = ctrl.probe_capabilities().await.unwrap();
    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: sock.clone(),
            max_clients: 8,
        },
        ctrl,
    ));
    let server = DaemonServer::new(Arc::clone(&runtime));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let handle = tokio::spawn(async move { server.serve_until(shutdown_rx).await });
    wait_for_socket(&sock).await;

    let mut sub = DaemonClient::connect(&sock, "h07-sub").await.unwrap();
    assert!(
        sub.subscribe(&[
            EventTopic::DeviceSnapshotUpdated,
            EventTopic::DeviceConnectionChanged
        ])
        .await
        .unwrap()
        .ok
    );
    let backend = DaemonRpcBackend::new(&sock, "h07-caller");

    let (rev_sleep, sleep_res) = backend
        .set_auto_sleep_with_persistence(true, Some(900), PersistenceMode::Temporary, None)
        .await
        .unwrap();
    assert_eq!(sleep_res["timeoutAppliedViaHid"], json!(false));
    let evt = recv_next_event_with_timeout(&mut sub).await;
    assert_eq!(evt.topic, EventTopic::DeviceSnapshotUpdated);
    assert_eq!(evt.revision, rev_sleep);

    let (rev_boot, _) = backend
        .call_value(
            RpcMethod::DeviceSetBootConfig,
            json!({
                "bootDefaultSource": "Optical",
                "flagsMask": 3,
                "flagsVal": 3,
                "persistence": "temporary"
            }),
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        recv_next_event_with_timeout(&mut sub).await.revision,
        rev_boot
    );

    let (rev_pt, _) = backend
        .set_prompt_tone_with_persistence(false, 50, PersistenceMode::Temporary, None)
        .await
        .unwrap();
    assert_eq!(
        recv_next_event_with_timeout(&mut sub).await.revision,
        rev_pt
    );

    let (rev_ldac, _) = backend
        .call_value(RpcMethod::DeviceSetLdac, json!({ "enabled": true }), None)
        .await
        .unwrap();
    assert_eq!(
        recv_next_event_with_timeout(&mut sub).await.revision,
        rev_ldac
    );

    let (rev_gm, _) = backend
        .set_bt_game_mode_with_persistence(true, PersistenceMode::Temporary, None)
        .await
        .unwrap();
    assert_eq!(
        recv_next_event_with_timeout(&mut sub).await.revision,
        rev_gm
    );

    let (rev_mp, _) = backend
        .set_multipoint_labs_with_persistence(true, true, true, PersistenceMode::Temporary, None)
        .await
        .unwrap();
    let e5 = recv_next_event_with_timeout(&mut sub).await;
    assert_eq!(e5.revision, rev_mp);
    assert_eq!(e5.payload["ldac_hires"], json!(false));

    let (rev_off, _) = backend
        .call_value(RpcMethod::DevicePowerOff, json!({}), None)
        .await
        .unwrap();
    let e_off = recv_next_event_with_timeout(&mut sub).await;
    assert_eq!(e_off.topic, EventTopic::DeviceConnectionChanged);
    assert_eq!(e_off.revision, rev_off);

    drop(sub);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn h07_ota_progress_revisions_strictly_increase_and_emit_post_ota_disconnect() {
    let sock = unique_socket_path("h07-ota-rev");
    let ble_only = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    ble_only.set_input_source_for_test(InputSource::Bluetooth);
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble_only.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let _ = ctrl.probe_capabilities().await.unwrap();
    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: sock.clone(),
            max_clients: 8,
        },
        ctrl,
    ));
    let server = DaemonServer::new(Arc::clone(&runtime));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let handle = tokio::spawn(async move { server.serve_until(shutdown_rx).await });
    wait_for_socket(&sock).await;

    let fot_path = std::env::temp_dir().join(format!("mm3a-h07-ota-{}.fot", std::process::id()));
    let receipt_path =
        std::env::temp_dir().join(format!("mm3a-h07-ota-{}.receipt.json", std::process::id()));
    std::fs::write(&fot_path, mm3a_fot::build_default_synthetic_fot()).unwrap();

    let mut sub = DaemonClient::connect(&sock, "ota-rev-sub").await.unwrap();
    assert!(
        sub.subscribe(&[EventTopic::OtaProgress, EventTopic::DeviceConnectionChanged])
            .await
            .unwrap()
            .ok
    );
    let backend = DaemonRpcBackend::new(&sock, "ota-rev-caller");
    let (start_rev, _) = backend
        .call_value(
            RpcMethod::OtaStart,
            json!({
                "fotPath": fot_path,
                "receiptPath": receipt_path,
                "currentSource": "Bluetooth",
                "usbCableDisconnected": true,
                "acPowerStable": true,
                "postCommitHoldMs": 5000,
                "packetPacingMs": 0,
                "ackTimeoutMs": 500,
                "chunkSize": 244
            }),
            None,
        )
        .await
        .unwrap();

    let mut prev_rev = start_rev;
    let mut progress_count = 0_usize;
    let mut saw_disconnect = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while tokio::time::Instant::now() < deadline && !saw_disconnect {
        if let Ok(Ok(Some(evt))) =
            tokio::time::timeout(Duration::from_secs(7), sub.next_event()).await
        {
            assert!(
                evt.revision > prev_rev,
                "OTA 事件 revision 必须严格单调递增：prev={prev_rev}, current={} ({:?})",
                evt.revision,
                evt.topic
            );
            prev_rev = evt.revision;
            match evt.topic {
                EventTopic::OtaProgress => progress_count += 1,
                EventTopic::DeviceConnectionChanged => {
                    assert_eq!(evt.payload["connected"], json!(false));
                    assert_eq!(evt.payload["reason"], json!("ota_completed_reboot"));
                    saw_disconnect = true;
                }
                _ => {}
            }
        } else {
            break;
        }
    }
    assert!(
        progress_count >= 2,
        "应收到多条严格递增 revision 的 OtaProgress 事件，实际 {progress_count}"
    );
    assert!(
        saw_disconnect,
        "OTA 结束断连后必须广播 DeviceConnectionChanged"
    );

    let _ = std::fs::remove_file(&fot_path);
    let _ = std::fs::remove_file(&receipt_path);
    drop(sub);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

struct FaultyHidTransport {
    inner: InMemoryMockTransport,
    fail_snapshot_reads: std::sync::atomic::AtomicBool,
    fail_sleep_timeout: std::sync::atomic::AtomicBool,
}

impl mm3a_transport::HidTransport for FaultyHidTransport {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; mm3a_protocol::constants::HID_REPORT_LEN],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        let cmd = frame[2];
        if cmd == mm3a_protocol::hid::HidCommand::StatusSnapshot as u8
            && self.fail_snapshot_reads.load(Ordering::Acquire)
        {
            return Box::pin(async {
                Err(mm3a_transport::TransportError::Io {
                    message: "injected snapshot read failure".to_owned(),
                })
            });
        }
        if cmd == mm3a_protocol::hid::HidCommand::SleepTimeout as u8
            && self.fail_sleep_timeout.load(Ordering::Acquire)
        {
            return Box::pin(async {
                Err(mm3a_transport::TransportError::Io {
                    message: "injected sleep timeout write failure".to_owned(),
                })
            });
        }
        self.inner.write_report(frame)
    }

    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<
        '_,
        Result<
            Option<[u8; mm3a_protocol::constants::HID_REPORT_LEN]>,
            mm3a_transport::TransportError,
        >,
    > {
        self.inner.read_report(timeout_ms)
    }

    fn drain_stale_reports(
        &self,
        max_reads: usize,
    ) -> mm3a_transport::BoxFuture<'_, Result<usize, mm3a_transport::TransportError>> {
        self.inner.drain_stale_reports(max_reads)
    }

    fn identity(&self) -> Option<&mm3a_transport::PhysicalDeviceIdentity> {
        mm3a_transport::HidTransport::identity(&self.inner)
    }
}

#[tokio::test]
async fn m03_m04_partial_auto_sleep_and_post_mutation_readback_failure_optimistic_patch() {
    use std::sync::atomic::AtomicBool;

    use mm3a_protocol::PersistenceMode;

    let transport = Arc::new(FaultyHidTransport {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        fail_snapshot_reads: AtomicBool::new(false),
        fail_sleep_timeout: AtomicBool::new(false),
    });
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(transport.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let _ = ctrl.probe_capabilities().await.unwrap();

    let sock = unique_socket_path("m03-m04-faults");
    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: sock.clone(),
            max_clients: 8,
        },
        ctrl,
    ));
    let server = DaemonServer::new(Arc::clone(&runtime));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let handle = tokio::spawn(async move { server.serve_until(shutdown_rx).await });
    wait_for_socket(&sock).await;

    let mut sub = DaemonClient::connect(&sock, "fault-sub").await.unwrap();
    assert!(
        sub.subscribe(&[EventTopic::DeviceSnapshotUpdated])
            .await
            .unwrap()
            .ok
    );
    let backend = DaemonRpcBackend::new(&sock, "fault-caller");

    let (_, initial) = backend.snapshot().await.unwrap();
    assert!(!initial.lr_reverse);

    // M-04: 写后快照读回失败时，必须对回退快照应用乐观更新并标记 snapshotStale=true。
    transport.fail_snapshot_reads.store(true, Ordering::Release);
    let (rev_lr, lr_res) = backend
        .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary, None)
        .await
        .unwrap();
    assert_eq!(lr_res["snapshotStale"], json!(true));
    assert_eq!(lr_res["snapshot"]["lr_reverse"], json!(true));
    let evt_lr = recv_next_event_with_timeout(&mut sub).await;
    assert_eq!(evt_lr.revision, rev_lr);
    assert_eq!(evt_lr.payload["snapshotStale"], json!(true));
    assert_eq!(evt_lr.payload["lr_reverse"], json!(true));

    // M-03: 第 1 步成功而第 2 步失败时，必须推进 revision、广播快照并标记 partialApplied=true。
    transport
        .fail_snapshot_reads
        .store(false, Ordering::Release);
    transport.fail_sleep_timeout.store(true, Ordering::Release);
    let rev_before = runtime.current_revision();
    let err = backend
        .set_auto_sleep_with_persistence(true, Some(900), PersistenceMode::Temporary, None)
        .await
        .unwrap_err();
    match err {
        DaemonError::Rpc { details, .. } => {
            assert_eq!(
                details.as_ref().and_then(|d| d.get("partialApplied")),
                Some(&json!(true))
            );
        }
        other => panic!("预期 DaemonError::Rpc，实际 {other:?}"),
    }
    assert!(runtime.current_revision() > rev_before);
    let evt_partial = recv_next_event_with_timeout(&mut sub).await;
    assert_eq!(evt_partial.topic, EventTopic::DeviceSnapshotUpdated);
    assert_eq!(
        evt_partial.payload["sleep"]["auto_sleep_enabled"],
        json!(true)
    );

    drop(sub);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn graceful_shutdown_waits_for_active_ota_post_commit_hold_and_respects_bound() {
    let sock = unique_socket_path("ota-shutdown-hold");
    let (shutdown_tx, handle, runtime) = spawn_daemon(sock.clone(), FirmwareTrack::V2Full).await;

    let mut client = DaemonClient::connect(&sock, "ota-shutdown-client")
        .await
        .unwrap();
    let ota_fot = std::env::temp_dir().join(format!(
        "mm3a-daemon-ota-shutdown-{}.fot",
        std::process::id()
    ));
    let receipt = std::env::temp_dir().join(format!(
        "mm3a-daemon-ota-shutdown-{}.json",
        std::process::id()
    ));
    std::fs::write(&ota_fot, mm3a_fot::build_default_synthetic_fot()).unwrap();

    let ctrl = runtime.controller();
    ctrl.set_input_source(InputSource::Bluetooth).await.unwrap();
    ctrl.detach_hid().await;

    let start_rsp = client
        .call(
            RpcMethod::OtaStart,
            json!({
                "fotPath": ota_fot,
                "currentSource": "Bluetooth",
                "usbCableDisconnected": true,
                "acPowerStable": true,
                "receiptPath": receipt,
                "packetPacingMs": 0,
                "postCommitHoldMs": 5000,
            }),
            None,
        )
        .await
        .unwrap();
    assert!(start_rsp.ok, "ota.start 失败：{start_rsp:?}");
    assert!(runtime.is_ota_in_progress());

    // 模拟 Ctrl-C / SIGTERM 在 OTA 刷写及 5s 保连期到达：标记退出，阻断后续新 OTA。
    let shutdown_marked_at = std::time::Instant::now();
    runtime.begin_shutdown();
    assert!(runtime.is_shutting_down());

    let rejected = client
        .call(
            RpcMethod::OtaStart,
            json!({
                "fotPath": ota_fot,
                "currentSource": "Bluetooth",
                "usbCableDisconnected": true,
                "acPowerStable": true,
            }),
            None,
        )
        .await
        .unwrap();
    assert!(!rejected.ok);
    assert_eq!(
        rejected
            .error
            .as_ref()
            .and_then(|e| e.details.as_ref())
            .and_then(|d| d.get("reason")),
        Some(&json!("daemon_shutting_down"))
    );

    // 验证有界超时不会被永久阻塞：极短上限下应快速返回 false，且不切断进行中的 OTA 保连。
    let short_drained = runtime.wait_for_ota_idle(Duration::from_millis(80)).await;
    assert!(!short_drained, "活跃 OTA 期间 80ms 有界等待不应误报已完成");
    assert!(runtime.is_ota_in_progress());

    // 完整等待应覆盖 5 秒 post_commit_hold 直至 OTA 完整落盘与安全收敛。
    let drained = runtime.wait_for_ota_idle(Duration::from_secs(15)).await;
    let hold_elapsed = shutdown_marked_at.elapsed();
    assert!(drained, "OTA 应在 15s 有界窗口内完成 5s 保连并收敛");
    assert!(
        hold_elapsed >= Duration::from_millis(4_500),
        "优雅退出等待时长过短（{hold_elapsed:?}），疑似提前切断 5s post_commit_hold"
    );
    assert!(!runtime.is_ota_in_progress());

    let status_rsp = client
        .call(RpcMethod::OtaStatus, json!({}), None)
        .await
        .unwrap();
    assert!(status_rsp.ok);
    let status_val = status_rsp.result.unwrap();
    assert_eq!(status_val["inProgress"], json!(false));
    assert!(
        status_val["lastReport"].is_object(),
        "OTA 必须完整产出 lastReport 后再允许停机：{status_val}"
    );
    assert!(status_val["lastError"].is_null());

    drop(client);
    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();
    let _ = std::fs::remove_file(&ota_fot);
    let _ = std::fs::remove_file(&receipt);
}
