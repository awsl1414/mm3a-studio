//! 24 格硬件状态矩阵集成底座（`4 轨道 × 3 传输 × 2 后端路径`）与 OTA 并发无假离线回归。

use std::sync::Arc;
use std::time::{Duration, Instant};

use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
use mm3a_protocol::{EqPreset, FilterType, FirmwareTrack, InputSource, PeqBand};
use mm3a_transport::InMemoryMockTransport;
use serde_json::json;

use super::harness::{ShortUdsPath, error_reason, unique_temp_dir};
use crate::error::ErrorCode;
use crate::snapshot::{StudioSnapshotDto, StudioState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransportTopology {
    UsbOnly,
    BleOnly,
    Dual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackendPath {
    DirectController,
    DaemonUds,
}

const ALL_TRACKS: [FirmwareTrack; 4] = [
    FirmwareTrack::Stock125,
    FirmwareTrack::V2Lite,
    FirmwareTrack::V2Full,
    FirmwareTrack::V2Debug,
];

const ALL_TOPOLOGIES: [TransportTopology; 3] = [
    TransportTopology::UsbOnly,
    TransportTopology::BleOnly,
    TransportTopology::Dual,
];

const ALL_BACKENDS: [BackendPath; 2] = [BackendPath::DirectController, BackendPath::DaemonUds];

fn build_non_flat_peq_bands(track: FirmwareTrack) -> Vec<PeqBand> {
    let max_bands = match track {
        FirmwareTrack::Stock125 | FirmwareTrack::V2Lite => 8,
        FirmwareTrack::V2Full | FirmwareTrack::V2Debug => 18,
    };
    let mut bands = Vec::with_capacity(max_bands);
    for idx in 0..max_bands {
        #[allow(clippy::cast_possible_truncation)]
        let i = idx as u8;
        if idx == 2 {
            bands.push(PeqBand {
                index: i,
                freq_hz: 1_000,
                q: 1.4,
                gain_db: 3.5,
                filter_type: FilterType::Peaking,
            });
        } else {
            bands.push(PeqBand {
                index: i,
                freq_hz: 100_u16.saturating_mul(u16::from(i) + 1),
                q: 0.75,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
            });
        }
    }
    bands
}

fn attach_mock_by_topology(
    mock: &Arc<InMemoryMockTransport>,
    topology: TransportTopology,
) -> Arc<Mm3aController> {
    let (hid, ble) = match topology {
        TransportTopology::UsbOnly => (Some(mock.clone() as _), None),
        TransportTopology::BleOnly => (None, Some(mock.clone() as _)),
        TransportTopology::Dual => (Some(mock.clone() as _), Some(mock.clone() as _)),
    };
    Arc::new(Mm3aController::with_timing(
        hid,
        ble,
        ControllerTiming::fast_for_tests(),
    ))
}

#[cfg(unix)]
async fn spawn_matrix_daemon(
    endpoint: std::path::PathBuf,
    controller: Arc<Mm3aController>,
) -> (
    Arc<mm3a_daemon::DaemonRuntime>,
    mm3a_daemon::DaemonRpcBackend,
    tokio::sync::watch::Sender<bool>,
    tokio::task::JoinHandle<Result<(), mm3a_daemon::DaemonError>>,
) {
    use mm3a_daemon::{DaemonConfig, DaemonRpcBackend, DaemonRuntime, DaemonServer};

    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: endpoint.clone(),
            ..DaemonConfig::default()
        },
        controller,
    ));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let server = DaemonServer::new(Arc::clone(&runtime));
    let task = tokio::spawn(async move { server.serve_until(shutdown_rx).await });

    for _ in 0..80 {
        if endpoint.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let backend = DaemonRpcBackend::new(endpoint, "matrix-24-studio");
    (runtime, backend, shutdown_tx, task)
}

#[cfg(unix)]
async fn assert_cell_core_invariants(
    state: &StudioState,
    track: FirmwareTrack,
    topology: TransportTopology,
    backend_path: BackendPath,
) {
    let snap: StudioSnapshotDto = state.refresh_snapshot_async().await.unwrap();
    assert!(
        snap.connected,
        "cell ({track:?}, {topology:?}, {backend_path:?}) 必须在线"
    );
    assert_eq!(snap.firmware_track, track);

    let expected_mode = match topology {
        TransportTopology::UsbOnly => "usb_hid",
        TransportTopology::BleOnly => "ble_gaia",
        TransportTopology::Dual => "usb_hid+ble_gaia",
    };
    assert_eq!(
        snap.transport_mode, expected_mode,
        "cell ({track:?}, {topology:?}, {backend_path:?}) transport_mode 真值不匹配"
    );

    match (track, topology) {
        (FirmwareTrack::Stock125, TransportTopology::BleOnly) => {
            assert_eq!(snap.input_source, InputSource::Bluetooth);
            assert_eq!(snap.stream.transport, "BT");
        }
        (FirmwareTrack::Stock125, TransportTopology::UsbOnly) => {
            assert_eq!(snap.input_source, InputSource::Usb);
            assert_eq!(snap.stream.transport, "USB");
        }
        _ => {}
    }

    match track {
        FirmwareTrack::Stock125 => {
            assert_eq!(snap.capabilities.max_peq_bands, 8);
            let vol_err = state.set_master_volume_async(8, false).await.unwrap_err();
            assert_eq!(vol_err.code, ErrorCode::FlashProtectionBlocked);
            let lr_persist_err = state
                .set_lr_reverse_with_persistence_async(
                    true,
                    crate::switch_policy::SwitchPersistenceMode::Persistent,
                )
                .await
                .unwrap_err();
            assert_eq!(lr_persist_err.code, ErrorCode::UnsupportedCapability);
            assert_eq!(error_reason(&lr_persist_err), Some("lr_reverse_persistent"));
            if topology != TransportTopology::UsbOnly {
                let lr_ok = state.set_lr_reverse_async(true).await.unwrap();
                assert!(lr_ok.lr_reverse);
                let lr_reset = state.set_lr_reverse_async(false).await.unwrap();
                assert!(!lr_reset.lr_reverse);
            }
        }
        FirmwareTrack::V2Lite => {
            assert_eq!(snap.capabilities.max_peq_bands, 8);
            let lr_err = state
                .set_lr_reverse_with_persistence_async(
                    true,
                    crate::switch_policy::SwitchPersistenceMode::Temporary,
                )
                .await
                .unwrap_err();
            assert_eq!(lr_err.code, ErrorCode::UnsupportedCapability);
        }
        FirmwareTrack::V2Full | FirmwareTrack::V2Debug => {
            assert_eq!(snap.capabilities.max_peq_bands, 18);
            if topology == TransportTopology::BleOnly {
                let lr_err = state
                    .set_lr_reverse_with_persistence_async(
                        true,
                        crate::switch_policy::SwitchPersistenceMode::Temporary,
                    )
                    .await
                    .unwrap_err();
                assert_eq!(lr_err.code, ErrorCode::UnsupportedCapability);
                assert_eq!(
                    error_reason(&lr_err),
                    Some("lr_reverse_temporary_requires_usb")
                );
            }
        }
    }

    assert!(
        state.is_peq_bands_hydrated(),
        "cell ({track:?}, {topology:?}, {backend_path:?}) 冷启必须完成 PEQ 水合"
    );
    assert!(
        (snap.peq_bands[2].gain_db - 3.5).abs() < 0.15,
        "cell ({track:?}, {topology:?}, {backend_path:?}) Band 2 期望 +3.5 dB，实际 {}",
        snap.peq_bands[2].gain_db
    );
}

#[cfg(unix)]
async fn assert_daemon_cell_seams(
    state: &StudioState,
    runtime: &mm3a_daemon::DaemonRuntime,
    backend: &mm3a_daemon::DaemonRpcBackend,
    track: FirmwareTrack,
    topology: TransportTopology,
    cell_idx: usize,
) {
    match topology {
        TransportTopology::UsbOnly => {
            let err = state.set_ldac_enabled_async(true).await.unwrap_err();
            assert_eq!(err.code, ErrorCode::DeviceNotFound);
            assert_eq!(error_reason(&err), Some("ble_not_connected"));
            assert!(
                state.snapshot().unwrap().connected,
                "纯 USB × Daemon 调 set_ldac 后不得假离线"
            );
        }
        TransportTopology::BleOnly => {
            let err = state.set_off_timer_async(true, 15).await.unwrap_err();
            assert_eq!(err.code, ErrorCode::DeviceNotFound);
            assert_eq!(error_reason(&err), Some("hid_not_connected"));
            assert!(
                state.snapshot().unwrap().connected,
                "纯 BLE × Daemon 调 set_off_timer 后不得假离线"
            );

            // 严格遵循 ADR-005：v2 轨道先将实机模拟源切至蓝牙模式再发起无线 OTA，确保 live source == Bluetooth。
            if track != FirmwareTrack::Stock125 {
                runtime
                    .controller()
                    .set_input_source(InputSource::Bluetooth)
                    .await
                    .unwrap();
            }

            let tmp = unique_temp_dir(&format!("m24-ota-{cell_idx}"));
            std::fs::create_dir_all(&tmp).unwrap();
            let fot_path = tmp.join("synth.fot");
            let receipt_path = tmp.join("receipt.json");
            std::fs::write(&fot_path, mm3a_fot::build_default_synthetic_fot()).unwrap();
            let start = backend
                .call_value(
                    mm3a_daemon::RpcMethod::OtaStart,
                    json!({
                        "fotPath": fot_path,
                        "currentSource": "Bluetooth",
                        "usbCableDisconnected": true,
                        "acPowerStable": true,
                        "receiptPath": receipt_path,
                        "packetPacingMs": 1,
                        "postCommitHoldMs": 5000,
                    }),
                    None,
                )
                .await;
            assert!(start.is_ok(), "cell ({track:?}) OtaStart 失败：{start:?}");
            assert!(runtime.is_ota_in_progress());

            let t0 = Instant::now();
            for method in [
                mm3a_daemon::RpcMethod::DeviceProbe,
                mm3a_daemon::RpcMethod::DeviceSnapshot,
                mm3a_daemon::RpcMethod::DeviceReadVuTelemetry,
                mm3a_daemon::RpcMethod::DeviceReadPeqBands,
            ] {
                let err = backend
                    .call_value(method, json!({}), None)
                    .await
                    .unwrap_err();
                let cmd_err: crate::error::CommandError = err.into();
                assert_eq!(cmd_err.code, ErrorCode::OtaInProgressBlocked);
                assert_eq!(error_reason(&cmd_err), Some("ota_in_progress_blocked"));
            }
            let refreshed = state.refresh_snapshot_async().await.unwrap();
            assert!(
                refreshed.connected,
                "cell ({track:?}) OTA 期间 StudioState::refresh_snapshot_async() 不得假离线"
            );
            let ping_ok = backend
                .call_value(mm3a_daemon::RpcMethod::DaemonPing, json!({}), None)
                .await;
            let status_ok = backend
                .call_value(mm3a_daemon::RpcMethod::OtaStatus, json!({}), None)
                .await;
            let list_ok = backend
                .call_value(mm3a_daemon::RpcMethod::DeviceList, json!({}), None)
                .await;
            assert!(ping_ok.is_ok() && status_ok.is_ok() && list_ok.is_ok());
            assert!(
                t0.elapsed() < Duration::from_millis(500),
                "OTA 并发检查必须无死锁快速完成，实际 {:?}",
                t0.elapsed()
            );
            let _ = std::fs::remove_dir_all(&tmp);
        }
        TransportTopology::Dual => {}
    }
}

#[cfg(unix)]
async fn verify_single_cell(
    track: FirmwareTrack,
    topology: TransportTopology,
    backend_path: BackendPath,
    cell_idx: usize,
) {
    let mock = Arc::new(InMemoryMockTransport::new(track));
    let seed_ctrl = attach_mock_by_topology(&mock, topology);
    seed_ctrl.probe_capabilities().await.unwrap();
    let non_flat = build_non_flat_peq_bands(track);
    seed_ctrl
        .apply_peq_bands(&non_flat, 48_000.0, true)
        .await
        .unwrap();
    drop(seed_ctrl);

    let ctrl = attach_mock_by_topology(&mock, topology);
    let tag = format!("m24-{cell_idx}");
    let sock_guard = ShortUdsPath::new(&tag);
    let lock_path = {
        let mut name = sock_guard.path().file_name().unwrap().to_os_string();
        name.push(".lock");
        sock_guard.path().with_file_name(name)
    };

    let (daemon_handle, state) = match backend_path {
        BackendPath::DirectController => (
            None,
            StudioState::production(
                Arc::new(InMemoryPreferenceStore::default()),
                Arc::new(mm3a_community::InMemoryCredentialStore::new()),
                Some(Arc::clone(&ctrl)),
                None,
                unique_temp_dir(&tag),
            ),
        ),
        BackendPath::DaemonUds => {
            let (runtime, backend, shutdown_tx, task) =
                spawn_matrix_daemon(sock_guard.path().to_path_buf(), Arc::clone(&ctrl)).await;
            let st = StudioState::production(
                Arc::new(InMemoryPreferenceStore::default()),
                Arc::new(mm3a_community::InMemoryCredentialStore::new()),
                None,
                Some(backend.clone()),
                unique_temp_dir(&tag),
            );
            (Some((runtime, backend, shutdown_tx, task)), st)
        }
    };

    assert_cell_core_invariants(&state, track, topology, backend_path).await;
    if let Some((runtime, backend, shutdown_tx, task)) = daemon_handle {
        assert_daemon_cell_seams(&state, &runtime, &backend, track, topology, cell_idx).await;
        let _ = shutdown_tx.send(true);
        let _ = task.await;
        let _ = std::fs::remove_file(&lock_path);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn matrix_24_all_tracks_transports_and_backends_hold_invariants() {
    let start = Instant::now();
    let mut cell_idx = 0_usize;
    for track in ALL_TRACKS {
        for topology in ALL_TOPOLOGIES {
            for backend in ALL_BACKENDS {
                verify_single_cell(track, topology, backend, cell_idx).await;
                cell_idx += 1;
            }
        }
    }
    assert_eq!(cell_idx, 24);
    assert!(
        start.elapsed() < Duration::from_secs(15),
        "24 格矩阵测试耗时过高：{:?}",
        start.elapsed()
    );
}

#[cfg(unix)]
#[tokio::test]
async fn rollback_v2full_to_stock125_clears_vu_and_keeps_ble_source_truth() {
    for backend_path in ALL_BACKENDS {
        let sock_guard = ShortUdsPath::new("rb");
        let lock_path = {
            let mut name = sock_guard.path().file_name().unwrap().to_os_string();
            name.push(".lock");
            sock_guard.path().with_file_name(name)
        };
        let full_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = attach_mock_by_topology(&full_mock, TransportTopology::BleOnly);
        let (daemon_handle, state) = match backend_path {
            BackendPath::DirectController => {
                let st = StudioState::production(
                    Arc::new(InMemoryPreferenceStore::default()),
                    Arc::new(mm3a_community::InMemoryCredentialStore::new()),
                    Some(Arc::clone(&ctrl)),
                    None,
                    unique_temp_dir("rb-direct"),
                );
                (None, st)
            }
            BackendPath::DaemonUds => {
                let (_runtime, backend, shutdown_tx, task) =
                    spawn_matrix_daemon(sock_guard.path().to_path_buf(), Arc::clone(&ctrl)).await;
                let st = StudioState::production(
                    Arc::new(InMemoryPreferenceStore::default()),
                    Arc::new(mm3a_community::InMemoryCredentialStore::new()),
                    None,
                    Some(backend),
                    unique_temp_dir("rb-daemon"),
                );
                (Some((shutdown_tx, task)), st)
            }
        };

        let full_snap = state.refresh_snapshot_async().await.unwrap();
        assert_eq!(full_snap.firmware_track, FirmwareTrack::V2Full);
        assert!(full_snap.vu.is_some(), "V2Full 下应含实时 VU 遥测");
        let _ = EqPreset::Monitor;

        // 模拟设备回滚至 Stock125 纯蓝牙重连
        let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        ctrl.attach_ble(stock_mock).await;
        ctrl.probe_capabilities().await.unwrap();
        let rolled = state.refresh_snapshot_async().await.unwrap();
        assert_eq!(rolled.firmware_track, FirmwareTrack::Stock125);
        assert!(
            rolled.vu.is_none(),
            "{backend_path:?} 回滚 V2Full -> Stock125 后 vu 必须清空为 None"
        );
        assert_eq!(rolled.input_source, InputSource::Bluetooth);
        assert_eq!(rolled.stream.transport, "BT");

        if let Some((shutdown_tx, task)) = daemon_handle {
            let _ = shutdown_tx.send(true);
            let _ = task.await;
            let _ = std::fs::remove_file(&lock_path);
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn matrix_off_band_invariant_blocks_off_on_shared_slots_0_to_7() {
    for track in ALL_TRACKS {
        let max_bands =
            usize::from(mm3a_protocol::DeviceCapabilities::for_track(track).max_peq_bands);
        let mock = Arc::new(InMemoryMockTransport::new(track));
        let ctrl = attach_mock_by_topology(&mock, TransportTopology::BleOnly);
        let state = StudioState::production(
            Arc::new(InMemoryPreferenceStore::default()),
            Arc::new(mm3a_community::InMemoryCredentialStore::new()),
            Some(Arc::clone(&ctrl)),
            None,
            unique_temp_dir("off-inv"),
        );
        let _ = state.refresh_snapshot_async().await.unwrap();
        let mut bands: Vec<PeqBand> = (0..u8::try_from(max_bands).unwrap())
            .map(|i| PeqBand::flat(i, 60 + u16::from(i) * 150))
            .collect();
        bands[2] = PeqBand::off(2);
        if max_bands > 8 {
            bands[10] = PeqBand::off(10);
        }
        let snap = state
            .apply_peq_bands_async(bands, -1.0, false)
            .await
            .unwrap();
        for (idx, band) in snap.peq_bands.iter().enumerate().take(8) {
            assert_ne!(
                band.filter_type,
                mm3a_protocol::FilterType::Off,
                "{track:?} 段 {idx} 不得为 Off"
            );
        }
        if max_bands > 8 {
            assert_eq!(
                snap.peq_bands[10].filter_type,
                mm3a_protocol::FilterType::Off
            );
        }
    }
}
