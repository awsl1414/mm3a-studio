//! 两阶段 Fail-Closed BLE 扫描编排、事件驱动早退扫描窗口与 RAII `stop_scan` 守卫。

use std::collections::HashSet;
use std::future::Future;
use std::time::Duration;

use btleplug::api::{Central as _, CentralEvent, CentralState, Peripheral as _, ScanFilter};
use btleplug::platform::{Adapter, Peripheral};
use mm3a_protocol::constants::BLUETRUM_BLE_COMPANY_ID;
use tokio::time::timeout;

use super::adapter_pool::{
    BLE_ADAPTER_OP_TIMEOUT, BleAdapterReadiness, get_or_init_ble_adapters,
    invalidate_cached_ble_adapters, is_known_mm3a_ble_id, mm3a_retrieve_options,
    record_ble_adapter_diagnostic, wait_for_adapter_powered_on,
};
use super::gatt::{
    BLE_GATT_PROBE_TIMEOUT, check_peripheral_is_connected, filter_mm3a_ble_services,
};
use super::io::duration_to_timeout_ms;
use super::negative_cache::is_stage2_probe_negatively_cached;
#[cfg(test)]
pub(super) use super::scan_window::run_active_scan_window_with_guard;
pub(super) use super::scan_window::{ScanEventSignal, run_event_driven_scan_window_with_guard};
use super::stage2::{
    BLE_STAGE2_MAX_CONCURRENCY, CandidateSource, evaluate_discovered_peripheral,
    is_mm3a_advertised_name, probe_candidates_bounded,
};
pub use super::stage2::{
    DiscoveredBlePeripheral, disconnect_discovered_peripheral, is_mm3a_ble_probe_candidate,
    should_keep_probe_connection,
};
#[cfg(test)]
pub(super) use super::stage2::{
    Stage2ProbeOutcome, classify_stage2_discovered_services, should_enter_stage2_gatt_probe,
};
use crate::traits::TransportError;

/// 停止主动 BLE 扫描（`stop_scan`）的收尾超时上限，防止适配器异常时阻塞退出。
const BLE_STOP_SCAN_TIMEOUT: Duration = Duration::from_secs(2);
/// 事件驱动扫描命中首个候选后的微聚合窗口（`80 ms`），收齐同一广播批次内的设备名与厂商数据后即早退。
pub const BLE_SCAN_EARLY_EXIT_COALESCE: Duration = Duration::from_millis(80);
/// 扫描事件回调中读取外设广播属性的单次微超时，避免阻塞早退事件循环。
const BLE_EVENT_PROPS_TIMEOUT: Duration = Duration::from_millis(150);

/// 原生 BLE 发现扫描模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BleScanMode {
    /// 零射频被动检索：仅查询 OS 蓝牙栈已连接/已缓存外设（`retrieve_peripherals`），绝不触发 `start_scan`。
    PassiveCachedOnly,
    /// 主动发现：仍优先执行零射频 `retrieve_peripherals` 快路径；仅当未命中已核验 MM3A 时才发起有限时长 `start_scan`。
    Active,
}

/// BLE 发现可调参数（支持多设备扫描与事件早退聚合时长自定义）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BleScanOptions {
    pub mode: BleScanMode,
    /// 主动扫描最大上限时长（仅作为上限，命中 MM3A 候选后提前早退）。
    pub scan_duration: Duration,
    /// 命中首个候选后的微聚合窗口（置零则命中立即早退）。
    pub early_exit_coalesce: Duration,
    /// 为 `true` 时在首个 MM3A 通过 Stage-2 核验后立即终止其余候选探测。
    pub stop_after_first: bool,
}

impl Default for BleScanOptions {
    fn default() -> Self {
        Self {
            mode: BleScanMode::Active,
            scan_duration: Duration::from_millis(1_500),
            early_exit_coalesce: BLE_SCAN_EARLY_EXIT_COALESCE,
            stop_after_first: true,
        }
    }
}

/// 零射频被动检索：仅查询本机 OS 蓝牙栈已连接/已缓存的 MM3A BLE 外设（`FF12`/`1100` 及已知 ID），绝不触发 `start_scan`。
pub async fn discover_cached_mm3a_ble_peripherals()
-> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    scan_mm3a_ble_peripherals_with_mode(BleScanMode::PassiveCachedOnly, Duration::ZERO).await
}

/// 两阶段 Fail-Closed 发现暴露 MM3A GATT 服务（`00001100-...` 或 `0000FF12-...`）的 BLE 外设。
///
/// 优先执行零射频 OS 缓存/已连/已知 ID 外设快路径；未命中时启动事件驱动早退扫描，
/// 并将 `scan_duration` 严格作为最大上限，由 RAII 守卫确保所有退出/取消路径无条件 `stop_scan()`。
pub async fn scan_mm3a_ble_peripherals(
    scan_duration: Duration,
) -> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    scan_mm3a_ble_peripherals_with_mode(BleScanMode::Active, scan_duration).await
}

/// 按指定 [`BleScanMode`] 执行 Fail-Closed BLE 外设发现（默认命中首个已核验 MM3A 即早停）。
pub async fn scan_mm3a_ble_peripherals_with_mode(
    mode: BleScanMode,
    scan_duration: Duration,
) -> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    scan_mm3a_ble_peripherals_with_options(BleScanOptions {
        mode,
        scan_duration,
        ..BleScanOptions::default()
    })
    .await
}

/// 按完整 [`BleScanOptions`] 执行 Fail-Closed BLE 外设发现。
pub async fn scan_mm3a_ble_peripherals_with_options(
    options: BleScanOptions,
) -> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    let mut ready_adapters = collect_ready_adapters(false).await?;
    if ready_adapters.is_empty() {
        return Ok(Vec::new());
    }

    let first_attempt = run_discovery_with_adapters(&ready_adapters, options).await;
    let out = match first_attempt {
        Ok(found) => found,
        Err(first_err) => {
            // 缓存适配器可能因系统休眠/重启失效：自动失效并重建单例重试一次。
            tracing::warn!(
                error = %first_err,
                "复用 BLE 适配器执行发现失败，自动重建适配器单例重试一次"
            );
            invalidate_cached_ble_adapters().await;
            ready_adapters = collect_ready_adapters(true).await?;
            if ready_adapters.is_empty() {
                return Ok(Vec::new());
            }
            run_discovery_with_adapters(&ready_adapters, options).await?
        }
    };

    tracing::debug!(
        mode = ?options.mode,
        scan_ms = duration_to_timeout_ms(options.scan_duration),
        count = out.len(),
        "完成 BLE 外设发现与 GATT 核验"
    );
    Ok(out)
}

async fn collect_ready_adapters(force_refresh: bool) -> Result<Vec<Adapter>, TransportError> {
    let adapters = get_or_init_ble_adapters(force_refresh).await?;
    let mut ready_adapters = Vec::with_capacity(adapters.len());
    let mut saw_error = false;
    for adapter in adapters {
        match wait_for_adapter_powered_on(&adapter).await {
            BleAdapterReadiness::PoweredOn => ready_adapters.push(adapter),
            BleAdapterReadiness::Error => saw_error = true,
            BleAdapterReadiness::PoweredOff
            | BleAdapterReadiness::Unauthorized
            | BleAdapterReadiness::NotReadyTimeout => {}
        }
    }
    if ready_adapters.is_empty() && saw_error && !force_refresh {
        invalidate_cached_ble_adapters().await;
        let fresh = get_or_init_ble_adapters(true).await?;
        for adapter in fresh {
            if wait_for_adapter_powered_on(&adapter).await == BleAdapterReadiness::PoweredOn {
                ready_adapters.push(adapter);
            }
        }
    }
    Ok(ready_adapters)
}

async fn run_discovery_with_adapters(
    ready_adapters: &[Adapter],
    options: BleScanOptions,
) -> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    execute_ble_discovery_pipeline(
        options.mode,
        || discover_cached_across_adapters(ready_adapters, options.stop_after_first),
        || active_scan_across_adapters(ready_adapters, options),
    )
    .await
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

async fn retrieve_os_connected_mm3a_candidates(adapter: &Adapter) -> Vec<Peripheral> {
    match timeout(
        BLE_GATT_PROBE_TIMEOUT,
        adapter.retrieve_peripherals(mm3a_retrieve_options()),
    )
    .await
    {
        Ok(Ok(list)) => list,
        Ok(Err(err)) => {
            tracing::debug!(error = %err, "retrieve_peripherals(FF12/1100+known_ids) 不可用或未返回结果");
            Vec::new()
        }
        Err(_) => {
            tracing::debug!("retrieve_peripherals(FF12/1100+known_ids) 超时");
            Vec::new()
        }
    }
}

async fn discover_cached_across_adapters(
    adapters: &[Adapter],
    stop_after_first: bool,
) -> Vec<DiscoveredBlePeripheral> {
    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();
    for adapter in adapters {
        let mut batch = Vec::new();
        for peripheral in retrieve_os_connected_mm3a_candidates(adapter).await {
            let id = peripheral.id().to_string();
            if !seen_ids.insert(id.clone()) {
                continue;
            }
            let known_id = is_known_mm3a_ble_id(&id);
            batch.push((peripheral, CandidateSource::OsRetrieval { known_id }));
        }

        if let Ok(Ok(known)) = timeout(BLE_ADAPTER_OP_TIMEOUT, adapter.peripherals()).await {
            for peripheral in known {
                let id = peripheral.id().to_string();
                if seen_ids.contains(&id) {
                    continue;
                }
                if !check_peripheral_is_connected(&peripheral).await {
                    continue;
                }
                seen_ids.insert(id);
                batch.push((peripheral, CandidateSource::ScannedOrLocal));
            }
        }

        let found = probe_candidates_bounded(
            batch,
            BLE_STAGE2_MAX_CONCURRENCY,
            stop_after_first,
            |(peripheral, source)| async move {
                evaluate_discovered_peripheral(peripheral, source).await
            },
        )
        .await;
        out.extend(found);
        if stop_after_first && !out.is_empty() {
            break;
        }
    }
    out
}

async fn active_scan_across_adapters(
    adapters: &[Adapter],
    options: BleScanOptions,
) -> Result<Vec<DiscoveredBlePeripheral>, TransportError> {
    let mut out = Vec::new();
    let mut last_err = None;
    let mut any_succeeded = false;
    for adapter in adapters {
        match active_scan_single_adapter(adapter, options, &mut out).await {
            Ok(()) => {
                any_succeeded = true;
                if options.stop_after_first && !out.is_empty() {
                    break;
                }
            }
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

async fn classify_central_scan_event(adapter: &Adapter, event: CentralEvent) -> ScanEventSignal {
    match event {
        CentralEvent::StateUpdate(CentralState::PoweredOff) => {
            record_ble_adapter_diagnostic(
                BleAdapterReadiness::PoweredOff,
                Some("主动扫描期间 BLE 适配器切换为 PoweredOff".to_owned()),
            );
            ScanEventSignal::AdapterPoweredOff
        }
        CentralEvent::ServicesAdvertisement { id, services } => {
            let uuid_strings: Vec<String> = services.iter().map(ToString::to_string).collect();
            let refs: Vec<&str> = uuid_strings.iter().map(String::as_str).collect();
            let (has_gaia, has_ota) = filter_mm3a_ble_services(&refs);
            if (has_gaia || has_ota) && !is_stage2_probe_negatively_cached(&id.to_string()) {
                ScanEventSignal::CandidateHit
            } else {
                ScanEventSignal::Ignore
            }
        }
        CentralEvent::ManufacturerDataAdvertisement {
            id,
            manufacturer_data,
        } => {
            let id_str = id.to_string();
            if is_stage2_probe_negatively_cached(&id_str)
                || !manufacturer_data.contains_key(&BLUETRUM_BLE_COMPANY_ID)
            {
                return ScanEventSignal::Ignore;
            }
            if let Ok(Ok(peripheral)) =
                timeout(BLE_EVENT_PROPS_TIMEOUT, adapter.peripheral(&id)).await
                && let Ok(Ok(Some(props))) =
                    timeout(BLE_EVENT_PROPS_TIMEOUT, peripheral.properties()).await
            {
                let adv_uuids: Vec<String> =
                    props.services.iter().map(ToString::to_string).collect();
                let adv_refs: Vec<&str> = adv_uuids.iter().map(String::as_str).collect();
                let company_ids: Vec<u16> = manufacturer_data.keys().copied().collect();
                let name = props.local_name.or(props.advertisement_name);
                return if is_mm3a_ble_probe_candidate(&adv_refs, &company_ids, name.as_deref()) {
                    ScanEventSignal::CandidateHit
                } else {
                    ScanEventSignal::Ignore
                };
            }
            ScanEventSignal::CandidateHit
        }
        CentralEvent::DeviceDiscovered(id) | CentralEvent::DeviceUpdated(id) => {
            let id_str = id.to_string();
            if is_stage2_probe_negatively_cached(&id_str) {
                return ScanEventSignal::Ignore;
            }
            let Ok(Ok(peripheral)) =
                timeout(BLE_EVENT_PROPS_TIMEOUT, adapter.peripheral(&id)).await
            else {
                return ScanEventSignal::Ignore;
            };
            let Ok(Ok(Some(props))) =
                timeout(BLE_EVENT_PROPS_TIMEOUT, peripheral.properties()).await
            else {
                return ScanEventSignal::Ignore;
            };
            let adv_uuids: Vec<String> = props.services.iter().map(ToString::to_string).collect();
            let adv_refs: Vec<&str> = adv_uuids.iter().map(String::as_str).collect();
            let company_ids: Vec<u16> = props.manufacturer_data.keys().copied().collect();
            let name = props.local_name.or(props.advertisement_name);
            if is_mm3a_ble_probe_candidate(&adv_refs, &company_ids, name.as_deref()) {
                ScanEventSignal::CandidateHit
            } else {
                ScanEventSignal::Ignore
            }
        }
        _ => ScanEventSignal::Ignore,
    }
}

async fn candidate_sort_rank(peripheral: &Peripheral, source: CandidateSource) -> u8 {
    if matches!(source, CandidateSource::OsRetrieval { .. }) {
        return 0;
    }
    if let Ok(Ok(Some(props))) = timeout(BLE_EVENT_PROPS_TIMEOUT, peripheral.properties()).await {
        let adv_uuids: Vec<String> = props.services.iter().map(ToString::to_string).collect();
        let adv_refs: Vec<&str> = adv_uuids.iter().map(String::as_str).collect();
        let (has_gaia, has_ota) = filter_mm3a_ble_services(&adv_refs);
        if has_gaia || has_ota {
            return 1;
        }
        let name = props.local_name.or(props.advertisement_name);
        if is_mm3a_advertised_name(name.as_deref()) {
            return 2;
        }
    }
    3
}

async fn active_scan_single_adapter(
    adapter: &Adapter,
    options: BleScanOptions,
    out: &mut Vec<DiscoveredBlePeripheral>,
) -> Result<(), TransportError> {
    // 严格在 start_scan 之前订阅适配器事件流，防止漏掉首个 +65 ms 广播包。
    let events_stream = match timeout(BLE_ADAPTER_OP_TIMEOUT, adapter.events()).await {
        Ok(Ok(stream)) => Some(stream),
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "订阅 BLE 扫描事件流失败，退化为固定上限等待");
            None
        }
        Err(_) => {
            tracing::warn!("订阅 BLE 扫描事件流超时，退化为固定上限等待");
            None
        }
    };

    let adapter_for_drop = adapter.clone();
    let early_hit = run_event_driven_scan_window_with_guard(
        events_stream,
        || adapter.start_scan(ScanFilter::default()),
        BLE_ADAPTER_OP_TIMEOUT,
        options.scan_duration,
        options.early_exit_coalesce,
        |event| classify_central_scan_event(adapter, event),
        || stop_scan_best_effort(adapter),
        move || spawn_stop_scan_on_drop(adapter_for_drop),
        |err| TransportError::Io {
            message: format!("启动 BLE 扫描失败：{err}"),
        },
    )
    .await?;
    tracing::debug!(early_hit, "完成事件驱动 BLE 主动扫描窗口");

    let scanned = match timeout(BLE_ADAPTER_OP_TIMEOUT, adapter.peripherals()).await {
        Ok(Ok(list)) => list,
        Ok(Err(err)) => {
            return Err(TransportError::Io {
                message: format!("读取 BLE 扫描结果失败：{err}"),
            });
        }
        Err(_) => {
            return Err(TransportError::Timeout {
                timeout_ms: duration_to_timeout_ms(BLE_ADAPTER_OP_TIMEOUT),
            });
        }
    };

    let mut seen_ids = HashSet::new();
    let mut ranked: Vec<(u8, Peripheral, CandidateSource)> = Vec::with_capacity(scanned.len());
    for p in retrieve_os_connected_mm3a_candidates(adapter).await {
        let id = p.id().to_string();
        if seen_ids.insert(id.clone()) {
            let source = CandidateSource::OsRetrieval {
                known_id: is_known_mm3a_ble_id(&id),
            };
            ranked.push((0, p, source));
        }
    }
    for p in scanned {
        if seen_ids.insert(p.id().to_string()) {
            let rank = candidate_sort_rank(&p, CandidateSource::ScannedOrLocal).await;
            ranked.push((rank, p, CandidateSource::ScannedOrLocal));
        }
    }
    ranked.sort_by_key(|(rank, _, _)| *rank);

    let candidates: Vec<(Peripheral, CandidateSource)> = ranked
        .into_iter()
        .map(|(_, peripheral, source)| (peripheral, source))
        .collect();
    let found =
        probe_candidates_bounded(
            candidates,
            BLE_STAGE2_MAX_CONCURRENCY,
            options.stop_after_first,
            |(peripheral, source)| async move {
                evaluate_discovered_peripheral(peripheral, source).await
            },
        )
        .await;
    out.extend(found);
    Ok(())
}
