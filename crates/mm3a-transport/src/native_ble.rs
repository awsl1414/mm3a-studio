//! 基于 `btleplug` 的跨平台原生 BLE GATT 扫描与 `NativeBleTransport` 实现（`native-ble` feature）。
//!
//! 严格按 GATT 服务 UUID（`00001100-...` GAIA 与 `0000FF12-...` FOTA）执行 Fail-Closed 门控，
//! 严禁仅凭广播名含 `"MM3A"` 放行；后台独立任务转发 `1102`/`FF14` 通知至有界异步队列。

use std::future::poll_fn;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use btleplug::api::{
    Central as _, CharPropFlags, Characteristic, Manager as _, Peripheral as _, ScanFilter,
    WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures_core::Stream;
use mm3a_protocol::constants::{
    BLE_ATT_ERR_INSUFFICIENT_AUTH, BLE_GAIA_MAX_RX_LEN, GAIA_RX_CHAR_UUID, GAIA_SERVICE_UUID,
    GAIA_TX_CHAR_UUID, OTA_RX_CHAR_UUID, OTA_SERVICE_UUID, OTA_TX_CHAR_UUID,
};
use tokio::sync::{Mutex as AsyncMutex, mpsc};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use crate::identity::BleDeviceIdentity;
use crate::traits::{BleTransport, BoxFuture, GaiaTransport, TransportError};

/// BLE 规范最小合法 ATT MTU（协商未完成或平台返回 0 时保守回退值）。
pub const BLE_MIN_ATT_MTU: usize = 23;
/// 单个 BLE 通知转发队列的有界容量（防止慢消费导致无界内存增长）。
const BLE_NOTIFICATION_QUEUE_CAPACITY: usize = 256;

/// 枚举本机可用的 BLE 适配器列表。
pub async fn list_ble_adapters() -> Result<Vec<Adapter>, TransportError> {
    let manager = Manager::new().await.map_err(|err| TransportError::Io {
        message: format!("btleplug 管理器初始化失败：{err}"),
    })?;
    manager.adapters().await.map_err(|err| TransportError::Io {
        message: format!("枚举 BLE 适配器失败：{err}"),
    })
}

/// 纯函数：判断给定 GATT Service UUID 集合是否包含 MM3A 的 GAIA 服务（`1100`）与 OTA 服务（`FF12`）。
///
/// 返回 `(has_gaia_service, has_ota_service)`；绝不检查广播名称，确保 Fail-Closed。
pub fn filter_mm3a_ble_services(service_uuids: &[&str]) -> (bool, bool) {
    let mut has_gaia = false;
    let mut has_ota = false;
    for uuid in service_uuids {
        let trimmed = uuid.trim();
        if trimmed.eq_ignore_ascii_case(GAIA_SERVICE_UUID) {
            has_gaia = true;
        }
        if trimmed.eq_ignore_ascii_case(OTA_SERVICE_UUID) {
            has_ota = true;
        }
    }
    (has_gaia, has_ota)
}

/// 将平台报告的 ATT MTU 归一化为有效 MTU（低于 `23 B` 时保守回退 `23 B`）。
pub const fn effective_ble_mtu(reported_mtu: u16) -> usize {
    let mtu = reported_mtu as usize;
    if mtu < BLE_MIN_ATT_MTU {
        BLE_MIN_ATT_MTU
    } else {
        mtu
    }
}

/// 经 GATT 服务 UUID 过滤并通过 `BleDeviceIdentity::verify_ble_fail_closed` 校验的 BLE 外设。
#[derive(Debug, Clone)]
pub struct DiscoveredBlePeripheral {
    pub peripheral: Peripheral,
    pub identity: BleDeviceIdentity,
    pub has_gaia_service: bool,
    pub has_ota_service: bool,
}

/// 扫描附近暴露 MM3A GATT 服务（`00001100-...` 或 `0000FF12-...`）的 BLE 外设。
///
/// 严禁仅凭广播名含 `"MM3A"` 放行：若广播服务列表未声明目标 UUID 则直接跳过。
pub async fn scan_mm3a_ble_peripherals(
    scan_duration: Duration,
) -> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    let adapters = list_ble_adapters().await?;
    let mut out = Vec::new();

    for adapter in adapters {
        adapter
            .start_scan(ScanFilter::default())
            .await
            .map_err(|err| TransportError::Io {
                message: format!("启动 BLE 扫描失败：{err}"),
            })?;

        sleep(scan_duration).await;

        let _ = adapter.stop_scan().await;
        let peripherals = adapter
            .peripherals()
            .await
            .map_err(|err| TransportError::Io {
                message: format!("读取 BLE 扫描结果失败：{err}"),
            })?;

        for peripheral in peripherals {
            let Ok(Some(props)) = peripheral.properties().await else {
                continue;
            };
            let uuid_strings: Vec<String> =
                props.services.iter().map(ToString::to_string).collect();
            let uuid_refs: Vec<&str> = uuid_strings.iter().map(String::as_str).collect();
            let (has_gaia_service, has_ota_service) = filter_mm3a_ble_services(&uuid_refs);
            if !has_gaia_service && !has_ota_service {
                continue;
            }

            let identity = BleDeviceIdentity {
                peripheral_id: Some(peripheral.id().to_string()),
                service_uuids: uuid_strings,
                advertised_name: props.local_name,
                reported_serial: None,
            };
            if identity.verify_ble_fail_closed().is_err() {
                continue;
            }

            out.push(DiscoveredBlePeripheral {
                peripheral,
                identity,
                has_gaia_service,
                has_ota_service,
            });
        }
    }

    Ok(out)
}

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
    connected: Arc<AtomicBool>,
    pump_handle: Mutex<Option<JoinHandle<()>>>,
}

impl NativeBleTransport {
    /// 连接到真实 BLE 外设、发现 GATT 服务、强制校验目标服务 UUID 并启动 `1102`/`FF14` 通知转发任务。
    pub async fn connect(
        peripheral: Peripheral,
        advertised_name: Option<String>,
    ) -> Result<Self, TransportError> {
        let already_connected = peripheral.is_connected().await.unwrap_or(false);
        if !already_connected {
            peripheral
                .connect()
                .await
                .map_err(|err| TransportError::Io {
                    message: format!("BLE 连接外设失败：{err}"),
                })?;
        }

        if let Err(err) = peripheral.discover_services().await {
            let _ = peripheral.disconnect().await;
            return Err(TransportError::Io {
                message: format!("BLE 发现 GATT 服务失败：{err}"),
            });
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
            let _ = peripheral.disconnect().await;
            return Err(TransportError::IdentityRejected(rej));
        }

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

        let mut notif_stream = match peripheral.notifications().await {
            Ok(stream) => stream,
            Err(err) => {
                let _ = peripheral.disconnect().await;
                return Err(TransportError::Io {
                    message: format!("获取 BLE 通知流失败：{err}"),
                });
            }
        };

        if let Some(ref ch) = gaia_tx
            && let Err(err) = peripheral.subscribe(ch).await
        {
            let _ = peripheral.disconnect().await;
            return Err(TransportError::Io {
                message: format!("订阅 BLE GAIA TX (1102) 通知失败：{err}"),
            });
        }
        if let Some(ref ch) = ota_tx
            && let Err(err) = peripheral.subscribe(ch).await
        {
            let _ = peripheral.disconnect().await;
            return Err(TransportError::Io {
                message: format!("订阅 BLE OTA TX (FF14) 通知失败：{err}"),
            });
        }

        let (gaia_tx_sender, gaia_rx_receiver) = mpsc::channel(BLE_NOTIFICATION_QUEUE_CAPACITY);
        let (ota_tx_sender, ota_rx_receiver) = mpsc::channel(BLE_NOTIFICATION_QUEUE_CAPACITY);
        let connected = Arc::new(AtomicBool::new(true));
        let connected_for_task = Arc::clone(&connected);

        let handle = tokio::spawn(async move {
            while let Some(notif) = poll_fn(|cx| Stream::poll_next(notif_stream.as_mut(), cx)).await
            {
                let uuid_str = notif.uuid.to_string();
                if uuid_str.eq_ignore_ascii_case(GAIA_TX_CHAR_UUID) {
                    let _ = gaia_tx_sender.try_send(notif.value);
                } else if uuid_str.eq_ignore_ascii_case(OTA_TX_CHAR_UUID) {
                    let _ = ota_tx_sender.try_send(notif.value);
                }
            }
            connected_for_task.store(false, Ordering::Release);
        });

        Ok(Self {
            peripheral,
            identity,
            gaia_rx,
            gaia_tx,
            ota_rx,
            ota_tx,
            gaia_rx_queue: AsyncMutex::new(gaia_rx_receiver),
            ota_rx_queue: AsyncMutex::new(ota_rx_receiver),
            connected,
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

    async fn read_from_queue(
        queue: &AsyncMutex<mpsc::Receiver<Vec<u8>>>,
        connected: &AtomicBool,
        timeout_ms: u64,
    ) -> Result<Option<Vec<u8>>, TransportError> {
        let mut rx = queue.lock().await;
        if timeout_ms == 0 {
            return match rx.try_recv() {
                Ok(pkt) => Ok(Some(pkt)),
                Err(mpsc::error::TryRecvError::Empty) => {
                    if connected.load(Ordering::Acquire) {
                        Ok(None)
                    } else {
                        Err(TransportError::Disconnected)
                    }
                }
                Err(mpsc::error::TryRecvError::Disconnected) => Err(TransportError::Disconnected),
            };
        }

        if !connected.load(Ordering::Acquire) {
            return match rx.try_recv() {
                Ok(pkt) => Ok(Some(pkt)),
                Err(_) => Err(TransportError::Disconnected),
            };
        }

        match timeout(Duration::from_millis(timeout_ms), rx.recv()).await {
            Ok(Some(pkt)) => Ok(Some(pkt)),
            Ok(None) => Err(TransportError::Disconnected),
            Err(_) => Ok(None),
        }
    }
}

impl Drop for NativeBleTransport {
    fn drop(&mut self) {
        self.abort_pump_task();
    }
}

impl GaiaTransport for NativeBleTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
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
            self.peripheral
                .write(ch, pdu, write_type)
                .await
                .map_err(|err| map_gaia_write_error(&err))
        })
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            Self::read_from_queue(&self.gaia_rx_queue, &self.connected, timeout_ms).await
        })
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
            let Some(ref ch) = self.ota_rx else {
                return Err(TransportError::Io {
                    message: "当前 BLE 外设未暴露 OTA RX (FF15) 特征".to_owned(),
                });
            };
            self.peripheral
                .write(ch, data, WriteType::WithoutResponse)
                .await
                .map_err(|err| TransportError::Io {
                    message: format!("写入 BLE OTA RX (FF15) 失败：{err}"),
                })
        })
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            Self::read_from_queue(&self.ota_rx_queue, &self.connected, timeout_ms).await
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
            self.connected.store(false, Ordering::Release);
            self.abort_pump_task();
            self.peripheral
                .disconnect()
                .await
                .map_err(|err| TransportError::Io {
                    message: format!("断开 BLE 连接失败：{err}"),
                })
        })
    }
}

/// 当特征支持 `WRITE` 时优先选用 `WriteType::WithResponse`，确保固件 Guard v2 的 ATT `0x08` 拒绝能被宿主感知。
fn select_gaia_write_type(properties: CharPropFlags) -> WriteType {
    if properties.contains(CharPropFlags::WRITE) {
        WriteType::WithResponse
    } else {
        WriteType::WithoutResponse
    }
}

/// 识别跨平台 BLE GATT 协议栈（BlueZ / `CoreBluetooth` / WinRT）返回的 ATT `0x08`（Insufficient Authorization）。
fn is_att_insufficient_authorization_error(raw_message: &str) -> bool {
    let lower = raw_message.to_ascii_lowercase();
    lower.contains("insufficient authorization")
        || lower.contains("not authorized")
        || lower.contains("notauthorized")
        || lower.contains("att error 0x08")
        || lower.contains("att 0x08")
        || lower.contains("att_err=0x08")
        || lower.contains("status: 0x08")
        || lower.contains("code: 0x08")
        || lower.contains("code 8")
}

fn map_gaia_write_error(err: &btleplug::Error) -> TransportError {
    let raw = err.to_string();
    if is_att_insufficient_authorization_error(&raw) {
        return TransportError::BleAttRejected {
            att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
            operation: "GAIA_RX_1101",
            hint: "设备当前处于非蓝牙输入源背景态，固件 Guard v2 拒绝经 BLE 执行蓝牙控制操作（ATT 0x08）；请先切换至蓝牙输入源或通过 USB-C 执行",
        };
    }
    TransportError::Io {
        message: format!("写入 BLE GAIA RX (1101) 失败：{raw}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            "WinRT GattCommunicationStatus: status: 0x08",
        ] {
            assert!(
                is_att_insufficient_authorization_error(sample),
                "应识别 ATT 0x08 文案：{sample}"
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
        let other = map_gaia_write_error(&btleplug::Error::Other("device disconnected".into()));
        assert!(matches!(other, TransportError::Io { .. }));
    }
}
