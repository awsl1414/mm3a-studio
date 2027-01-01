//! `native_ble` 服务过滤、两阶段探针、写超时恢复与 `FF14` 懒订阅回归测试。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use btleplug::api::{CharPropFlags, WriteType};
use mm3a_protocol::constants::{
    BLE_ATT_ERR_INSUFFICIENT_AUTH, BLUETRUM_BLE_COMPANY_ID, GAIA_SERVICE_UUID, OTA_SERVICE_UUID,
};
use tokio::sync::{Mutex as AsyncMutex, mpsc};

use super::gatt::{
    BLE_CONNECT_OP_TIMEOUT, BLE_IS_CONNECTED_TIMEOUT, ensure_ota_tx_subscribed_with,
    filter_mm3a_ble_services, has_cached_mm3a_gatt_table, is_att_insufficient_authorization_error,
    map_gaia_write_error, map_ota_subscribe_error, map_ota_write_error, select_gaia_write_type,
    subscribe_connect_characteristics,
};
use super::io::{
    BLE_WRITE_GAIA_TIMEOUT, BLE_WRITE_OTA_STALL_RETRY_TIMEOUT, BLE_WRITE_OTA_TIMEOUT,
    await_ble_is_connected_with_timeout, await_ble_ota_write_with_recovery,
    await_ble_write_with_timeout, duration_to_timeout_ms, read_from_queue,
};
use super::scan::{is_mm3a_ble_probe_candidate, should_keep_probe_connection};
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
    let err = read_from_queue(&queue, &connected, 100)
        .await
        .unwrap_err();
    assert_eq!(err, TransportError::Disconnected);
}
