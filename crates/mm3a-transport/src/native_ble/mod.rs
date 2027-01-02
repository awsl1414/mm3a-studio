//! 基于 `btleplug` 的跨平台原生 BLE GATT 扫描与 `NativeBleTransport` 实现（`native-ble` feature）。
//!
//! 严格按 GATT 服务 UUID（`00001100-...` GAIA 与 `0000FF12-...` FOTA）执行 Fail-Closed 门控，
//! 严禁仅凭广播名含 `"MM3A"` 放行；后台独立任务转发 `1102`/`FF14` 通知至有界异步队列。

mod adapter_pool;
#[cfg(test)]
mod fast_scan_tests;
mod gatt;
mod io;
mod negative_cache;
mod probe_guard;
mod scan;
mod scan_window;
mod stage2;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use btleplug::api::{Characteristic, Peripheral as _, WriteType};
use btleplug::platform::Peripheral;
use mm3a_protocol::constants::{
    BLE_GAIA_MAX_RX_LEN, GAIA_RX_CHAR_UUID, GAIA_TX_CHAR_UUID, OTA_RX_CHAR_UUID, OTA_TX_CHAR_UUID,
};
use tokio::sync::{Mutex as AsyncMutex, mpsc};
use tokio::task::JoinHandle;
use tokio::time::timeout;

use self::adapter_pool::remember_verified_mm3a_ble_peripheral;
pub use self::adapter_pool::{
    BLE_ADAPTER_READY_TIMEOUT, BleAdapterDiagnostic, BleAdapterReadiness,
    clear_last_known_mm3a_ble_ids, invalidate_cached_ble_adapters, last_ble_adapter_diagnostic,
    last_known_mm3a_ble_ids, list_ble_adapters, remember_verified_mm3a_ble_id,
    set_last_known_mm3a_ble_ids,
};
pub use self::gatt::{
    BLE_CONNECT_OP_TIMEOUT, BLE_DISCONNECT_TIMEOUT, BLE_IS_CONNECTED_TIMEOUT, BLE_MIN_ATT_MTU,
    effective_ble_mtu, filter_mm3a_ble_services, has_cached_mm3a_gatt_table,
};
use self::gatt::{
    BLE_GATT_PROBE_DISCONNECT_TIMEOUT, check_peripheral_is_connected,
    connect_peripheral_with_timeout, disconnect_peripheral_best_effort,
    ensure_gatt_services_discovered, ensure_ota_tx_subscribed_with, is_ble_disconnect_error,
    map_gaia_write_error, map_ota_subscribe_error, map_ota_write_error, select_gaia_write_type,
    subscribe_connect_characteristics,
};
#[cfg(any(target_os = "macos", test))]
pub use self::io::BLE_WRITE_OTA_STALL_RETRY_TIMEOUT;
use self::io::{
    BLE_NOTIFICATION_QUEUE_CAPACITY, await_ble_ota_write_with_recovery,
    await_ble_write_with_timeout, duration_to_timeout_ms, read_from_queue, spawn_notification_pump,
};
pub use self::io::{BLE_WRITE_GAIA_TIMEOUT, BLE_WRITE_OTA_TIMEOUT};
pub use self::negative_cache::{
    DEFAULT_NEGATIVE_PROBE_MAX_ENTRIES, DEFAULT_NEGATIVE_PROBE_TTL, NegativeProbeCache,
    TRANSIENT_MM3A_NAME_NEGATIVE_PROBE_TTL, clear_stage2_probe_negative_cache,
    is_stage2_probe_negatively_cached,
};
use self::probe_guard::disarm_kept_open_probe_guard;
pub use self::scan::{
    BLE_SCAN_EARLY_EXIT_COALESCE, BleScanMode, BleScanOptions, DiscoveredBlePeripheral,
    disconnect_discovered_peripheral, discover_cached_mm3a_ble_peripherals,
    is_mm3a_ble_probe_candidate, scan_mm3a_ble_peripherals, scan_mm3a_ble_peripherals_with_mode,
    scan_mm3a_ble_peripherals_with_options, should_keep_probe_connection,
};
use crate::identity::BleDeviceIdentity;
use crate::traits::{BleTransport, BoxFuture, GaiaTransport, TransportError};

/// 封装真实 `btleplug::platform::Peripheral` 的对象安全 `BleTransport` 与 `GaiaTransport` 实现。
#[derive(Debug)]
pub struct NativeBleTransport {
    peripheral: Peripheral,
    identity: BleDeviceIdentity,
    gaia_rx: Option<Characteristic>,
    gaia_tx: Option<Characteristic>,
    ota_rx: Option<Characteristic>,
    ota_tx: Option<Characteristic>,
    gaia_rx_queue: AsyncMutex<mpsc::Receiver<Vec<u8>>>,
    ota_rx_queue: AsyncMutex<mpsc::Receiver<Vec<u8>>>,
    /// `OTA TX (FF14)` CCCD 是否已订阅：连接期始终置 `false`（绝不写 CCCD），
    /// 仅在 OTA 入口（设备已确保处于蓝牙模式）按需懒订阅。
    ota_tx_subscribed: Arc<AtomicBool>,
    ota_subscribe_lock: AsyncMutex<()>,
    /// 串行化 `GAIA RX (1101)` 与 `OTA RX (FF15)` 底层 ATT 写入，防止单 ATT 通道并发交叉写入。
    write_lock: AsyncMutex<()>,
    connected: Arc<AtomicBool>,
    disconnect_requested: AtomicBool,
    pump_handle: Mutex<Option<JoinHandle<()>>>,
}

/// 建连握手中途被外层超时或取消 Drop 时的兜底断连守卫。
struct ConnectCleanupGuard {
    peripheral: Option<Peripheral>,
}

impl ConnectCleanupGuard {
    const fn new(peripheral: Peripheral) -> Self {
        Self {
            peripheral: Some(peripheral),
        }
    }

    fn disarm(&mut self) {
        self.peripheral = None;
    }
}

impl Drop for ConnectCleanupGuard {
    fn drop(&mut self) {
        if let Some(peripheral) = self.peripheral.take()
            && let Ok(handle) = tokio::runtime::Handle::try_current()
        {
            handle.spawn(async move {
                disconnect_peripheral_best_effort(&peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT)
                    .await;
            });
        }
    }
}

async fn open_ble_notification_stream(
    peripheral: &Peripheral,
) -> Result<
    std::pin::Pin<Box<dyn futures_core::Stream<Item = btleplug::api::ValueNotification> + Send>>,
    TransportError,
> {
    match timeout(BLE_CONNECT_OP_TIMEOUT, peripheral.notifications()).await {
        Ok(Ok(stream)) => Ok(stream),
        Ok(Err(err)) => {
            disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT).await;
            Err(TransportError::Io {
                message: format!("获取 BLE 通知流失败：{err}"),
            })
        }
        Err(_) => {
            disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT).await;
            Err(TransportError::Timeout {
                timeout_ms: duration_to_timeout_ms(BLE_CONNECT_OP_TIMEOUT),
            })
        }
    }
}

impl NativeBleTransport {
    /// 连接到真实 BLE 外设、发现 GATT 服务、强制校验目标服务 UUID，仅订阅 `1102` 并启动通知转发任务；
    /// `FF14` 保持延迟至 OTA 入口按需懒订阅。
    pub async fn connect(
        peripheral: Peripheral,
        advertised_name: Option<String>,
    ) -> Result<Self, TransportError> {
        // 接管外设所有权前先解除 Stage-2 探针保留守卫，并立即由 ConnectCleanupGuard 接棒兜底。
        disarm_kept_open_probe_guard(&peripheral.id().to_string());
        let mut connect_guard = ConnectCleanupGuard::new(peripheral.clone());
        let already_connected = check_peripheral_is_connected(&peripheral).await;
        if !already_connected && let Err(err) = connect_peripheral_with_timeout(&peripheral).await {
            connect_guard.disarm();
            return Err(err);
        }
        if let Err(err) = ensure_gatt_services_discovered(&peripheral, already_connected).await {
            // ensure_gatt_services_discovered 失败路径已显式完成断连，解除守卫避免重复派发断连任务。
            connect_guard.disarm();
            return Err(err);
        }

        let service_uuids: Vec<String> = peripheral
            .services()
            .into_iter()
            .map(|svc| svc.uuid.to_string())
            .collect();
        let identity = BleDeviceIdentity {
            peripheral_id: Some(peripheral.id().to_string()),
            service_uuids,
            advertised_name,
            reported_serial: None,
        };
        if let Err(rej) = identity.verify_ble_fail_closed() {
            connect_guard.disarm();
            disconnect_peripheral_best_effort(&peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT).await;
            return Err(TransportError::IdentityRejected(rej));
        }
        remember_verified_mm3a_ble_peripheral(&peripheral.id());

        let chars = peripheral.characteristics();
        let find_char = |target_uuid: &str| -> Option<Characteristic> {
            chars
                .iter()
                .find(|c| c.uuid.to_string().eq_ignore_ascii_case(target_uuid))
                .cloned()
        };
        let gaia_rx = find_char(GAIA_RX_CHAR_UUID);
        let gaia_tx = find_char(GAIA_TX_CHAR_UUID);
        let ota_rx = find_char(OTA_RX_CHAR_UUID);
        let ota_tx = find_char(OTA_TX_CHAR_UUID);
        tracing::info!(
            peripheral_id = %peripheral.id(),
            has_gaia = gaia_rx.is_some() && gaia_tx.is_some(),
            has_ota = ota_rx.is_some() && ota_tx.is_some(),
            "原生 BLE 外设建链并完成 GATT 特征发现"
        );

        let notif_stream = match open_ble_notification_stream(&peripheral).await {
            Ok(stream) => stream,
            Err(err) => {
                connect_guard.disarm();
                return Err(err);
            }
        };

        // 连接期仅订阅 GAIA TX (1102)，严禁触碰 OTA TX (FF14)：
        // macOS CoreBluetooth 实测在 USB/非蓝牙背景下对 FF14 调用 setNotifyValue(true)
        // 会静默挂死超过 10 s，触发 5 s 连接超时后会把健康的 GAIA 会话误踢断。
        if let Err(err) = subscribe_connect_characteristics(
            gaia_tx.as_ref().map(|ch| peripheral.subscribe(ch)),
            BLE_CONNECT_OP_TIMEOUT,
            disconnect_peripheral_best_effort(&peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT),
        )
        .await
        {
            connect_guard.disarm();
            return Err(err);
        }

        let (gaia_tx_sender, gaia_rx_receiver) = mpsc::channel(BLE_NOTIFICATION_QUEUE_CAPACITY);
        let (ota_tx_sender, ota_rx_receiver) = mpsc::channel(BLE_NOTIFICATION_QUEUE_CAPACITY);
        let connected = Arc::new(AtomicBool::new(true));
        let ota_tx_subscribed = Arc::new(AtomicBool::new(false));
        let handle = spawn_notification_pump(
            peripheral.clone(),
            notif_stream,
            gaia_tx_sender,
            ota_tx_sender,
            Arc::clone(&connected),
            Arc::clone(&ota_tx_subscribed),
        );
        connect_guard.disarm();

        Ok(Self {
            peripheral,
            identity,
            gaia_rx,
            gaia_tx,
            ota_rx,
            ota_tx,
            gaia_rx_queue: AsyncMutex::new(gaia_rx_receiver),
            ota_rx_queue: AsyncMutex::new(ota_rx_receiver),
            ota_tx_subscribed,
            ota_subscribe_lock: AsyncMutex::new(()),
            write_lock: AsyncMutex::new(()),
            connected,
            disconnect_requested: AtomicBool::new(false),
            pump_handle: Mutex::new(Some(handle)),
        })
    }

    /// 返回是否已发现并持有 GAIA 收发特征（`1101`/`1102`）。
    pub fn has_gaia_characteristics(&self) -> bool {
        self.gaia_rx.is_some() && self.gaia_tx.is_some()
    }

    /// 返回是否已发现并持有 OTA 收发特征（`FF15`/`FF14`）。
    pub fn has_ota_characteristics(&self) -> bool {
        self.ota_rx.is_some() && self.ota_tx.is_some()
    }

    /// 返回 `OTA TX (FF14)` 通知特征当前是否已完成 CCCD 订阅。
    pub fn is_ota_tx_subscribed(&self) -> bool {
        self.ota_tx_subscribed.load(Ordering::Acquire)
    }

    /// 按需懒订阅 `OTA TX (FF14)` 通知：连接期完全不触碰 `FF14`，仅在 OTA 入口（设备已确保处于蓝牙模式）首次订阅且幂等。
    pub async fn ensure_ota_tx_subscribed(&self) -> Result<(), TransportError> {
        let ota_tx = self.ota_tx.as_ref();
        let res = ensure_ota_tx_subscribed_with(
            &self.connected,
            &self.ota_tx_subscribed,
            &self.ota_subscribe_lock,
            ota_tx.is_some(),
            BLE_CONNECT_OP_TIMEOUT,
            || async {
                match ota_tx {
                    Some(ch) => self.peripheral.subscribe(ch).await,
                    None => Err(btleplug::Error::Other(
                        "missing OTA TX (FF14) characteristic".into(),
                    )),
                }
            },
            map_ota_subscribe_error,
        )
        .await;
        if matches!(res, Err(TransportError::Disconnected)) {
            self.teardown_after_disconnect_or_timeout().await;
            return Err(TransportError::Disconnected);
        }
        if matches!(
            res,
            Err(TransportError::Io { .. } | TransportError::Timeout { .. })
        ) && !self.is_still_connected().await
        {
            self.teardown_after_disconnect_or_timeout().await;
            return Err(TransportError::Disconnected);
        }
        res
    }

    fn mark_disconnected(&self) {
        self.connected.store(false, Ordering::Release);
        self.ota_tx_subscribed.store(false, Ordering::Release);
        self.abort_pump_task();
    }

    /// 断连或硬超时后立即终止通知泵，并尽力取消底层 `CoreBluetooth`/BLE 连接以释放外设句柄。
    async fn teardown_after_disconnect_or_timeout(&self) {
        self.mark_disconnected();
        if !self.disconnect_requested.swap(true, Ordering::AcqRel) {
            disconnect_peripheral_best_effort(&self.peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT)
                .await;
        }
    }

    fn abort_pump_task(&self) {
        if let Some(handle) = self
            .pump_handle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            handle.abort();
        }
    }

    async fn is_still_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
            && check_peripheral_is_connected(&self.peripheral).await
    }
}

impl Drop for NativeBleTransport {
    fn drop(&mut self) {
        self.mark_disconnected();
        // btleplug 的 CoreBluetoothInternal::drop 仅 stopScan 不会自动取消外设连接；
        // 若句柄未先显式 disconnect() 即被丢弃，则在当前 Tokio 运行时内尽力限时断开。
        if !self.disconnect_requested.swap(true, Ordering::AcqRel)
            && let Ok(handle) = tokio::runtime::Handle::try_current()
        {
            let peripheral = self.peripheral.clone();
            handle.spawn(async move {
                disconnect_peripheral_best_effort(&peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT)
                    .await;
            });
        }
    }
}

impl GaiaTransport for NativeBleTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            let _write_guard = self.write_lock.lock().await;
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            if pdu.len() > BLE_GAIA_MAX_RX_LEN {
                return Err(TransportError::Io {
                    message: format!(
                        "BLE GAIA 入站 PDU 长度 {} 超过固件上限 {BLE_GAIA_MAX_RX_LEN} B",
                        pdu.len()
                    ),
                });
            }
            let Some(ref ch) = self.gaia_rx else {
                return Err(TransportError::Io {
                    message: "当前 BLE 外设未暴露 GAIA RX (1101) 特征".to_owned(),
                });
            };
            let write_type = select_gaia_write_type(ch.properties);
            if let Err(mapped) = await_ble_write_with_timeout(
                self.peripheral.write(ch, pdu, write_type),
                BLE_WRITE_GAIA_TIMEOUT,
                map_gaia_write_error,
            )
            .await
            {
                if matches!(
                    mapped,
                    TransportError::Disconnected | TransportError::Timeout { .. }
                ) {
                    self.teardown_after_disconnect_or_timeout().await;
                    return Err(mapped);
                }
                if !matches!(mapped, TransportError::BleAttRejected { .. })
                    && !self.is_still_connected().await
                {
                    self.teardown_after_disconnect_or_timeout().await;
                    return Err(TransportError::Disconnected);
                }
                return Err(mapped);
            }
            Ok(())
        })
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(
            async move { read_from_queue(&self.gaia_rx_queue, &self.connected, timeout_ms).await },
        )
    }

    fn max_rx_payload_len(&self) -> usize {
        BLE_GAIA_MAX_RX_LEN
    }

    fn negotiated_mtu(&self) -> usize {
        effective_ble_mtu(self.peripheral.mtu())
    }

    fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }
}

impl BleTransport for NativeBleTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        <Self as GaiaTransport>::write_gaia(self, pdu)
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        <Self as GaiaTransport>::read_gaia_notification(self, timeout_ms)
    }

    fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            self.ensure_ota_tx_subscribed().await?;
            let _write_guard = self.write_lock.lock().await;
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            let Some(ref ch) = self.ota_rx else {
                return Err(TransportError::Io {
                    message: "当前 BLE 外设未暴露 OTA RX (FF15) 特征".to_owned(),
                });
            };
            #[cfg(target_os = "macos")]
            let stall_retry = Some(BLE_WRITE_OTA_STALL_RETRY_TIMEOUT);
            #[cfg(not(target_os = "macos"))]
            let stall_retry = None;

            if let Err(err) = await_ble_ota_write_with_recovery(
                BLE_WRITE_OTA_TIMEOUT,
                stall_retry,
                || self.peripheral.write(ch, data, WriteType::WithoutResponse),
                || self.is_still_connected(),
                map_ota_write_error,
            )
            .await
            {
                if matches!(
                    err,
                    TransportError::Disconnected | TransportError::Timeout { .. }
                ) {
                    self.teardown_after_disconnect_or_timeout().await;
                }
                return Err(err);
            }
            Ok(())
        })
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            self.ensure_ota_tx_subscribed().await?;
            read_from_queue(&self.ota_rx_queue, &self.connected, timeout_ms).await
        })
    }

    fn drain_stale_ota_notifications(
        &self,
        max_reads: usize,
    ) -> BoxFuture<'_, Result<usize, TransportError>> {
        Box::pin(async move {
            // 无论 max_reads 是否为 0，均先确保 FF14 通知就绪，避免首包 Auth/Version 发出后漏收 91 00 01 回复。
            self.ensure_ota_tx_subscribed().await?;
            let mut drained = 0;
            for _ in 0..max_reads {
                match read_from_queue(&self.ota_rx_queue, &self.connected, 0).await? {
                    Some(_) => drained += 1,
                    None => break,
                }
            }
            Ok(drained)
        })
    }

    fn identity(&self) -> Option<&BleDeviceIdentity> {
        Some(&self.identity)
    }

    fn negotiated_mtu(&self) -> usize {
        effective_ble_mtu(self.peripheral.mtu())
    }

    fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        Box::pin(async move {
            let was_connected = self.connected.swap(false, Ordering::AcqRel);
            let already_requested = self.disconnect_requested.swap(true, Ordering::AcqRel);
            self.mark_disconnected();
            if already_requested && !was_connected {
                return Ok(());
            }
            match timeout(BLE_DISCONNECT_TIMEOUT, self.peripheral.disconnect()).await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(err)) if is_ble_disconnect_error(&err) => Ok(()),
                Ok(Err(err)) => Err(TransportError::Io {
                    message: format!("断开 BLE 连接失败：{err}"),
                }),
                Err(_) => Err(TransportError::Timeout {
                    timeout_ms: duration_to_timeout_ms(BLE_DISCONNECT_TIMEOUT),
                }),
            }
        })
    }
}
