//! 两阶段 Fail-Closed BLE 扫描发现与限时 GATT 服务探针。

use std::collections::HashSet;
use std::time::Duration;

use btleplug::api::{
    Central as _, Manager as _, Peripheral as _, RetrievePeripheralsOptions, ScanFilter,
    bleuuid::uuid_from_u16,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use mm3a_protocol::constants::BLUETRUM_BLE_COMPANY_ID;
use tokio::time::{sleep, timeout};

use super::gatt::{
    BLE_GATT_PROBE_DISCONNECT_TIMEOUT, BLE_GATT_PROBE_TIMEOUT, OTA_SERVICE_UUID_SHORT,
    check_peripheral_is_connected, disconnect_peripheral_best_effort, filter_mm3a_ble_services,
};
use crate::identity::BleDeviceIdentity;
use crate::traits::TransportError;

/// 枚举本机可用的 BLE 适配器列表。
pub async fn list_ble_adapters() -> Result<Vec<Adapter>, TransportError> {
    let manager = Manager::new().await.map_err(|err| TransportError::Io {
        message: format!("btleplug 管理器初始化失败：{err}"),
    })?;
    manager.adapters().await.map_err(|err| TransportError::Io {
        message: format!("枚举 BLE 适配器失败：{err}"),
    })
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

/// 纯函数：判定第二阶段 GATT 探针是否应保持已建立的连接供后续 [`super::NativeBleTransport::connect`] 直接复用。
///
/// - 在 macOS `CoreBluetooth` 上，`btleplug` 收到断开回调时会把外设从内部表移除（`self.peripherals.remove`），
///   若扫描已停止且探针断开连接，紧接着重连会触发 `"Peripheral no longer available"`；
/// - 仅当真实 GATT 服务表确已暴露 `1100`（GAIA）或 `FF12`（FOTA）时才保留连接，冒名或无关外设必须立刻断开。
pub const fn should_keep_probe_connection(has_gaia_service: bool, has_ota_service: bool) -> bool {
    has_gaia_service || has_ota_service
}

/// 经 GATT 服务 UUID 过滤并通过 `BleDeviceIdentity::verify_ble_fail_closed` 校验的 BLE 外设。
#[derive(Debug, Clone)]
pub struct DiscoveredBlePeripheral {
    pub peripheral: Peripheral,
    pub identity: BleDeviceIdentity,
    pub has_gaia_service: bool,
    pub has_ota_service: bool,
}

/// 安全断开未选中的已发现 BLE 外设（避免两阶段探针保留连接后造成多余 GATT 占用）。
pub async fn disconnect_discovered_peripheral(peripheral: &Peripheral) {
    if check_peripheral_is_connected(peripheral).await {
        disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT).await;
    }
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
        scan_single_adapter(&adapter, scan_duration, &mut out).await?;
    }
    tracing::debug!(
        scan_ms = u64::try_from(scan_duration.as_millis()).unwrap_or(u64::MAX),
        count = out.len(),
        "完成 BLE 外设扫描与 GATT 核验"
    );
    Ok(out)
}

async fn scan_single_adapter(
    adapter: &Adapter,
    scan_duration: Duration,
    out: &mut Vec<DiscoveredBlePeripheral>,
) -> Result<(), TransportError> {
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
    let mut seen_ids: HashSet<String> = peripherals.iter().map(|p| p.id().to_string()).collect();
    if let Ok(Ok(retrieved)) = timeout(
        BLE_GATT_PROBE_TIMEOUT,
        adapter.retrieve_peripherals(RetrievePeripheralsOptions {
            identifiers: None,
            services: Some(vec![uuid_from_u16(OTA_SERVICE_UUID_SHORT)]),
        }),
    )
    .await
    {
        for p in retrieved {
            if seen_ids.insert(p.id().to_string()) {
                peripherals.push(p);
            }
        }
    }

    for peripheral in peripherals {
        if let Some(found) = evaluate_discovered_peripheral(peripheral).await {
            out.push(found);
        }
    }
    Ok(())
}

async fn evaluate_discovered_peripheral(peripheral: Peripheral) -> Option<DiscoveredBlePeripheral> {
    let props = timeout(BLE_GATT_PROBE_TIMEOUT, peripheral.properties())
        .await
        .ok()
        .and_then(Result::ok)
        .flatten();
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
        let is_already_connected = check_peripheral_is_connected(&peripheral).await;
        if !is_already_connected
            && !is_mm3a_ble_probe_candidate(
                &adv_uuid_refs,
                &company_ids,
                advertised_name.as_deref(),
            )
        {
            return None;
        }
        let (probed_uuids, probed_gaia, probed_ota) =
            probe_and_verify_mm3a_gatt_services(&peripheral).await?;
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
        return None;
    }

    Some(DiscoveredBlePeripheral {
        peripheral,
        identity,
        has_gaia_service,
        has_ota_service,
    })
}

/// 对广播未声明服务 UUID 的候选外设执行限时 GATT 探针并按 Fail-Closed 判定是否保留连接。
async fn probe_and_verify_mm3a_gatt_services(
    peripheral: &Peripheral,
) -> Option<(Vec<String>, bool, bool)> {
    let was_connected = check_peripheral_is_connected(peripheral).await;
    if !was_connected {
        match timeout(BLE_GATT_PROBE_TIMEOUT, peripheral.connect()).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return None,
            Err(_) => {
                // 超时后显式取消挂起连接，避免 CoreBluetooth/BlueZ 后台泄露句柄。
                disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT)
                    .await;
                return None;
            }
        }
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
        disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT).await;
    }
    verified
}
