//! 两阶段 Fail-Closed BLE 扫描发现、零射频已连外设快路径、RAII `stop_scan` 守卫与 Stage-2 负缓存。

use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use btleplug::api::{
    Central as _, CentralState, Manager as _, Peripheral as _, RetrievePeripheralsOptions,
    ScanFilter, bleuuid::uuid_from_u16,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use mm3a_protocol::constants::{BLUETRUM_BLE_COMPANY_ID, GAIA_SERVICE_UUID};
use tokio::time::{sleep, timeout};

use super::gatt::{
    BLE_GATT_PROBE_DISCONNECT_TIMEOUT, BLE_GATT_PROBE_TIMEOUT, OTA_SERVICE_UUID_SHORT,
    check_peripheral_is_connected, disconnect_peripheral_best_effort, filter_mm3a_ble_services,
};
use super::io::duration_to_timeout_ms;
use super::negative_cache::{
    is_stage2_probe_negatively_cached, record_stage2_probe_negative_cache,
    remove_stage2_probe_negative_cache,
};
use super::probe_guard::{KeptOpenProbeGuard, disarm_kept_open_probe_guard};
use crate::identity::BleDeviceIdentity;
use crate::traits::TransportError;

/// `Manager::new`、`adapters`、`start_scan`、`peripherals` 等底层扫描控制操作超时上限。
const BLE_SCAN_OP_TIMEOUT: Duration = Duration::from_secs(3);
/// 停止主动 BLE 扫描（`stop_scan`）的收尾超时上限，防止适配器异常时阻塞退出。
const BLE_STOP_SCAN_TIMEOUT: Duration = Duration::from_secs(2);

/// 原生 BLE 发现扫描模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BleScanMode {
    /// 零射频被动检索：仅查询 OS 蓝牙栈已连接/已缓存外设（`retrieve_peripherals`），绝不触发 `start_scan`。
    PassiveCachedOnly,
    /// 主动发现：仍优先执行零射频 `retrieve_peripherals` 快路径；仅当未命中已核验 MM3A 时才发起有限时长 `start_scan`。
    Active,
}

/// 枚举本机可用的 BLE 适配器列表（附有界超时保护）。
pub async fn list_ble_adapters() -> Result<Vec<Adapter>, TransportError> {
    let manager = match timeout(BLE_SCAN_OP_TIMEOUT, Manager::new()).await {
        Ok(Ok(mgr)) => mgr,
        Ok(Err(err)) => {
            return Err(TransportError::Io {
                message: format!("btleplug 管理器初始化失败：{err}"),
            });
        }
        Err(_) => {
            return Err(TransportError::Timeout {
                timeout_ms: duration_to_timeout_ms(BLE_SCAN_OP_TIMEOUT),
            });
        }
    };
    match timeout(BLE_SCAN_OP_TIMEOUT, manager.adapters()).await {
        Ok(Ok(adapters)) => Ok(adapters),
        Ok(Err(err)) => Err(TransportError::Io {
            message: format!("枚举 BLE 适配器失败：{err}"),
        }),
        Err(_) => Err(TransportError::Timeout {
            timeout_ms: duration_to_timeout_ms(BLE_SCAN_OP_TIMEOUT),
        }),
    }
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
///
/// 若该外设在 Stage-2 GATT 探针中新建立并保留了连接，内部持有 RAII 断连守卫：
/// - 正常移交至 [`super::NativeBleTransport::connect`] 或 [`disconnect_discovered_peripheral`] 时自动解除；
/// - 若外层超时取消扫描或调用方未消费即丢弃 `Vec<DiscoveredBlePeripheral>`，守卫会在 Drop 时异步断连，
///   彻底杜绝 CoreBluetooth/BlueZ 悬空 GATT 句柄泄漏。
#[derive(Debug, Clone)]
pub struct DiscoveredBlePeripheral {
    pub peripheral: Peripheral,
    pub identity: BleDeviceIdentity,
    pub has_gaia_service: bool,
    pub has_ota_service: bool,
    kept_open_guard: Option<Arc<KeptOpenProbeGuard>>,
}

impl DiscoveredBlePeripheral {
    /// 显式解除 Stage-2 探针保留连接的自动断连守卫（移交连接所有权前调用）。
    pub fn disarm_probe_keepalive(&self) {
        if let Some(guard) = &self.kept_open_guard {
            guard.disarm();
        }
    }
}

/// 安全断开未选中的已发现 BLE 外设（避免两阶段探针保留连接后造成多余 GATT 占用）。
pub async fn disconnect_discovered_peripheral(peripheral: &Peripheral) {
    disarm_kept_open_probe_guard(&peripheral.id().to_string());
    if check_peripheral_is_connected(peripheral).await {
        disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT).await;
    }
}

/// 零射频被动检索：仅查询本机 OS 蓝牙栈已连接/已缓存的 MM3A BLE 外设（`FF12`/`1100`），绝不触发 `start_scan`。
pub async fn discover_cached_mm3a_ble_peripherals()
-> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    scan_mm3a_ble_peripherals_with_mode(BleScanMode::PassiveCachedOnly, Duration::ZERO).await
}

/// 两阶段 Fail-Closed 发现暴露 MM3A GATT 服务（`00001100-...` 或 `0000FF12-...`）的 BLE 外设。
///
/// 始终优先执行零射频 OS 缓存/已连外设检索快路径（`retrieve_peripherals` 覆盖 `FF12` 与 `1100`）；
/// 仅当快路径未命中已核验 MM3A 时才发起有限时长主动扫描，并由 RAII 守卫确保所有退出/取消路径无条件 `stop_scan()`。
pub async fn scan_mm3a_ble_peripherals(
    scan_duration: Duration,
) -> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    scan_mm3a_ble_peripherals_with_mode(BleScanMode::Active, scan_duration).await
}

/// 按指定 [`BleScanMode`] 执行 Fail-Closed BLE 外设发现。
pub async fn scan_mm3a_ble_peripherals_with_mode(
    mode: BleScanMode,
    scan_duration: Duration,
) -> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    let adapters = list_ble_adapters().await?;
    let mut ready_adapters = Vec::with_capacity(adapters.len());
    for adapter in adapters {
        if is_adapter_powered_off(&adapter).await {
            tracing::debug!("跳过处于 PoweredOff 状态的 BLE 适配器");
            continue;
        }
        ready_adapters.push(adapter);
    }
    if ready_adapters.is_empty() {
        return Ok(Vec::new());
    }

    let out = execute_ble_discovery_pipeline(
        mode,
        || discover_cached_across_adapters(&ready_adapters),
        || active_scan_across_adapters(&ready_adapters, scan_duration),
    )
    .await?;

    tracing::debug!(
        ?mode,
        scan_ms = duration_to_timeout_ms(scan_duration),
        count = out.len(),
        "完成 BLE 外设发现与 GATT 核验"
    );
    Ok(out)
}

/// 纯编排原语：始终先执行零射频 `retrieve_cached`，命中任意已核验外设或处于 `PassiveCachedOnly` 时彻底跳过主动扫描。
pub(super) async fn execute_ble_discovery_pipeline<T, R, RF, S, SF, E>(
    mode: BleScanMode,
    mut retrieve_cached: R,
    mut run_active_scan: S,
) -> Result<Vec<T>, E>
where
    R: FnMut() -> RF,
    RF: Future<Output = Vec<T>>,
    S: FnMut() -> SF,
    SF: Future<Output = Result<Vec<T>, E>>,
{
    let cached = retrieve_cached().await;
    if !cached.is_empty() || mode == BleScanMode::PassiveCachedOnly {
        return Ok(cached);
    }
    run_active_scan().await
}

/// 异步取消安全的扫描停止守卫：正常结束显式 `disarm()` + `stop_async()`；
/// 任何提前返回、错误、`tokio::select!` 取消或 Future Drop 均通过 `on_drop` 自动触发异步停扫。
pub(super) struct ScanStopGuard<F: FnOnce()> {
    on_drop: Option<F>,
}

impl<F: FnOnce()> ScanStopGuard<F> {
    pub(super) const fn new(on_drop: F) -> Self {
        Self {
            on_drop: Some(on_drop),
        }
    }

    pub(super) fn disarm(&mut self) {
        self.on_drop = None;
    }
}

impl<F: FnOnce()> Drop for ScanStopGuard<F> {
    fn drop(&mut self) {
        if let Some(cleanup) = self.on_drop.take() {
            cleanup();
        }
    }
}

/// 可测试的有限时长主动扫描窗口执行器：保证正常完成、启动超时或中途取消均触发停扫，绝不泄漏 1M PHY 主动扫描。
pub(super) async fn run_active_scan_window_with_guard<St, StF, Sp, SpF, D, E>(
    start_scan: St,
    start_timeout: Duration,
    scan_duration: Duration,
    stop_scan_async: Sp,
    on_drop_stop: D,
    map_start_err: impl FnOnce(E) -> TransportError,
) -> Result<(), TransportError>
where
    St: FnOnce() -> StF,
    StF: Future<Output = Result<(), E>>,
    Sp: FnOnce() -> SpF,
    SpF: Future<Output = ()>,
    D: FnOnce(),
{
    let mut guard = ScanStopGuard::new(on_drop_stop);
    match timeout(start_timeout, start_scan()).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            // start_scan 明确返回错误时并未开启扫描，直接解除守卫。
            guard.disarm();
            return Err(map_start_err(err));
        }
        Err(_) => {
            // start_scan 超时后底层栈可能已实际开启扫描，先尽力停扫再返回超时错误。
            guard.disarm();
            stop_scan_async().await;
            return Err(TransportError::Timeout {
                timeout_ms: duration_to_timeout_ms(start_timeout),
            });
        }
    }
    sleep(scan_duration).await;
    guard.disarm();
    stop_scan_async().await;
    Ok(())
}

/// Stage-2 GATT 探针中途取消时的断连清理守卫，防止非 MM3A 外设在 Future Drop 时滞留连接。
struct ProbeDisconnectGuard {
    peripheral: Option<Peripheral>,
}

impl ProbeDisconnectGuard {
    const fn new(peripheral: Peripheral) -> Self {
        Self {
            peripheral: Some(peripheral),
        }
    }

    fn disarm(&mut self) {
        self.peripheral = None;
    }
}

impl Drop for ProbeDisconnectGuard {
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

async fn is_adapter_powered_off(adapter: &Adapter) -> bool {
    matches!(
        timeout(BLE_SCAN_OP_TIMEOUT, adapter.adapter_state()).await,
        Ok(Ok(CentralState::PoweredOff))
    )
}

async fn stop_scan_best_effort(adapter: &Adapter) {
    match timeout(BLE_STOP_SCAN_TIMEOUT, adapter.stop_scan()).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            tracing::debug!(error = %err, "停止 BLE 主动扫描返回错误（可能已停止）");
        }
        Err(_) => {
            tracing::warn!("停止 BLE 主动扫描超时，放弃继续阻塞等待");
        }
    }
}

fn spawn_stop_scan_on_drop(adapter: Adapter) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            stop_scan_best_effort(&adapter).await;
        });
    }
}

fn mm3a_retrieve_options() -> RetrievePeripheralsOptions {
    let mut services = vec![uuid_from_u16(OTA_SERVICE_UUID_SHORT)];
    if let Ok(gaia_uuid) = GAIA_SERVICE_UUID.parse() {
        services.push(gaia_uuid);
    }
    RetrievePeripheralsOptions {
        identifiers: None,
        services: Some(services),
    }
}

async fn retrieve_os_connected_mm3a_candidates(adapter: &Adapter) -> Vec<Peripheral> {
    match timeout(
        BLE_GATT_PROBE_TIMEOUT,
        adapter.retrieve_peripherals(mm3a_retrieve_options()),
    )
    .await
    {
        Ok(Ok(list)) => list,
        Ok(Err(err)) => {
            tracing::debug!(error = %err, "retrieve_peripherals(FF12/1100) 不可用或未返回结果");
            Vec::new()
        }
        Err(_) => {
            tracing::debug!("retrieve_peripherals(FF12/1100) 超时");
            Vec::new()
        }
    }
}

async fn discover_cached_across_adapters(adapters: &[Adapter]) -> Vec<DiscoveredBlePeripheral> {
    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();
    for adapter in adapters {
        // 1. 优先查询 OS 蓝牙栈当前已连接且暴露 FF12 / 1100 服务的外设（零射频扫描）。
        for peripheral in retrieve_os_connected_mm3a_candidates(adapter).await {
            let id = peripheral.id().to_string();
            if !seen_ids.insert(id) {
                continue;
            }
            if let Some(found) = evaluate_discovered_peripheral(peripheral, true).await {
                out.push(found);
            }
        }

        // 2. 兼容未实现 retrieve_peripherals 的平台：检查当前适配器本地表中已处于连接态的外设（零射频）。
        if let Ok(Ok(known)) = timeout(BLE_SCAN_OP_TIMEOUT, adapter.peripherals()).await {
            for peripheral in known {
                let id = peripheral.id().to_string();
                if seen_ids.contains(&id) {
                    continue;
                }
                if !check_peripheral_is_connected(&peripheral).await {
                    continue;
                }
                seen_ids.insert(id);
                if let Some(found) = evaluate_discovered_peripheral(peripheral, false).await {
                    out.push(found);
                }
            }
        }
    }
    out
}

async fn active_scan_across_adapters(
    adapters: &[Adapter],
    scan_duration: Duration,
) -> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    let mut out = Vec::new();
    let mut last_err = None;
    let mut any_succeeded = false;
    for adapter in adapters {
        match active_scan_single_adapter(adapter, scan_duration, &mut out).await {
            Ok(()) => any_succeeded = true,
            Err(err) => {
                tracing::debug!(error = %err, "单适配器 BLE 主动扫描失败，尝试其余适配器");
                last_err = Some(err);
            }
        }
    }
    if !any_succeeded
        && out.is_empty()
        && let Some(err) = last_err
    {
        return Err(err);
    }
    Ok(out)
}

async fn active_scan_single_adapter(
    adapter: &Adapter,
    scan_duration: Duration,
    out: &mut Vec<DiscoveredBlePeripheral>,
) -> Result<(), TransportError> {
    let adapter_for_drop = adapter.clone();
    run_active_scan_window_with_guard(
        || adapter.start_scan(ScanFilter::default()),
        BLE_SCAN_OP_TIMEOUT,
        scan_duration,
        || stop_scan_best_effort(adapter),
        move || spawn_stop_scan_on_drop(adapter_for_drop),
        |err| TransportError::Io {
            message: format!("启动 BLE 扫描失败：{err}"),
        },
    )
    .await?;

    let scanned = match timeout(BLE_SCAN_OP_TIMEOUT, adapter.peripherals()).await {
        Ok(Ok(list)) => list,
        Ok(Err(err)) => {
            return Err(TransportError::Io {
                message: format!("读取 BLE 扫描结果失败：{err}"),
            });
        }
        Err(_) => {
            return Err(TransportError::Timeout {
                timeout_ms: duration_to_timeout_ms(BLE_SCAN_OP_TIMEOUT),
            });
        }
    };

    // 合并扫描窗口期间 OS 刚连上的 FF12 / 1100 外设，去重后统一执行 Fail-Closed 核验。
    let mut seen_ids = HashSet::new();
    let mut candidates: Vec<(Peripheral, bool)> = Vec::with_capacity(scanned.len());
    for p in retrieve_os_connected_mm3a_candidates(adapter).await {
        if seen_ids.insert(p.id().to_string()) {
            candidates.push((p, true));
        }
    }
    for p in scanned {
        if seen_ids.insert(p.id().to_string()) {
            candidates.push((p, false));
        }
    }

    for (peripheral, from_service_retrieval) in candidates {
        if let Some(found) =
            evaluate_discovered_peripheral(peripheral, from_service_retrieval).await
        {
            out.push(found);
        }
    }
    Ok(())
}

/// Stage-2 限时 GATT 探针结果：区分“确认合法 MM3A”、“确认非 MM3A（可写入负缓存）”与“瞬时连接/发现失败（不污染负缓存）”。
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stage2ProbeOutcome {
    Verified {
        service_uuids: Vec<String>,
        has_gaia: bool,
        has_ota: bool,
    },
    ConfirmedNotMm3a,
    TransientFailure,
}

/// 纯函数：判断广播阶段与本地内存 GATT 缓存均未命中目标服务时，是否允许发起空中 `discover_services()` 探针。
///
/// - 若本地内存 `peripheral.services()` 已非空（且先前已判定不含 `1100`/`FF12`），说明该外设已确认非 MM3A，
///   严禁再向无关已连外设（鼠标/键盘/手表等）发空中 GATT 发现流量；
/// - 仅当外设来自 OS `retrieve_peripherals(FF12/1100)` 明确服务匹配，或满足 `is_mm3a_ble_probe_candidate`
///   （Bluetrum `0x0642` / MM3A 广播名且无冲突服务 UUID）时才允许进入 Stage-2 探针。
pub(super) fn should_enter_stage2_gatt_probe(
    from_service_retrieval: bool,
    adv_uuids: &[&str],
    cached_gatt_uuids: &[&str],
    manufacturer_company_ids: &[u16],
    local_name: Option<&str>,
) -> bool {
    if !cached_gatt_uuids.is_empty() {
        return false;
    }
    if from_service_retrieval {
        return true;
    }
    is_mm3a_ble_probe_candidate(adv_uuids, manufacturer_company_ids, local_name)
}

/// 纯函数：对 `discover_services()` 之后读取到的 GATT 服务 UUID 列表分类。
///
/// 任何真实 BLE GATT 服务端至少会暴露 GAP (`0x1800`) / GATT (`0x1801`)；若返回空集合，
/// 说明触发了 `BlueZ` `ServicesResolved` 竞态或 `CoreBluetooth` 断连竞态，必须归为
/// `TransientFailure` 以避免污染 5 分钟负缓存。
pub(super) fn classify_stage2_discovered_services(
    service_uuids: Vec<String>,
) -> Stage2ProbeOutcome {
    if service_uuids.is_empty() {
        return Stage2ProbeOutcome::TransientFailure;
    }
    let refs: Vec<&str> = service_uuids.iter().map(String::as_str).collect();
    let (has_gaia, has_ota) = filter_mm3a_ble_services(&refs);
    if should_keep_probe_connection(has_gaia, has_ota) {
        Stage2ProbeOutcome::Verified {
            service_uuids,
            has_gaia,
            has_ota,
        }
    } else {
        Stage2ProbeOutcome::ConfirmedNotMm3a
    }
}

async fn evaluate_discovered_peripheral(
    peripheral: Peripheral,
    from_service_retrieval: bool,
) -> Option<DiscoveredBlePeripheral> {
    let peripheral_id = peripheral.id().to_string();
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

    // 优先检查本地内存 GATT 缓存（零射频），既可免去冗余空中 discover_services，
    // 也可直接排除已暴露非 MM3A 服务的已连外设（鼠标/键盘/手表等）。
    let cached_gatt_uuids: Vec<String> = peripheral
        .services()
        .into_iter()
        .map(|svc| svc.uuid.to_string())
        .collect();
    let cached_gatt_refs: Vec<&str> = cached_gatt_uuids.iter().map(String::as_str).collect();
    let (cached_has_gaia, cached_has_ota) = filter_mm3a_ble_services(&cached_gatt_refs);

    let mut probed_in_stage2 = false;
    let mut kept_open_guard = None;
    let (uuid_strings, has_gaia_service, has_ota_service) = if adv_has_gaia || adv_has_ota {
        (adv_uuid_strings, adv_has_gaia, adv_has_ota)
    } else if cached_has_gaia || cached_has_ota {
        (cached_gatt_uuids, cached_has_gaia, cached_has_ota)
    } else {
        let company_ids: Vec<u16> = props
            .as_ref()
            .map_or_default(|p| p.manufacturer_data.keys().copied().collect());
        if !should_enter_stage2_gatt_probe(
            from_service_retrieval,
            &adv_uuid_refs,
            &cached_gatt_refs,
            &company_ids,
            advertised_name.as_deref(),
        ) {
            return None;
        }
        // OS 服务检索已明确匹配 FF12/1100 的外设不跳过；普通广播候选在 Stage-2 负缓存期内直接跳过 GATT 建连。
        if !from_service_retrieval && is_stage2_probe_negatively_cached(&peripheral_id) {
            tracing::debug!(
                peripheral_id = %peripheral_id,
                "命中 Stage-2 负缓存，跳过非 MM3A 候选外设的重复 GATT 连接探针"
            );
            return None;
        }
        let (outcome, opened_by_probe) = probe_and_verify_mm3a_gatt_services(&peripheral).await;
        match outcome {
            Stage2ProbeOutcome::Verified {
                service_uuids,
                has_gaia,
                has_ota,
            } => {
                probed_in_stage2 = true;
                if opened_by_probe {
                    kept_open_guard = Some(Arc::new(KeptOpenProbeGuard::new(
                        peripheral.clone(),
                        peripheral_id.clone(),
                    )));
                }
                (service_uuids, has_gaia, has_ota)
            }
            Stage2ProbeOutcome::ConfirmedNotMm3a => {
                record_stage2_probe_negative_cache(&peripheral_id);
                return None;
            }
            Stage2ProbeOutcome::TransientFailure => return None,
        }
    };

    let identity = BleDeviceIdentity {
        peripheral_id: Some(peripheral_id.clone()),
        service_uuids: uuid_strings,
        advertised_name,
        reported_serial: None,
    };
    if identity.verify_ble_fail_closed().is_err() {
        if let Some(guard) = kept_open_guard.as_ref() {
            guard.disarm();
        }
        if probed_in_stage2 {
            record_stage2_probe_negative_cache(&peripheral_id);
            disconnect_discovered_peripheral(&peripheral).await;
        }
        return None;
    }

    remove_stage2_probe_negative_cache(&peripheral_id);
    Some(DiscoveredBlePeripheral {
        peripheral,
        identity,
        has_gaia_service,
        has_ota_service,
        kept_open_guard,
    })
}

/// 对广播未声明服务 UUID 的候选外设执行限时 GATT 探针并按 Fail-Closed 判定是否保留连接。
///
/// 返回 `(outcome, opened_by_probe)`，其中 `opened_by_probe == true` 表示本次探针新建立并保留了连接，
/// 调用方必须为其绑定 [`KeptOpenProbeGuard`] 防止外层超时取消时泄漏连接。
async fn probe_and_verify_mm3a_gatt_services(
    peripheral: &Peripheral,
) -> (Stage2ProbeOutcome, bool) {
    let was_connected = check_peripheral_is_connected(peripheral).await;
    let mut disconnect_guard = if was_connected {
        None
    } else {
        Some(ProbeDisconnectGuard::new(peripheral.clone()))
    };

    if !was_connected {
        match timeout(BLE_GATT_PROBE_TIMEOUT, peripheral.connect()).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => {
                if let Some(guard) = disconnect_guard.as_mut() {
                    guard.disarm();
                }
                return (Stage2ProbeOutcome::TransientFailure, false);
            }
            Err(_) => {
                if let Some(guard) = disconnect_guard.as_mut() {
                    guard.disarm();
                }
                // 超时后显式取消挂起连接，避免 CoreBluetooth/BlueZ 后台泄露句柄。
                disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT)
                    .await;
                return (Stage2ProbeOutcome::TransientFailure, false);
            }
        }
    }

    let outcome = match timeout(BLE_GATT_PROBE_TIMEOUT, peripheral.discover_services()).await {
        Ok(Ok(())) => {
            let uuids: Vec<String> = peripheral
                .services()
                .into_iter()
                .map(|svc| svc.uuid.to_string())
                .collect();
            classify_stage2_discovered_services(uuids)
        }
        Ok(Err(_)) | Err(_) => Stage2ProbeOutcome::TransientFailure,
    };

    if matches!(outcome, Stage2ProbeOutcome::Verified { .. }) {
        if let Some(guard) = disconnect_guard.as_mut() {
            guard.disarm();
        }
        (outcome, !was_connected)
    } else {
        if !was_connected {
            if let Some(guard) = disconnect_guard.as_mut() {
                guard.disarm();
            }
            disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT).await;
        }
        (outcome, false)
    }
}
