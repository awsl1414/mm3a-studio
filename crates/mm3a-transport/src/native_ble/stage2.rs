//! Stage-2 Fail-Closed GATT 候选过滤、并发有界探测与局部 GATT 防误拉黑分类。

use std::future::Future;
use std::sync::Arc;

use btleplug::api::Peripheral as _;
use btleplug::platform::Peripheral;
use mm3a_protocol::constants::BLUETRUM_BLE_COMPANY_ID;
use tokio::task::JoinSet;
use tokio::time::timeout;

use super::adapter_pool::{forget_known_mm3a_ble_id, remember_verified_mm3a_ble_peripheral};
use super::gatt::{
    BLE_GATT_PROBE_DISCONNECT_TIMEOUT, BLE_GATT_PROBE_TIMEOUT, check_peripheral_is_connected,
    disconnect_peripheral_best_effort, filter_mm3a_ble_services,
};
use super::negative_cache::{
    TRANSIENT_MM3A_NAME_NEGATIVE_PROBE_TTL, is_stage2_probe_negatively_cached,
    record_stage2_probe_negative_cache, record_stage2_probe_negative_cache_with_ttl,
    remove_stage2_probe_negative_cache,
};
use super::probe_guard::{KeptOpenProbeGuard, disarm_kept_open_probe_guard};
use crate::identity::BleDeviceIdentity;

/// Stage-2 GATT 候选并发探测上限，避免多个无关 Bluetrum (`0x0642`) 设备串行拖慢 MM3A。
pub(super) const BLE_STAGE2_MAX_CONCURRENCY: usize = 3;

/// 候选外设来源（区分 OS 服务/已知 ID 检索快路径与主动扫描路径）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CandidateSource {
    OsRetrieval { known_id: bool },
    ScannedOrLocal,
}

/// 纯函数：判断广播名称是否包含 MM3A / MOONDROP 特征词（不作为身份放行依据，仅用于候选与局部 GATT 区分）。
pub(super) fn is_mm3a_advertised_name(local_name: Option<&str>) -> bool {
    local_name.is_some_and(|name| {
        let upper = name.to_ascii_uppercase();
        upper.contains("MM3A") || upper.contains("MOONDROP")
    })
}

/// 纯函数：判断服务表是否仅包含通用标准 GATT 服务（GAP `0x1800` / GATT `0x1801` / Device Info `0x180A`）。
pub(super) fn is_only_generic_gatt_services(service_uuids: &[&str]) -> bool {
    if service_uuids.is_empty() {
        return false;
    }
    service_uuids.iter().all(|uuid| {
        let lower = uuid.trim().to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "00001800-0000-1000-8000-00805f9b34fb"
                | "00001801-0000-1000-8000-00805f9b34fb"
                | "0000180a-0000-1000-8000-00805f9b34fb"
                | "1800"
                | "1801"
                | "180a"
        )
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
    is_mm3a_advertised_name(local_name)
}

/// 纯函数：判定第二阶段 GATT 探针是否应保持已建立的连接供后续 [`super::NativeBleTransport::connect`] 直接复用。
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

/// Stage-2 限时 GATT 探针结果：
/// - `Verified`：确认为合法 MM3A；
/// - `TransientPartialGatt`：MM3A 名称外设仅枚举到通用 GATT 服务（10 s 短冷却，绝不 300 s 拉黑）；
/// - `ConfirmedNotMm3a`：确认非 MM3A（300 s 负缓存）；
/// - `TransientFailure`：瞬时连接/发现失败或空服务表（不污染负缓存）。
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stage2ProbeOutcome {
    Verified {
        service_uuids: Vec<String>,
        has_gaia: bool,
        has_ota: bool,
    },
    TransientPartialGatt,
    ConfirmedNotMm3a,
    TransientFailure,
}

/// 纯函数：判断广播阶段与本地内存 GATT 缓存均未命中目标服务时，是否允许发起空中 `discover_services()` 探针。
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

/// 纯函数：对 `discover_services()` 之后读取到的 GATT 服务 UUID 列表分类（兼容无名调用）。
#[cfg(test)]
pub(super) fn classify_stage2_discovered_services(
    service_uuids: Vec<String>,
) -> Stage2ProbeOutcome {
    classify_stage2_discovered_services_for_candidate(service_uuids, None)
}

/// 纯函数：结合广播名称对 `discover_services()` 返回的服务表分类。
///
/// 若外设广播名匹配 MM3A/MOONDROP 但本次仅枚举到通用 GATT 服务（`0x1800`/`0x1801`/`0x180A`），
/// 归类为 `TransientPartialGatt`（仅施加 `10 s` 短冷却），把 `300 s` 负缓存严格留给确认非 MM3A 设备。
pub(super) fn classify_stage2_discovered_services_for_candidate(
    service_uuids: Vec<String>,
    advertised_name: Option<&str>,
) -> Stage2ProbeOutcome {
    if service_uuids.is_empty() {
        return Stage2ProbeOutcome::TransientFailure;
    }
    let refs: Vec<&str> = service_uuids.iter().map(String::as_str).collect();
    let (has_gaia, has_ota) = filter_mm3a_ble_services(&refs);
    if should_keep_probe_connection(has_gaia, has_ota) {
        return Stage2ProbeOutcome::Verified {
            service_uuids,
            has_gaia,
            has_ota,
        };
    }
    if is_mm3a_advertised_name(advertised_name) && is_only_generic_gatt_services(&refs) {
        Stage2ProbeOutcome::TransientPartialGatt
    } else {
        Stage2ProbeOutcome::ConfirmedNotMm3a
    }
}

/// 并发有界且支持首个命中即早停的 Stage-2 候选探测执行器（使用 `JoinSet` 控制并发上限 `<= 3`）。
pub(super) async fn probe_candidates_bounded<C, T, F, Fut>(
    candidates: Vec<C>,
    max_concurrency: usize,
    stop_after_first: bool,
    probe_fn: F,
) -> Vec<T>
where
    C: Send + 'static,
    T: Send + 'static,
    F: Fn(C) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Option<T>> + Send + 'static,
{
    if candidates.is_empty() {
        return Vec::new();
    }
    let limit = max_concurrency.max(1);
    let probe_fn = Arc::new(probe_fn);
    let mut iter = candidates.into_iter();
    let mut join_set = JoinSet::new();

    for cand in iter.by_ref().take(limit) {
        let f = Arc::clone(&probe_fn);
        join_set.spawn(async move { f(cand).await });
    }

    let mut verified = Vec::new();
    while let Some(joined) = join_set.join_next().await {
        if let Ok(Some(item)) = joined {
            verified.push(item);
            if stop_after_first {
                join_set.abort_all();
                break;
            }
        }
        if let Some(next_cand) = iter.next() {
            let f = Arc::clone(&probe_fn);
            join_set.spawn(async move { f(next_cand).await });
        }
    }
    verified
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

async fn run_stage2_probe_for_candidate(
    peripheral: &Peripheral,
    peripheral_id: &str,
    advertised_name: Option<&str>,
    source: CandidateSource,
) -> Option<(Vec<String>, bool, bool, Option<Arc<KeptOpenProbeGuard>>)> {
    let from_os_retrieval = matches!(source, CandidateSource::OsRetrieval { .. });
    let is_known_id_retrieval = matches!(source, CandidateSource::OsRetrieval { known_id: true });
    // OS 纯服务匹配（FF12/1100）永不被负缓存屏蔽；普通广播候选与离线已知 ID 遵守冷却期。
    let check_neg_cache = !from_os_retrieval
        || (is_known_id_retrieval && !check_peripheral_is_connected(peripheral).await);
    if check_neg_cache && is_stage2_probe_negatively_cached(peripheral_id) {
        tracing::debug!(
            peripheral_id = %peripheral_id,
            "命中 Stage-2 负缓存，跳过候选外设的重复 GATT 连接探针"
        );
        return None;
    }

    let (outcome, opened_by_probe) =
        probe_and_verify_mm3a_gatt_services(peripheral, advertised_name).await;
    match outcome {
        Stage2ProbeOutcome::Verified {
            service_uuids,
            has_gaia,
            has_ota,
        } => {
            let guard = opened_by_probe.then(|| {
                Arc::new(KeptOpenProbeGuard::new(
                    peripheral.clone(),
                    peripheral_id.to_owned(),
                ))
            });
            Some((service_uuids, has_gaia, has_ota, guard))
        }
        Stage2ProbeOutcome::TransientPartialGatt => {
            tracing::warn!(
                peripheral_id = %peripheral_id,
                advertised_name = ?advertised_name,
                ttl_secs = TRANSIENT_MM3A_NAME_NEGATIVE_PROBE_TTL.as_secs(),
                "MM3A 名称外设本次仅枚举到通用 GATT 服务，施加 10 s 短冷却而非 300 s 拉黑"
            );
            record_stage2_probe_negative_cache_with_ttl(
                peripheral_id,
                TRANSIENT_MM3A_NAME_NEGATIVE_PROBE_TTL,
            );
            None
        }
        Stage2ProbeOutcome::ConfirmedNotMm3a => {
            record_stage2_probe_negative_cache(peripheral_id);
            if is_known_id_retrieval {
                forget_known_mm3a_ble_id(peripheral_id);
            }
            None
        }
        Stage2ProbeOutcome::TransientFailure => None,
    }
}

pub(super) async fn evaluate_discovered_peripheral(
    peripheral: Peripheral,
    source: CandidateSource,
) -> Option<DiscoveredBlePeripheral> {
    let peripheral_id = peripheral.id().to_string();
    let from_os_retrieval = matches!(source, CandidateSource::OsRetrieval { .. });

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
            from_os_retrieval,
            &adv_uuid_refs,
            &cached_gatt_refs,
            &company_ids,
            advertised_name.as_deref(),
        ) {
            return None;
        }
        let (service_uuids, has_gaia, has_ota, guard) = run_stage2_probe_for_candidate(
            &peripheral,
            &peripheral_id,
            advertised_name.as_deref(),
            source,
        )
        .await?;
        probed_in_stage2 = true;
        kept_open_guard = guard;
        (service_uuids, has_gaia, has_ota)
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
    remember_verified_mm3a_ble_peripheral(&peripheral.id());
    Some(DiscoveredBlePeripheral {
        peripheral,
        identity,
        has_gaia_service,
        has_ota_service,
        kept_open_guard,
    })
}

async fn probe_and_verify_mm3a_gatt_services(
    peripheral: &Peripheral,
    advertised_name: Option<&str>,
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
            classify_stage2_discovered_services_for_candidate(uuids, advertised_name)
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
