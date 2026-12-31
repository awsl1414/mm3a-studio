//! 基于 `btleplug` 的跨平台原生 BLE GATT 扫描与 `NativeBleTransport` 实现（`native-ble` feature）。
//!
//! 严格按 GATT 服务 UUID（`00001100-...` GAIA 与 `0000FF12-...` FOTA）执行 Fail-Closed 门控，
//! 严禁仅凭广播名含 `"MM3A"` 放行；后台独立任务转发 `1102`/`FF14` 通知至有界异步队列。

use std::collections::HashSet;
use std::future::poll_fn;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use btleplug::api::{
    Central as _, CharPropFlags, Characteristic, Manager as _, Peripheral as _,
    RetrievePeripheralsOptions, ScanFilter, WriteType, bleuuid::uuid_from_u16,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures_core::Stream;
use mm3a_protocol::constants::{
    BLE_ATT_ERR_INSUFFICIENT_AUTH, BLE_GAIA_MAX_RX_LEN, BLUETRUM_BLE_COMPANY_ID, GAIA_RX_CHAR_UUID,
    GAIA_SERVICE_UUID, GAIA_TX_CHAR_UUID, OTA_RX_CHAR_UUID, OTA_SERVICE_UUID, OTA_TX_CHAR_UUID,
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
/// 两阶段发现中对空广播服务候选外设执行限时 GATT 探针的单步超时上限。
const BLE_GATT_PROBE_TIMEOUT: Duration = Duration::from_millis(3_000);
/// GATT 探针结束后安全断开未通过校验外设的收尾超时上限。
const BLE_GATT_PROBE_DISCONNECT_TIMEOUT: Duration = Duration::from_millis(500);
/// FOTA 服务 16-bit 短 UUID（用于向 `CoreBluetooth` 查询系统已连接的 MM3A 外设）。
const OTA_SERVICE_UUID_SHORT: u16 = 0xFF12;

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

/// 纯函数：判断广播阶段发现的 BLE 外设是否应进入第二阶段 GATT 服务实测探针。
///
/// - 若广播 `service_uuids` 已声明 `1100`（GAIA）或 `FF12`（FOTA），直接命中；
/// - 真机实测表明 `MOONDROP MM3A`（`BT8961B`）广播包不携带服务 UUID（`services == []`），
///   仅附带 Bluetrum 厂商 ID `0x0642` 与广播名，待连接 `discover_services()` 后才暴露 `1100`/`FF12`；
/// - 本函数**绝不作为身份放行依据**：返回 `true` 仅表示允许进入限时 GATT 探针，最终仍必须由
///   `filter_mm3a_ble_services` 与 `BleDeviceIdentity::verify_ble_fail_closed()` 对真实 GATT 服务表硬核验。
pub fn is_mm3a_ble_probe_candidate(
    service_uuids: &[&str],
    manufacturer_company_ids: &[u16],
    local_name: Option<&str>,
) -> bool {
    let (has_gaia, has_ota) = filter_mm3a_ble_services(service_uuids);
    if has_gaia || has_ota {
        return true;
    }
    if !service_uuids.is_empty() {
        return false;
    }
    if manufacturer_company_ids.contains(&BLUETRUM_BLE_COMPANY_ID) {
        return true;
    }
    local_name.is_some_and(|name| {
        let upper = name.to_ascii_uppercase();
        upper.contains("MM3A") || upper.contains("MOONDROP")
    })
}

/// 纯函数：判定第二阶段 GATT 探针是否应保持已建立的连接供后续 [`NativeBleTransport::connect`] 直接复用。
///
/// - 在 macOS `CoreBluetooth` 上，`btleplug` 收到断开回调时会把外设从内部表移除（`self.peripherals.remove`），
///   若扫描已停止且探针断开连接，紧接着重连会触发 `"Peripheral no longer available"`；
/// - 仅当真实 GATT 服务表确已暴露 `1100`（GAIA）或 `FF12`（FOTA）时才保留连接，冒名或无关外设必须立刻断开。
pub const fn should_keep_probe_connection(has_gaia_service: bool, has_ota_service: bool) -> bool {
    has_gaia_service || has_ota_service
}

/// 纯函数：判断已连接外设的本地 GATT 缓存是否已完整包含目标 MM3A 服务与特征，从而跳过重复的 `discover_services`。
pub fn has_cached_mm3a_gatt_table(service_uuids: &[&str], characteristic_count: usize) -> bool {
    if characteristic_count == 0 {
        return false;
    }
    let (has_gaia, has_ota) = filter_mm3a_ble_services(service_uuids);
    has_gaia || has_ota
}

/// 对广播未声明服务 UUID 的候选外设执行限时 GATT 探针并按 Fail-Closed 判定是否保留连接。
///
/// - 若发现真实 `1100`/`FF12` GATT 服务，保留当前已连接会话（避免 `CoreBluetooth` 断开后外设句柄失效与二次握手竞态）；
/// - 若发现失败或未暴露目标服务，若探针前未连接则立即限时断开并返回 `None`。
async fn probe_and_verify_mm3a_gatt_services(
    peripheral: &Peripheral,
) -> Option<(Vec<String>, bool, bool)> {
    let was_connected = peripheral.is_connected().await.unwrap_or(false);
    if !was_connected {
        let Ok(Ok(())) = timeout(BLE_GATT_PROBE_TIMEOUT, peripheral.connect()).await else {
            return None;
        };
    }

    let discovered = timeout(BLE_GATT_PROBE_TIMEOUT, peripheral.discover_services()).await;
    let verified = match discovered {
        Ok(Ok(())) => {
            let uuids: Vec<String> = peripheral
                .services()
                .into_iter()
                .map(|svc| svc.uuid.to_string())
                .collect();
            let refs: Vec<&str> = uuids.iter().map(String::as_str).collect();
            let (has_gaia, has_ota) = filter_mm3a_ble_services(&refs);
            if should_keep_probe_connection(has_gaia, has_ota) {
                Some((uuids, has_gaia, has_ota))
            } else {
                None
            }
        }
        _ => None,
    };

    if verified.is_none() && !was_connected {
        let _ = timeout(BLE_GATT_PROBE_DISCONNECT_TIMEOUT, peripheral.disconnect()).await;
    }

    verified
}

/// 安全断开未选中的已发现 BLE 外设（避免两阶段探针保留连接后造成多余 GATT 占用）。
pub async fn disconnect_discovered_peripheral(peripheral: &Peripheral) {
    if peripheral.is_connected().await.unwrap_or(false) {
        let _ = timeout(BLE_GATT_PROBE_DISCONNECT_TIMEOUT, peripheral.disconnect()).await;
    }
}

/// 若两阶段探针已保持连接并完成 GATT 服务发现，直接复用本地缓存避免冗余握手；否则强制执行发现。
async fn ensure_gatt_services_discovered(
    peripheral: &Peripheral,
    already_connected: bool,
) -> Result<(), TransportError> {
    let cached_service_uuids: Vec<String> = peripheral
        .services()
        .into_iter()
        .map(|svc| svc.uuid.to_string())
        .collect();
    let cached_refs: Vec<&str> = cached_service_uuids.iter().map(String::as_str).collect();
    let cached_char_count = peripheral.characteristics().len();

    if (!already_connected || !has_cached_mm3a_gatt_table(&cached_refs, cached_char_count))
        && let Err(err) = peripheral.discover_services().await
    {
        let _ = peripheral.disconnect().await;
        return Err(TransportError::Io {
            message: format!("BLE 发现 GATT 服务失败：{err}"),
        });
    }
    Ok(())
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

/// 两阶段 Fail-Closed 扫描附近暴露 MM3A GATT 服务（`00001100-...` 或 `0000FF12-...`）的 BLE 外设。
///
/// - 阶段 1：若广播 `props.services` 已声明目标 UUID，直接走 Fail-Closed 核验；
/// - 阶段 2：若广播 `props.services` 为空但命中 [`is_mm3a_ble_probe_candidate`]（Bluetrum `0x0642` 或相关广播名），
///   限时连接并调用 `discover_services()` 获取真实 GATT 服务表；若未暴露 `1100`/`FF12` 则立刻断开并丢弃，
///   严禁凭广播名或厂商 ID 直接放行。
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
        let mut peripherals = adapter
            .peripherals()
            .await
            .map_err(|err| TransportError::Io {
                message: format!("读取 BLE 扫描结果失败：{err}"),
            })?;

        // 补充查询 OS 蓝牙栈当前已连接且暴露 FF12 的外设（避免已连设备暂停广播时漏检），
        // 合并后仍统一执行完整的 Fail-Closed GATT 服务核验。
        let mut seen_ids: HashSet<String> =
            peripherals.iter().map(|p| p.id().to_string()).collect();
        if let Ok(retrieved) = adapter
            .retrieve_peripherals(RetrievePeripheralsOptions {
                identifiers: None,
                services: Some(vec![uuid_from_u16(OTA_SERVICE_UUID_SHORT)]),
            })
            .await
        {
            for p in retrieved {
                if seen_ids.insert(p.id().to_string()) {
                    peripherals.push(p);
                }
            }
        }

        for peripheral in peripherals {
            let props = peripheral.properties().await.ok().flatten();
            let advertised_name = props.as_ref().and_then(|p| {
                p.local_name
                    .clone()
                    .or_else(|| p.advertisement_name.clone())
            });
            let adv_uuid_strings: Vec<String> = props
                .as_ref()
                .map_or_default(|p| p.services.iter().map(ToString::to_string).collect());
            let adv_uuid_refs: Vec<&str> = adv_uuid_strings.iter().map(String::as_str).collect();
            let (adv_has_gaia, adv_has_ota) = filter_mm3a_ble_services(&adv_uuid_refs);

            let mut probed_in_stage2 = false;
            let (uuid_strings, has_gaia_service, has_ota_service) = if adv_has_gaia || adv_has_ota {
                (adv_uuid_strings, adv_has_gaia, adv_has_ota)
            } else {
                let company_ids: Vec<u16> = props
                    .as_ref()
                    .map_or_default(|p| p.manufacturer_data.keys().copied().collect());
                let is_already_connected = peripheral.is_connected().await.unwrap_or(false);
                if !is_already_connected
                    && !is_mm3a_ble_probe_candidate(
                        &adv_uuid_refs,
                        &company_ids,
                        advertised_name.as_deref(),
                    )
                {
                    continue;
                }
                let Some((probed_uuids, probed_gaia, probed_ota)) =
                    probe_and_verify_mm3a_gatt_services(&peripheral).await
                else {
                    continue;
                };
                probed_in_stage2 = true;
                (probed_uuids, probed_gaia, probed_ota)
            };

            let identity = BleDeviceIdentity {
                peripheral_id: Some(peripheral.id().to_string()),
                service_uuids: uuid_strings,
                advertised_name,
                reported_serial: None,
            };
            if identity.verify_ble_fail_closed().is_err() {
                if probed_in_stage2 {
                    disconnect_discovered_peripheral(&peripheral).await;
                }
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

        ensure_gatt_services_discovered(&peripheral, already_connected).await?;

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

    fn mark_disconnected(&self) {
        self.connected.store(false, Ordering::Release);
        self.abort_pump_task();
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
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    connected.store(false, Ordering::Release);
                    Err(TransportError::Disconnected)
                }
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
            Ok(None) => {
                connected.store(false, Ordering::Release);
                Err(TransportError::Disconnected)
            }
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
            if let Err(err) = self.peripheral.write(ch, pdu, write_type).await {
                let mapped = map_gaia_write_error(&err);
                if matches!(mapped, TransportError::Disconnected) {
                    self.mark_disconnected();
                    return Err(TransportError::Disconnected);
                }
                if !matches!(mapped, TransportError::BleAttRejected { .. })
                    && !self.peripheral.is_connected().await.unwrap_or(false)
                {
                    self.mark_disconnected();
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
            if let Err(err) = self
                .peripheral
                .write(ch, data, WriteType::WithoutResponse)
                .await
            {
                let mapped = map_ota_write_error(&err);
                if matches!(mapped, TransportError::Disconnected)
                    || !self.peripheral.is_connected().await.unwrap_or(false)
                {
                    self.mark_disconnected();
                    return Err(TransportError::Disconnected);
                }
                return Err(mapped);
            }
            Ok(())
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

/// 识别跨平台 BLE GATT 协议栈（BlueZ / `CoreBluetooth` / WinRT）在 `GAIA_RX (1101)` 写入时返回的
/// Guard v2 非蓝牙背景态 ATT 安全拒绝（ATT `0x08` Insufficient Authorization 及 macOS 上偶尔伴随的
/// ATT `0x05`/`0x0F` Encryption/Authentication 提示）。
///
/// 仅用于已建立连接后的特征写入错误映射，避免误匹配系统级蓝牙隐私权限拒绝文案。
fn is_att_insufficient_authorization_error(raw_message: &str) -> bool {
    let lower = raw_message.to_ascii_lowercase();
    lower.contains("insufficient authorization")
        || lower.contains("authorization is insufficient")
        || lower.contains("insufficient encryption")
        || lower.contains("encryption is insufficient")
        || lower.contains("not authorized")
        || lower.contains("notauthorized")
        || lower.contains("att error 0x08")
        || lower.contains("att 0x08")
        || lower.contains("att_err=0x08")
        || lower.contains("status: 0x08")
        || lower.contains("code: 0x08")
        || lower.contains("code 8")
}

/// 识别 `btleplug`（`CoreBluetooth` / `BlueZ` / `WinRT`）在外设已断开或句柄失效时返回的断连错误，
/// 使传输层立即翻转连接态并驱逐陈旧外设句柄，避免持续向死句柄写入。
fn is_ble_disconnect_error(err: &btleplug::Error) -> bool {
    if matches!(
        err,
        btleplug::Error::NotConnected | btleplug::Error::DeviceNotFound
    ) {
        return true;
    }
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("not connected")
        || lower.contains("disconnected")
        || lower.contains("no longer available")
        || lower.contains("connection closed")
        || lower.contains("connection has timed out")
        || lower.contains("peer removed pairing")
        || lower.contains("channel closed")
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
    if is_ble_disconnect_error(err) {
        return TransportError::Disconnected;
    }
    TransportError::Io {
        message: format!("写入 BLE GAIA RX (1101) 失败：{raw}"),
    }
}

fn map_ota_write_error(err: &btleplug::Error) -> TransportError {
    if is_ble_disconnect_error(err) {
        return TransportError::Disconnected;
    }
    TransportError::Io {
        message: format!("写入 BLE OTA RX (FF15) 失败：{err}"),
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
        // 系统级蓝牙权限拒绝或非断连常规错误不得误判为 Guard v2 ATT 0x08，也不得误判为断连。
        for non_guard in [
            "Bluetooth permission denied",
            "The user has denied Bluetooth access",
            "characteristic not found",
        ] {
            assert!(
                !is_att_insufficient_authorization_error(non_guard),
                "不得误判非 ATT Guard 错误：{non_guard}"
            );
            let mapped = map_gaia_write_error(&btleplug::Error::Other(non_guard.into()));
            assert!(matches!(mapped, TransportError::Io { .. }));
        }

        // CoreBluetooth / BlueZ / WinRT 链路断连错误必须显式归一化为 TransportError::Disconnected。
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
        // 1. 广播已携带目标 GATT 服务 UUID 时直接命中候选（不依赖厂商 ID 或名称）。
        assert!(is_mm3a_ble_probe_candidate(&[GAIA_SERVICE_UUID], &[], None));
        assert!(is_mm3a_ble_probe_candidate(&[OTA_SERVICE_UUID], &[], None));

        // 2. 真机实测场景：广播 UUIDs 为空 + Bluetrum 厂商 ID 0x0642，应进入第二阶段 GATT 探针。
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

        // 3. 广播 UUIDs 为空 + 广播名含 MM3A / MOONDROP（不区分大小写）也可作为探针候选。
        assert!(is_mm3a_ble_probe_candidate(&[], &[], Some("moondrop mm3a")));
        assert!(is_mm3a_ble_probe_candidate(&[], &[], Some("MM3A-Lab")));

        // 4. 广播已声明无关服务 UUID（且无 1100/FF12）时，即便冒名或带 0x0642 也不触发连接探针。
        assert!(!is_mm3a_ble_probe_candidate(
            &["00001800-0000-1000-8000-00805f9b34fb"],
            &[BLUETRUM_BLE_COMPANY_ID],
            Some("MOONDROP MM3A")
        ));

        // 5. 空广播且无 Bluetrum 厂商 ID、无相关名称的普通设备直接跳过。
        assert!(!is_mm3a_ble_probe_candidate(
            &[],
            &[0x004C],
            Some("Other Speaker")
        ));
        assert!(!is_mm3a_ble_probe_candidate(&[], &[], None));
    }

    #[test]
    fn spoofed_candidate_without_1100_or_ff12_after_gatt_probe_is_strictly_rejected() {
        use crate::identity::IdentityRejection;

        // 冒名设备通过广播阶段候选判定进入 GATT 探针。
        assert!(is_mm3a_ble_probe_candidate(
            &[],
            &[BLUETRUM_BLE_COMPANY_ID],
            Some("MOONDROP MM3A")
        ));

        // 但其真实 GATT 服务表不含 1100 / FF12，必须被第二阶段 Fail-Closed 硬拒绝。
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

        // 真机经 GATT 探针后暴露 1100 + FF12，顺利通过 Fail-Closed 校验。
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
        // 仅当真实 GATT 服务表暴露 1100 或 FF12 时才保留探针连接；冒名设备必须立刻断开。
        assert!(should_keep_probe_connection(true, true));
        assert!(should_keep_probe_connection(true, false));
        assert!(should_keep_probe_connection(false, true));
        assert!(!should_keep_probe_connection(false, false));

        // 复用已发现的 GATT 表必须同时具备目标服务与非空特征表，避免跳过未完成发现的外设。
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
}
