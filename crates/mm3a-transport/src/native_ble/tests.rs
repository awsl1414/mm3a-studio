//! `native_ble` 服务过滤、两阶段探针、写超时恢复与 `FF14` 懒订阅回归测试。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use btleplug::api::{CharPropFlags, ValueNotification, WriteType};
use mm3a_protocol::constants::{
    BLE_ATT_ERR_INSUFFICIENT_AUTH, BLUETRUM_BLE_COMPANY_ID, GAIA_SERVICE_UUID, OTA_SERVICE_UUID,
};
use tokio::sync::{Mutex as AsyncMutex, mpsc};

use super::gatt::{
    BLE_CONNECT_OP_TIMEOUT, BLE_IS_CONNECTED_TIMEOUT, PeripheralLiveness,
    ensure_ota_tx_subscribed_with, filter_mm3a_ble_services, has_cached_mm3a_gatt_table,
    is_att_insufficient_authorization_error, is_ble_disconnect_error, map_gaia_write_error,
    map_ota_subscribe_error, map_ota_write_error, select_gaia_write_type,
    subscribe_connect_characteristics,
};
use super::io::{
    BLE_WRITE_GAIA_TIMEOUT, BLE_WRITE_OTA_STALL_RETRY_TIMEOUT, BLE_WRITE_OTA_TIMEOUT,
    await_ble_is_connected_with_timeout, await_ble_ota_write_with_recovery,
    await_ble_write_with_timeout, duration_to_timeout_ms, read_from_queue,
    run_notification_pump_with_liveness,
};
use super::negative_cache::{
    DEFAULT_NEGATIVE_PROBE_MAX_ENTRIES, DEFAULT_NEGATIVE_PROBE_TTL, NegativeProbeCache,
};
use super::probe_guard::KeptOpenGuardRegistry;
use super::scan::{
    BleScanMode, Stage2ProbeOutcome, classify_stage2_discovered_services,
    execute_ble_discovery_pipeline, is_mm3a_ble_probe_candidate, run_active_scan_window_with_guard,
    should_enter_stage2_gatt_probe, should_keep_probe_connection,
};
use crate::identity::{BleDeviceIdentity, IdentityRejection};
use crate::traits::TransportError;

#[test]
fn gaia_write_prefers_with_response_when_write_property_is_present() {
    assert_eq!(
        select_gaia_write_type(CharPropFlags::WRITE | CharPropFlags::WRITE_WITHOUT_RESPONSE),
        WriteType::WithResponse
    );
    assert_eq!(
        select_gaia_write_type(CharPropFlags::WRITE),
        WriteType::WithResponse
    );
    assert_eq!(
        select_gaia_write_type(CharPropFlags::WRITE_WITHOUT_RESPONSE),
        WriteType::WithoutResponse
    );
}

#[test]
fn maps_att_0x08_errors_to_ble_att_rejected() {
    for sample in [
        "org.bluez.Error.NotAuthorized: Insufficient Authorization",
        "GATT write failed: ATT error 0x08",
        "CBATTErrorDomain: Writing is not authorized (code 8)",
        "Runtime Error: Authorization is insufficient.",
        "Runtime Error: Encryption is insufficient.",
        "GATT write failed: Insufficient Encryption",
        "WinRT GattCommunicationStatus: status: 0x08",
    ] {
        assert!(
            is_att_insufficient_authorization_error(sample),
            "应识别 ATT 0x08/macOS CoreBluetooth 拒绝文案：{sample}"
        );
        let mapped = map_gaia_write_error(&btleplug::Error::Other(sample.into()));
        assert!(matches!(
            mapped,
            TransportError::BleAttRejected {
                att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                ..
            }
        ));
    }
    for non_guard in [
        "Bluetooth permission denied",
        "The user has denied Bluetooth access",
        "characteristic not found",
        "GattCommunicationStatus error code=80070490",
        "WinRT failure code=80004005",
        "status code 80",
        "ATT status: 0x0800",
    ] {
        assert!(
            !is_att_insufficient_authorization_error(non_guard),
            "不得误判非 ATT Guard 错误：{non_guard}"
        );
        let mapped = map_gaia_write_error(&btleplug::Error::Other(non_guard.into()));
        assert!(matches!(mapped, TransportError::Io { .. }));
    }

    assert!(matches!(
        map_gaia_write_error(&btleplug::Error::NotConnected),
        TransportError::Disconnected
    ));
    assert!(matches!(
        map_gaia_write_error(&btleplug::Error::DeviceNotFound),
        TransportError::Disconnected
    ));
    for disconnect_msg in [
        "device disconnected",
        "The specified device has disconnected from us.",
        "Peripheral no longer available",
        "Peripheral is not connected",
        "The connection has timed out unexpectedly.",
    ] {
        assert!(
            !is_att_insufficient_authorization_error(disconnect_msg),
            "断连错误不得误判为 Guard v2 ATT 0x08：{disconnect_msg}"
        );
        assert!(matches!(
            map_gaia_write_error(&btleplug::Error::Other(disconnect_msg.into())),
            TransportError::Disconnected
        ));
        assert!(matches!(
            map_ota_write_error(&btleplug::Error::Other(disconnect_msg.into())),
            TransportError::Disconnected
        ));
    }
}

#[test]
fn two_phase_probe_candidate_detects_empty_adv_with_bluetrum_id_or_name() {
    assert!(is_mm3a_ble_probe_candidate(&[GAIA_SERVICE_UUID], &[], None));
    assert!(is_mm3a_ble_probe_candidate(&[OTA_SERVICE_UUID], &[], None));
    assert!(is_mm3a_ble_probe_candidate(
        &[],
        &[BLUETRUM_BLE_COMPANY_ID],
        None
    ));
    assert!(is_mm3a_ble_probe_candidate(
        &[],
        &[BLUETRUM_BLE_COMPANY_ID],
        Some("MOONDROP MM3A")
    ));
    assert!(is_mm3a_ble_probe_candidate(&[], &[], Some("moondrop mm3a")));
    assert!(is_mm3a_ble_probe_candidate(&[], &[], Some("MM3A-Lab")));
    assert!(!is_mm3a_ble_probe_candidate(
        &["00001800-0000-1000-8000-00805f9b34fb"],
        &[BLUETRUM_BLE_COMPANY_ID],
        Some("MOONDROP MM3A")
    ));
    assert!(!is_mm3a_ble_probe_candidate(
        &[],
        &[0x004C],
        Some("Other Speaker")
    ));
    assert!(!is_mm3a_ble_probe_candidate(&[], &[], None));
}

#[test]
fn spoofed_candidate_without_1100_or_ff12_after_gatt_probe_is_strictly_rejected() {
    assert!(is_mm3a_ble_probe_candidate(
        &[],
        &[BLUETRUM_BLE_COMPANY_ID],
        Some("MOONDROP MM3A")
    ));
    let spoofed_gatt_services = [
        "00001800-0000-1000-8000-00805f9b34fb",
        "0000180a-0000-1000-8000-00805f9b34fb",
    ];
    assert_eq!(
        filter_mm3a_ble_services(&spoofed_gatt_services),
        (false, false)
    );
    let spoofed_identity = BleDeviceIdentity {
        peripheral_id: Some("11223344-5566-7788-99AA-BBCCDDEEFF00".to_owned()),
        service_uuids: spoofed_gatt_services
            .into_iter()
            .map(str::to_owned)
            .collect(),
        advertised_name: Some("MOONDROP MM3A".to_owned()),
        reported_serial: None,
    };
    assert_eq!(
        spoofed_identity.verify_ble_fail_closed(),
        Err(IdentityRejection::MissingTargetGattService)
    );

    let genuine_gatt_services = [GAIA_SERVICE_UUID, OTA_SERVICE_UUID];
    assert_eq!(
        filter_mm3a_ble_services(&genuine_gatt_services),
        (true, true)
    );
    let genuine_identity = BleDeviceIdentity {
        peripheral_id: Some("11223344-5566-7788-99AA-BBCCDDEEFF01".to_owned()),
        service_uuids: genuine_gatt_services
            .into_iter()
            .map(str::to_owned)
            .collect(),
        advertised_name: Some("MOONDROP MM3A".to_owned()),
        reported_serial: None,
    };
    assert_eq!(genuine_identity.verify_ble_fail_closed(), Ok(()));
}

#[test]
fn probe_connection_reuse_keeps_only_verified_mm3a_and_requires_non_empty_chars() {
    assert!(should_keep_probe_connection(true, true));
    assert!(should_keep_probe_connection(true, false));
    assert!(should_keep_probe_connection(false, true));
    assert!(!should_keep_probe_connection(false, false));

    assert!(has_cached_mm3a_gatt_table(
        &[GAIA_SERVICE_UUID, OTA_SERVICE_UUID],
        6
    ));
    assert!(!has_cached_mm3a_gatt_table(
        &[GAIA_SERVICE_UUID, OTA_SERVICE_UUID],
        0
    ));
    assert!(!has_cached_mm3a_gatt_table(
        &["00001800-0000-1000-8000-00805f9b34fb"],
        6
    ));
    assert!(!has_cached_mm3a_gatt_table(&[], 0));
}

#[tokio::test(start_paused = true)]
async fn ble_write_and_is_connected_timeouts_fail_bounded_without_hanging() {
    let gaia_err = await_ble_write_with_timeout(
        std::future::pending::<Result<(), btleplug::Error>>(),
        BLE_WRITE_GAIA_TIMEOUT,
        map_gaia_write_error,
    )
    .await
    .unwrap_err();
    assert_eq!(
        gaia_err,
        TransportError::Timeout {
            timeout_ms: duration_to_timeout_ms(BLE_WRITE_GAIA_TIMEOUT),
        }
    );

    let connected = await_ble_is_connected_with_timeout(
        std::future::pending::<Result<bool, btleplug::Error>>(),
        BLE_IS_CONNECTED_TIMEOUT,
    )
    .await;
    assert!(!connected);

    let mut attempts = 0usize;
    let ota_err = await_ble_ota_write_with_recovery(
        BLE_WRITE_OTA_TIMEOUT,
        Some(BLE_WRITE_OTA_STALL_RETRY_TIMEOUT),
        || {
            attempts += 1;
            std::future::pending::<Result<(), btleplug::Error>>()
        },
        || async { true },
        map_ota_write_error,
    )
    .await
    .unwrap_err();
    assert_eq!(
        ota_err,
        TransportError::Timeout {
            timeout_ms: duration_to_timeout_ms(BLE_WRITE_OTA_TIMEOUT),
        }
    );
    assert!(attempts >= 2);
}

#[tokio::test(start_paused = true)]
async fn ble_ota_write_recovers_from_corebluetooth_stall_and_detects_disconnect() {
    let attempt_counter = Arc::new(AtomicUsize::new(0));
    let counter_for_write = Arc::clone(&attempt_counter);
    let recovered = await_ble_ota_write_with_recovery(
        BLE_WRITE_OTA_TIMEOUT,
        Some(BLE_WRITE_OTA_STALL_RETRY_TIMEOUT),
        move || {
            let n = counter_for_write.fetch_add(1, Ordering::AcqRel);
            async move {
                if n == 0 {
                    std::future::pending::<()>().await;
                }
                Ok::<(), btleplug::Error>(())
            }
        },
        || async { true },
        map_ota_write_error,
    )
    .await;
    assert_eq!(recovered, Ok(()));
    assert_eq!(attempt_counter.load(Ordering::Acquire), 2);

    // 首次写入卡顿后若连接态（含通知泵原子标记）检出断连，立即返回 Disconnected。
    let disc_err = await_ble_ota_write_with_recovery(
        BLE_WRITE_OTA_TIMEOUT,
        Some(BLE_WRITE_OTA_STALL_RETRY_TIMEOUT),
        std::future::pending::<Result<(), btleplug::Error>>,
        || async { false },
        map_ota_write_error,
    )
    .await
    .unwrap_err();
    assert_eq!(disc_err, TransportError::Disconnected);
}

#[tokio::test]
async fn connect_subscribes_only_gaia_tx_and_fails_closed_on_error() {
    let gaia_subscribes = Arc::new(AtomicUsize::new(0));
    let gaia_sub_counter = Arc::clone(&gaia_subscribes);
    let disconnect_calls = Arc::new(AtomicUsize::new(0));
    let disconnect_counter = Arc::clone(&disconnect_calls);
    subscribe_connect_characteristics(
        Some(async move {
            gaia_sub_counter.fetch_add(1, Ordering::AcqRel);
            Ok::<(), btleplug::Error>(())
        }),
        BLE_CONNECT_OP_TIMEOUT,
        async move {
            disconnect_counter.fetch_add(1, Ordering::AcqRel);
        },
    )
    .await
    .expect("连接期仅订阅 1102 必须成功");
    assert_eq!(gaia_subscribes.load(Ordering::Acquire), 1);
    assert_eq!(disconnect_calls.load(Ordering::Acquire), 0);

    let fail_disconnects = Arc::new(AtomicUsize::new(0));
    let fail_disc_1 = Arc::clone(&fail_disconnects);
    let gaia_err = subscribe_connect_characteristics(
        Some(async {
            Err::<(), btleplug::Error>(btleplug::Error::Other("device disconnected".into()))
        }),
        BLE_CONNECT_OP_TIMEOUT,
        async move {
            fail_disc_1.fetch_add(1, Ordering::AcqRel);
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(gaia_err, TransportError::Io { .. }));
    assert_eq!(fail_disconnects.load(Ordering::Acquire), 1);
}

#[tokio::test]
async fn ff14_lazy_subscribe_guards_non_bt_state_and_is_idempotent() {
    let connected = AtomicBool::new(true);
    let ota_tx_flag = AtomicBool::new(false);
    let ota_lock = AsyncMutex::new(());
    let (gaia_tx, gaia_rx) = mpsc::channel(8);
    let gaia_queue = AsyncMutex::new(gaia_rx);
    gaia_tx
        .send(vec![0xFF, 0x01, 0x17, 0x01, 0x01])
        .await
        .expect("send mock GAIA notification");
    let gaia_pkt = read_from_queue(&gaia_queue, &connected, 50)
        .await
        .expect("read GAIA packet in non-BT state");
    assert_eq!(gaia_pkt, Some(vec![0xFF, 0x01, 0x17, 0x01, 0x01]));
    assert!(!ota_tx_flag.load(Ordering::Acquire));

    let guard_err = ensure_ota_tx_subscribed_with(
        &connected,
        &ota_tx_flag,
        &ota_lock,
        true,
        BLE_CONNECT_OP_TIMEOUT,
        || async {
            Err::<(), btleplug::Error>(btleplug::Error::Other(
                "Runtime Error: Authorization is insufficient.".into(),
            ))
        },
        map_ota_subscribe_error,
    )
    .await
    .unwrap_err();
    assert!(matches!(
        guard_err,
        TransportError::BleAttRejected {
            att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
            operation: "OTA_TX_FF14",
            ..
        }
    ));
    assert!(connected.load(Ordering::Acquire));
    assert!(!ota_tx_flag.load(Ordering::Acquire));

    let missing_err = ensure_ota_tx_subscribed_with(
        &connected,
        &ota_tx_flag,
        &ota_lock,
        false,
        BLE_CONNECT_OP_TIMEOUT,
        || async { Ok::<(), btleplug::Error>(()) },
        map_ota_subscribe_error,
    )
    .await
    .unwrap_err();
    assert!(matches!(missing_err, TransportError::Io { .. }));
    assert!(!ota_tx_flag.load(Ordering::Acquire));

    let disconnected_flag = AtomicBool::new(false);
    let disc_err = ensure_ota_tx_subscribed_with(
        &disconnected_flag,
        &ota_tx_flag,
        &ota_lock,
        true,
        BLE_CONNECT_OP_TIMEOUT,
        || async { Ok::<(), btleplug::Error>(()) },
        map_ota_subscribe_error,
    )
    .await
    .unwrap_err();
    assert_eq!(disc_err, TransportError::Disconnected);
    assert!(!ota_tx_flag.load(Ordering::Acquire));

    let subscribe_attempts = Arc::new(AtomicUsize::new(0));
    let attempts_first = Arc::clone(&subscribe_attempts);
    ensure_ota_tx_subscribed_with(
        &connected,
        &ota_tx_flag,
        &ota_lock,
        true,
        BLE_CONNECT_OP_TIMEOUT,
        move || async move {
            attempts_first.fetch_add(1, Ordering::AcqRel);
            Ok::<(), btleplug::Error>(())
        },
        map_ota_subscribe_error,
    )
    .await
    .expect("切回蓝牙态后 FF14 懒订阅必须成功");
    assert!(ota_tx_flag.load(Ordering::Acquire));
    assert_eq!(subscribe_attempts.load(Ordering::Acquire), 1);

    let attempts_second = Arc::clone(&subscribe_attempts);
    ensure_ota_tx_subscribed_with(
        &connected,
        &ota_tx_flag,
        &ota_lock,
        true,
        BLE_CONNECT_OP_TIMEOUT,
        move || async move {
            attempts_second.fetch_add(1, Ordering::AcqRel);
            Ok::<(), btleplug::Error>(())
        },
        map_ota_subscribe_error,
    )
    .await
    .expect("已订阅后应短路返回 Ok");
    assert_eq!(subscribe_attempts.load(Ordering::Acquire), 1);
}

#[tokio::test(start_paused = true)]
async fn ff14_lazy_subscribe_and_gaia_connect_subscribe_timeout_fail_bounded() {
    let connected = AtomicBool::new(true);
    let ota_tx_flag = AtomicBool::new(false);
    let ota_lock = AsyncMutex::new(());
    let timeout_err = ensure_ota_tx_subscribed_with(
        &connected,
        &ota_tx_flag,
        &ota_lock,
        true,
        BLE_CONNECT_OP_TIMEOUT,
        std::future::pending::<Result<(), btleplug::Error>>,
        map_ota_subscribe_error,
    )
    .await
    .unwrap_err();
    assert_eq!(
        timeout_err,
        TransportError::Timeout {
            timeout_ms: duration_to_timeout_ms(BLE_CONNECT_OP_TIMEOUT),
        }
    );
    assert!(connected.load(Ordering::Acquire));
    assert!(!ota_tx_flag.load(Ordering::Acquire));

    let disconnect_calls = Arc::new(AtomicUsize::new(0));
    let disconnect_counter = Arc::clone(&disconnect_calls);
    let gaia_timeout_err = subscribe_connect_characteristics(
        Some(std::future::pending::<Result<(), btleplug::Error>>()),
        BLE_CONNECT_OP_TIMEOUT,
        async move {
            disconnect_counter.fetch_add(1, Ordering::AcqRel);
        },
    )
    .await
    .unwrap_err();
    assert_eq!(
        gaia_timeout_err,
        TransportError::Timeout {
            timeout_ms: duration_to_timeout_ms(BLE_CONNECT_OP_TIMEOUT),
        }
    );
    assert_eq!(disconnect_calls.load(Ordering::Acquire), 1);
}

#[tokio::test(start_paused = true)]
async fn read_from_queue_reports_disconnected_when_timeout_hits_after_drop() {
    let (_tx, rx) = mpsc::channel::<Vec<u8>>(4);
    let queue = AsyncMutex::new(rx);
    let connected = Arc::new(AtomicBool::new(true));
    let flag = Arc::clone(&connected);
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        flag.store(false, Ordering::Release);
    });
    let err = read_from_queue(&queue, &connected, 100).await.unwrap_err();
    assert_eq!(err, TransportError::Disconnected);
}

#[tokio::test]
async fn retrieve_peripherals_fast_path_skips_active_scan_and_passive_mode_never_scans() {
    // 1. Active 模式：OS 缓存/已连外设快路径命中时，必须彻底跳过主动 start_scan（0 次调用）。
    let active_scan_calls = Arc::new(AtomicUsize::new(0));
    let calls_1 = Arc::clone(&active_scan_calls);
    let found = execute_ble_discovery_pipeline(
        BleScanMode::Active,
        || async { vec!["mm3a-cached-id"] },
        move || {
            let c = Arc::clone(&calls_1);
            async move {
                c.fetch_add(1, Ordering::AcqRel);
                Ok::<Vec<&str>, TransportError>(vec!["mm3a-scanned-id"])
            }
        },
    )
    .await
    .expect("快路径命中不应报错");
    assert_eq!(found, vec!["mm3a-cached-id"]);
    assert_eq!(
        active_scan_calls.load(Ordering::Acquire),
        0,
        "retrieve_peripherals 命中后严禁发起主动 start_scan"
    );

    // 2. PassiveCachedOnly 模式：即便缓存为空也绝不触发主动 start_scan。
    let calls_2 = Arc::clone(&active_scan_calls);
    let passive_empty = execute_ble_discovery_pipeline(
        BleScanMode::PassiveCachedOnly,
        || async { Vec::<&str>::new() },
        move || {
            let c = Arc::clone(&calls_2);
            async move {
                c.fetch_add(1, Ordering::AcqRel);
                Ok::<Vec<&str>, TransportError>(vec!["unexpected-scan"])
            }
        },
    )
    .await
    .expect("被动模式空结果不应报错");
    assert_eq!(passive_empty, Vec::<&str>::new());
    assert_eq!(
        active_scan_calls.load(Ordering::Acquire),
        0,
        "PassiveCachedOnly 模式严禁发起主动 start_scan"
    );

    // 3. Active 模式且快路径未命中：才允许回退至主动扫描。
    let calls_3 = Arc::clone(&active_scan_calls);
    let scanned = execute_ble_discovery_pipeline(
        BleScanMode::Active,
        || async { Vec::<&str>::new() },
        move || {
            let c = Arc::clone(&calls_3);
            async move {
                c.fetch_add(1, Ordering::AcqRel);
                Ok::<Vec<&str>, TransportError>(vec!["mm3a-scanned-id"])
            }
        },
    )
    .await
    .expect("主动扫描回退应成功");
    assert_eq!(scanned, vec!["mm3a-scanned-id"]);
    assert_eq!(active_scan_calls.load(Ordering::Acquire), 1);
}

#[tokio::test(start_paused = true)]
async fn active_scan_guard_stops_scan_on_normal_exit_and_start_error() {
    // 1. 正常完成：仅调用一次 async stop_scan，Drop 守卫已解除不重复停扫。
    let async_stops = Arc::new(AtomicUsize::new(0));
    let drop_stops = Arc::new(AtomicUsize::new(0));
    let a1 = Arc::clone(&async_stops);
    let d1 = Arc::clone(&drop_stops);
    run_active_scan_window_with_guard(
        || async { Ok::<(), &str>(()) },
        Duration::from_secs(3),
        Duration::from_millis(500),
        move || {
            let a = Arc::clone(&a1);
            async move {
                a.fetch_add(1, Ordering::AcqRel);
            }
        },
        move || {
            d1.fetch_add(1, Ordering::AcqRel);
        },
        |msg| TransportError::Io {
            message: msg.to_owned(),
        },
    )
    .await
    .expect("正常扫描窗口应成功退出");
    assert_eq!(async_stops.load(Ordering::Acquire), 1);
    assert_eq!(drop_stops.load(Ordering::Acquire), 0);

    // 2. start_scan 明确返回错误：未进入扫描态，不误调用 stop_scan。
    let err_async_stops = Arc::new(AtomicUsize::new(0));
    let err_drop_stops = Arc::new(AtomicUsize::new(0));
    let a2 = Arc::clone(&err_async_stops);
    let d2 = Arc::clone(&err_drop_stops);
    let err = run_active_scan_window_with_guard(
        || async { Err::<(), &str>("powered off") },
        Duration::from_secs(3),
        Duration::from_millis(500),
        move || {
            let a = Arc::clone(&a2);
            async move {
                a.fetch_add(1, Ordering::AcqRel);
            }
        },
        move || {
            d2.fetch_add(1, Ordering::AcqRel);
        },
        |msg| TransportError::Io {
            message: msg.to_owned(),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err, TransportError::Io { .. }));
    assert_eq!(err_async_stops.load(Ordering::Acquire), 0);
    assert_eq!(err_drop_stops.load(Ordering::Acquire), 0);
}

#[tokio::test(start_paused = true)]
async fn active_scan_guard_stops_scan_on_start_timeout_and_select_cancellation() {
    // 1. start_scan 超时：底层可能已启动扫描，必须尽力执行一次 stop_scan 后返回 Timeout。
    let tmo_async_stops = Arc::new(AtomicUsize::new(0));
    let tmo_drop_stops = Arc::new(AtomicUsize::new(0));
    let a3 = Arc::clone(&tmo_async_stops);
    let d3 = Arc::clone(&tmo_drop_stops);
    let tmo_err = run_active_scan_window_with_guard(
        std::future::pending::<Result<(), &str>>,
        Duration::from_secs(2),
        Duration::from_millis(500),
        move || {
            let a = Arc::clone(&a3);
            async move {
                a.fetch_add(1, Ordering::AcqRel);
            }
        },
        move || {
            d3.fetch_add(1, Ordering::AcqRel);
        },
        |msg| TransportError::Io {
            message: msg.to_owned(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(tmo_err, TransportError::Timeout { timeout_ms: 2_000 });
    assert_eq!(tmo_async_stops.load(Ordering::Acquire), 1);
    assert_eq!(tmo_drop_stops.load(Ordering::Acquire), 0);

    // 2. tokio::select! 在 sleep 中途取消/Drop Future：RAII 守卫必须在 Drop 时触发停扫，绝不泄漏 1M PHY 扫描。
    let cancel_async_stops = Arc::new(AtomicUsize::new(0));
    let cancel_drop_stops = Arc::new(AtomicUsize::new(0));
    let a4 = Arc::clone(&cancel_async_stops);
    let d4 = Arc::clone(&cancel_drop_stops);
    tokio::select! {
        _ = run_active_scan_window_with_guard(
            || async { Ok::<(), &str>(()) },
            Duration::from_secs(3),
            Duration::from_secs(10),
            move || {
                let a = Arc::clone(&a4);
                async move {
                    a.fetch_add(1, Ordering::AcqRel);
                }
            },
            move || {
                d4.fetch_add(1, Ordering::AcqRel);
            },
            |msg| TransportError::Io {
                message: msg.to_owned(),
            },
        ) => {
            panic!("扫描窗口应在被取消前一直等待");
        }
        () = tokio::time::sleep(Duration::from_millis(100)) => {}
    }
    assert_eq!(cancel_async_stops.load(Ordering::Acquire), 0);
    assert_eq!(
        cancel_drop_stops.load(Ordering::Acquire),
        1,
        "Future 中途被取消时 RAII 守卫必须触发 stop_scan"
    );
}

#[test]
fn stage2_negative_cache_blocks_within_ttl_expires_and_bounds_capacity() {
    let t0 = Instant::now();
    let mut cache = NegativeProbeCache::default_cache();
    assert_eq!(cache.ttl(), DEFAULT_NEGATIVE_PROBE_TTL);
    assert_eq!(cache.max_entries(), DEFAULT_NEGATIVE_PROBE_MAX_ENTRIES);

    assert!(!cache.is_blocked_at("bluetrum-earbud-1", t0));
    cache.record_failure_at("bluetrum-earbud-1", t0);

    // TTL（5 min）内必须拦截重复 Stage-2 连接探针。
    assert!(cache.is_blocked_at("bluetrum-earbud-1", t0 + Duration::from_secs(1)));
    assert!(cache.is_blocked_at("bluetrum-earbud-1", t0 + Duration::from_secs(299)));

    // 到达/超过 TTL 自动过期并清理条目。
    assert!(!cache.is_blocked_at("bluetrum-earbud-1", t0 + Duration::from_secs(300)));
    assert!(cache.is_empty());

    // 容量上限淘汰最旧条目，同时优先淘汰已过期条目。
    let mut bounded = NegativeProbeCache::new(Duration::from_secs(60), 2);
    bounded.record_failure_at("dev-a", t0);
    bounded.record_failure_at("dev-b", t0 + Duration::from_secs(10));
    bounded.record_failure_at("dev-c", t0 + Duration::from_secs(20));
    assert_eq!(bounded.len(), 2);
    assert!(!bounded.is_blocked_at("dev-a", t0 + Duration::from_secs(25)));
    assert!(bounded.is_blocked_at("dev-b", t0 + Duration::from_secs(25)));
    assert!(bounded.is_blocked_at("dev-c", t0 + Duration::from_secs(25)));

    // 自愈移除与清空。
    assert!(bounded.remove("dev-b"));
    assert!(!bounded.is_blocked_at("dev-b", t0 + Duration::from_secs(25)));
    bounded.clear();
    assert!(bounded.is_empty());
}

#[test]
fn ble_disconnect_classifier_catches_adapter_power_off_and_sleep_wake_errors() {
    for sample in [
        "Bluetooth is powered off",
        "The adapter is not powered on",
        "CoreBluetooth central manager is resetting",
        "Software caused connection abort",
        "Connection was reset by peer",
        "The device is unreachable",
        "Radio is off",
        "Bluetooth is turned off",
    ] {
        let err = btleplug::Error::Other(sample.into());
        assert!(
            is_ble_disconnect_error(&err),
            "休眠唤醒/适配器关闭错误必须识别为断连：{sample}"
        );
        assert_eq!(map_gaia_write_error(&err), TransportError::Disconnected);
        assert_eq!(map_ota_write_error(&err), TransportError::Disconnected);
    }
}

#[tokio::test]
async fn ota_subscribe_rejects_disconnected_even_if_cached_subscribed_flag_was_true() {
    let connected = AtomicBool::new(false);
    let ota_tx_subscribed = AtomicBool::new(true);
    let lock = AsyncMutex::new(());
    let err = ensure_ota_tx_subscribed_with(
        &connected,
        &ota_tx_subscribed,
        &lock,
        true,
        BLE_CONNECT_OP_TIMEOUT,
        || async { Ok::<(), btleplug::Error>(()) },
        map_ota_subscribe_error,
    )
    .await
    .unwrap_err();
    assert_eq!(err, TransportError::Disconnected);
}

#[tokio::test(start_paused = true)]
async fn notification_pump_evicts_zombie_handle_when_os_link_drops_with_open_stream() {
    // 复现 CoreBluetooth notifications() 广播流永不关闭的场景：
    // 流始终 Pending，但本地 OS 连接态探针回报 Disconnected -> 通知泵必须立即翻转 connected 与 ota_tx_subscribed。
    struct NeverEndingStream;
    impl futures_core::Stream for NeverEndingStream {
        type Item = ValueNotification;
        fn poll_next(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Self::Item>> {
            std::task::Poll::Pending
        }
    }

    let (gaia_tx, _gaia_rx) = mpsc::channel(4);
    let (ota_tx, _ota_rx) = mpsc::channel(4);
    let connected = Arc::new(AtomicBool::new(true));
    let ota_subscribed = Arc::new(AtomicBool::new(true));
    let checks = Arc::new(AtomicUsize::new(0));
    let checks_clone = Arc::clone(&checks);

    run_notification_pump_with_liveness(
        Box::pin(NeverEndingStream),
        gaia_tx,
        ota_tx,
        Arc::clone(&connected),
        Arc::clone(&ota_subscribed),
        Duration::from_secs(5),
        move || {
            let n = checks_clone.fetch_add(1, Ordering::AcqRel);
            async move {
                if n == 0 {
                    PeripheralLiveness::Connected
                } else {
                    PeripheralLiveness::Disconnected
                }
            }
        },
    )
    .await;

    assert_eq!(checks.load(Ordering::Acquire), 2);
    assert!(!connected.load(Ordering::Acquire));
    assert!(!ota_subscribed.load(Ordering::Acquire));
}

#[test]
fn h04_empty_discovered_services_is_transient_and_never_poisons_negative_cache() {
    // BlueZ ServicesResolved 未就绪或 CoreBluetooth 断连竞态时 discover_services() 可能返回空服务表，
    // 必须归类为 TransientFailure（绝不归类为 ConfirmedNotMm3a 污染 5 分钟负缓存）。
    assert_eq!(
        classify_stage2_discovered_services(Vec::new()),
        Stage2ProbeOutcome::TransientFailure
    );
    assert_eq!(
        classify_stage2_discovered_services(vec![
            "00001800-0000-1000-8000-00805f9b34fb".to_owned()
        ]),
        Stage2ProbeOutcome::ConfirmedNotMm3a
    );
    assert_eq!(
        classify_stage2_discovered_services(vec![GAIA_SERVICE_UUID.to_owned()]),
        Stage2ProbeOutcome::Verified {
            service_uuids: vec![GAIA_SERVICE_UUID.to_owned()],
            has_gaia: true,
            has_ota: false,
        }
    );
}

#[test]
fn h05_stage2_gate_blocks_unsolicited_discover_services_on_unrelated_connected_peripherals() {
    // 1. 本地内存 GATT 缓存已非空（且不含 1100/FF12，如蓝牙鼠标 HID 0x1812）：零射频直接拒绝。
    assert!(!should_enter_stage2_gatt_probe(
        false,
        &[],
        &["00001812-0000-1000-8000-00805f9b34fb"],
        &[BLUETRUM_BLE_COMPANY_ID],
        Some("MOONDROP MM3A"),
    ));
    // 2. 非服务检索路径下，无关已连接外设（非 Bluetrum 厂商且无 MM3A 名称）严禁进入 Stage-2 探针。
    assert!(!should_enter_stage2_gatt_probe(
        false,
        &[],
        &[],
        &[0x004C], // Apple
        Some("AirPods Pro"),
    ));
    // 3. 广播已明确声明非 MM3A 服务（如 HID 0x1812）同样拒绝。
    assert!(!should_enter_stage2_gatt_probe(
        false,
        &["00001812-0000-1000-8000-00805f9b34fb"],
        &[],
        &[],
        Some("MX Master 3S"),
    ));
    // 4. 仅当 OS retrieve_peripherals(FF12/1100) 显式命中，或满足 MM3A 广播候选且内存 GATT 尚空时允许。
    assert!(should_enter_stage2_gatt_probe(true, &[], &[], &[], None));
    assert!(should_enter_stage2_gatt_probe(
        false,
        &[],
        &[],
        &[BLUETRUM_BLE_COMPANY_ID],
        None,
    ));
}

#[test]
fn h05_kept_open_probe_guard_registry_disarms_on_handoff_and_stays_armed_on_timeout_drop() {
    let registry = KeptOpenGuardRegistry::default();
    let cand1_disarmed = Arc::new(AtomicBool::new(false));
    let cand2_disarmed = Arc::new(AtomicBool::new(false));

    registry.register("ble-cand-1", &cand1_disarmed);
    registry.register("ble-cand-2", &cand2_disarmed);

    // 模拟 NativeBleTransport::connect 接管 cand-1：其保留守卫被自动解除，不会在后续 Drop 时误断连。
    registry.disarm("ble-cand-1");
    assert!(cand1_disarmed.load(Ordering::Acquire));

    // 模拟外层超时丢弃未消费的 cand-2：其保留守卫仍保持 armed，Drop 时自动触发异步断连清理。
    assert!(!cand2_disarmed.load(Ordering::Acquire));
    registry.prune_id("ble-cand-2");
    assert!(!cand2_disarmed.load(Ordering::Acquire));
}
