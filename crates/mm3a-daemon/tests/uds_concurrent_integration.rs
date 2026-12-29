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
    ACM8625S_ADDR_MASTER_RIGHT, AcmI2cWriteRequest, ControllerTiming, Mm3aController,
    PreGainWritePurpose, RamSnapshotRegion,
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

    // 合法的 Page 0x04: 0x7C..0x83 同步 0 dB 平衡写入必须放行并审计。
    let good_req = AcmI2cWriteRequest {
        chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
        page: 0x04,
        reg: 0x7C,
        data: vec![0x00, 0x80, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00],
        acknowledge_crossover_guard: true,
    };
    let (_new_rev, wr) = backend.debug_acm_i2c_write(&good_req, None).await.unwrap();
    assert_eq!(wr.bytes_written, 8);
    assert!(wr.audited);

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
