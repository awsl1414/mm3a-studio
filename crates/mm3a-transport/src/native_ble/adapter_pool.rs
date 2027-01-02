//! 进程级 BLE 适配器复用单例、`CentralState::PoweredOn` 就绪等待、权限/开关诊断与已知外设零射频 ID 缓存。

use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use btleplug::api::{
    Central as _, CentralEvent, CentralState, Manager as _, RetrievePeripheralsOptions,
    bleuuid::uuid_from_u16,
};
use btleplug::platform::{Adapter, Manager, PeripheralId};
use futures_core::Stream;
use mm3a_protocol::constants::GAIA_SERVICE_UUID;
use tokio::sync::{Mutex as AsyncMutex, RwLock};
use tokio::time::{Instant, MissedTickBehavior, interval_at, sleep_until, timeout};

use super::gatt::OTA_SERVICE_UUID_SHORT;
use super::io::duration_to_timeout_ms;
use crate::identity::is_placeholder_serial;
use crate::traits::TransportError;

/// `Manager::new`、`adapters`、`adapter_state` 等适配器控制操作超时上限。
pub(super) const BLE_ADAPTER_OP_TIMEOUT: Duration = Duration::from_secs(3);
/// 冷启动/休眠唤醒期间等待 BLE 适配器从 `CentralState::Unknown` 进入 `PoweredOn` 的最大时长。
pub const BLE_ADAPTER_READY_TIMEOUT: Duration = Duration::from_millis(1_500);
/// 等待 `PoweredOn` 期间的兜底状态轮询间隔（防止部分平台未发送 `StateUpdate` 事件）。
pub(super) const BLE_ADAPTER_READY_POLL_INTERVAL: Duration = Duration::from_millis(150);
/// 进程级已验证 MM3A BLE 外设 ID 记忆上限（按最近验证优先 LRU 保留）。
const MAX_KNOWN_MM3A_BLE_IDS: usize = 16;

/// BLE 适配器就绪探测与权限/开关诊断状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BleAdapterReadiness {
    PoweredOn,
    PoweredOff,
    Unauthorized,
    NotReadyTimeout,
    Error,
}

/// 最近一次 BLE 适配器状态探测或初始化的结构化诊断摘要（不破坏既有扫描函数返回类型）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BleAdapterDiagnostic {
    pub state: BleAdapterReadiness,
    pub detail: Option<String>,
}

impl Default for BleAdapterDiagnostic {
    fn default() -> Self {
        Self {
            state: BleAdapterReadiness::PoweredOn,
            detail: None,
        }
    }
}

static LAST_ADAPTER_DIAGNOSTIC: LazyLock<Mutex<BleAdapterDiagnostic>> =
    LazyLock::new(|| Mutex::new(BleAdapterDiagnostic::default()));

pub(super) fn record_ble_adapter_diagnostic(state: BleAdapterReadiness, detail: Option<String>) {
    let mut guard = LAST_ADAPTER_DIAGNOSTIC
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = BleAdapterDiagnostic { state, detail };
}

/// 查询最近一次 BLE 适配器状态/权限诊断（区分 `PoweredOff`、`Unauthorized`、`NotReadyTimeout` 等）。
pub fn last_ble_adapter_diagnostic() -> BleAdapterDiagnostic {
    LAST_ADAPTER_DIAGNOSTIC
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

pub(super) fn is_bluetooth_unauthorized_error(err: &btleplug::Error) -> bool {
    if matches!(err, btleplug::Error::PermissionDenied) {
        return true;
    }
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("permission denied")
        || lower.contains("unauthorized")
        || lower.contains("not authorized")
        || lower.contains("bluetooth access")
}

static CACHED_BLE_ADAPTERS: LazyLock<RwLock<Option<Vec<Adapter>>>> =
    LazyLock::new(|| RwLock::new(None));
static ADAPTER_INIT_GATE: LazyLock<AsyncMutex<()>> = LazyLock::new(|| AsyncMutex::new(()));

/// 主动失效进程级 BLE 适配器单例缓存（供适配器报错自愈或休眠恢复时重建 `CBCentralManager`/`BlueZ` 会话）。
pub async fn invalidate_cached_ble_adapters() {
    let mut guard = CACHED_BLE_ADAPTERS.write().await;
    *guard = None;
}

fn map_adapter_init_error(action: &str, err: &btleplug::Error) -> TransportError {
    if is_bluetooth_unauthorized_error(err) {
        let msg = format!("系统蓝牙权限未授权（Unauthorized）：{err}");
        tracing::warn!(action, error = %err, "BLE 适配器访问因蓝牙权限未授权失败");
        record_ble_adapter_diagnostic(BleAdapterReadiness::Unauthorized, Some(msg.clone()));
        return TransportError::Io { message: msg };
    }
    let msg = format!("{action}失败：{err}");
    tracing::warn!(action, error = %err, "BLE 适配器初始化/枚举失败");
    record_ble_adapter_diagnostic(BleAdapterReadiness::Error, Some(msg.clone()));
    TransportError::Io { message: msg }
}

async fn create_fresh_ble_adapters() -> Result<Vec<Adapter>, TransportError> {
    let manager = match timeout(BLE_ADAPTER_OP_TIMEOUT, Manager::new()).await {
        Ok(Ok(mgr)) => mgr,
        Ok(Err(err)) => return Err(map_adapter_init_error("btleplug 管理器初始化", &err)),
        Err(_) => {
            let timeout_ms = duration_to_timeout_ms(BLE_ADAPTER_OP_TIMEOUT);
            record_ble_adapter_diagnostic(
                BleAdapterReadiness::NotReadyTimeout,
                Some(format!("btleplug 管理器初始化超时（{timeout_ms} ms）")),
            );
            return Err(TransportError::Timeout { timeout_ms });
        }
    };

    match timeout(BLE_ADAPTER_OP_TIMEOUT, manager.adapters()).await {
        Ok(Ok(adapters)) => Ok(adapters),
        Ok(Err(err)) => Err(map_adapter_init_error("枚举 BLE 适配器", &err)),
        Err(_) => {
            let timeout_ms = duration_to_timeout_ms(BLE_ADAPTER_OP_TIMEOUT);
            record_ble_adapter_diagnostic(
                BleAdapterReadiness::NotReadyTimeout,
                Some(format!("枚举 BLE 适配器超时（{timeout_ms} ms）")),
            );
            Err(TransportError::Timeout { timeout_ms })
        }
    }
}

/// 获取（或按需重建）进程级复用 BLE 适配器单例列表，避免每次扫描重建 `CBCentralManager` 线程。
pub(super) async fn get_or_init_ble_adapters(
    force_refresh: bool,
) -> Result<Vec<Adapter>, TransportError> {
    if !force_refresh {
        let guard = CACHED_BLE_ADAPTERS.read().await;
        if let Some(adapters) = guard.as_ref()
            && !adapters.is_empty()
        {
            return Ok(adapters.clone());
        }
    }

    let _init_lock = ADAPTER_INIT_GATE.lock().await;
    if !force_refresh {
        let guard = CACHED_BLE_ADAPTERS.read().await;
        if let Some(adapters) = guard.as_ref()
            && !adapters.is_empty()
        {
            return Ok(adapters.clone());
        }
    }

    let fresh = create_fresh_ble_adapters().await?;
    let mut guard = CACHED_BLE_ADAPTERS.write().await;
    if fresh.is_empty() {
        *guard = None;
    } else {
        *guard = Some(fresh.clone());
    }
    Ok(fresh)
}

/// 枚举本机可用的 BLE 适配器列表（优先复用进程级缓存单例，附有界超时与权限诊断）。
pub async fn list_ble_adapters() -> Result<Vec<Adapter>, TransportError> {
    get_or_init_ble_adapters(false).await
}

/// 纯可测原语：显式等待 BLE 适配器进入 `CentralState::PoweredOn`（上限 `wait_timeout`），
/// 消除冷启动/休眠唤醒期 `CentralState::Unknown` 竞态导致的静默空扫描，并清晰区分 `PoweredOff`/`Unauthorized`。
pub(super) async fn wait_for_adapter_powered_on_with<S, SF, E, EF>(
    mut get_state: S,
    subscribe_events: E,
    wait_timeout: Duration,
    poll_interval: Duration,
) -> BleAdapterReadiness
where
    S: FnMut() -> SF,
    SF: Future<Output = Result<CentralState, btleplug::Error>>,
    E: FnOnce() -> EF,
    EF: Future<Output = Result<Pin<Box<dyn Stream<Item = CentralEvent> + Send>>, btleplug::Error>>,
{
    match get_state().await {
        Ok(CentralState::PoweredOn) => return BleAdapterReadiness::PoweredOn,
        Ok(CentralState::PoweredOff) => return BleAdapterReadiness::PoweredOff,
        Ok(CentralState::Unknown) => {}
        Err(err) if is_bluetooth_unauthorized_error(&err) => {
            return BleAdapterReadiness::Unauthorized;
        }
        Err(_) => return BleAdapterReadiness::Error,
    }

    // 先订阅事件流再二次读取状态，彻底关闭 Unknown -> PoweredOn 切换发生在订阅前的窗口竞态。
    let mut events_stream = match subscribe_events().await {
        Ok(stream) => Some(stream),
        Err(err) if is_bluetooth_unauthorized_error(&err) => {
            return BleAdapterReadiness::Unauthorized;
        }
        Err(_) => None,
    };

    match get_state().await {
        Ok(CentralState::PoweredOn) => return BleAdapterReadiness::PoweredOn,
        Ok(CentralState::PoweredOff) => return BleAdapterReadiness::PoweredOff,
        Ok(CentralState::Unknown) => {}
        Err(err) if is_bluetooth_unauthorized_error(&err) => {
            return BleAdapterReadiness::Unauthorized;
        }
        Err(_) => return BleAdapterReadiness::Error,
    }

    if wait_timeout.is_zero() {
        return BleAdapterReadiness::NotReadyTimeout;
    }

    let deadline = Instant::now() + wait_timeout;
    let effective_poll = if poll_interval.is_zero() {
        wait_timeout
    } else {
        poll_interval.min(wait_timeout)
    };
    let mut poller = interval_at(Instant::now() + effective_poll, effective_poll);
    poller.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        if let Some(stream) = events_stream.as_mut() {
            tokio::select! {
                maybe_event = poll_fn(|cx| Stream::poll_next(stream.as_mut(), cx)) => {
                    match maybe_event {
                        Some(CentralEvent::StateUpdate(CentralState::PoweredOn)) => {
                            return BleAdapterReadiness::PoweredOn;
                        }
                        Some(CentralEvent::StateUpdate(CentralState::PoweredOff)) => {
                            return BleAdapterReadiness::PoweredOff;
                        }
                        Some(_) => {}
                        None => {
                            events_stream = None;
                        }
                    }
                }
                _ = poller.tick() => {
                    match get_state().await {
                        Ok(CentralState::PoweredOn) => return BleAdapterReadiness::PoweredOn,
                        Ok(CentralState::PoweredOff) => return BleAdapterReadiness::PoweredOff,
                        Ok(CentralState::Unknown) => {}
                        Err(err) if is_bluetooth_unauthorized_error(&err) => {
                            return BleAdapterReadiness::Unauthorized;
                        }
                        Err(_) => return BleAdapterReadiness::Error,
                    }
                }
                () = sleep_until(deadline) => {
                    break;
                }
            }
        } else {
            tokio::select! {
                _ = poller.tick() => {
                    match get_state().await {
                        Ok(CentralState::PoweredOn) => return BleAdapterReadiness::PoweredOn,
                        Ok(CentralState::PoweredOff) => return BleAdapterReadiness::PoweredOff,
                        Ok(CentralState::Unknown) => {}
                        Err(err) if is_bluetooth_unauthorized_error(&err) => {
                            return BleAdapterReadiness::Unauthorized;
                        }
                        Err(_) => return BleAdapterReadiness::Error,
                    }
                }
                () = sleep_until(deadline) => {
                    break;
                }
            }
        }
    }

    match get_state().await {
        Ok(CentralState::PoweredOn) => BleAdapterReadiness::PoweredOn,
        Ok(CentralState::PoweredOff) => BleAdapterReadiness::PoweredOff,
        Ok(CentralState::Unknown) => BleAdapterReadiness::NotReadyTimeout,
        Err(err) if is_bluetooth_unauthorized_error(&err) => BleAdapterReadiness::Unauthorized,
        Err(_) => BleAdapterReadiness::Error,
    }
}

/// 等待真实 BLE 适配器进入 `CentralState::PoweredOn`（上限 `1,500 ms`）并记录结构化诊断。
pub(super) async fn wait_for_adapter_powered_on(adapter: &Adapter) -> BleAdapterReadiness {
    let readiness = wait_for_adapter_powered_on_with(
        || async {
            match timeout(BLE_ADAPTER_OP_TIMEOUT, adapter.adapter_state()).await {
                Ok(res) => res,
                Err(_) => Err(btleplug::Error::TimedOut(BLE_ADAPTER_OP_TIMEOUT)),
            }
        },
        || async {
            match timeout(BLE_ADAPTER_OP_TIMEOUT, adapter.events()).await {
                Ok(res) => res,
                Err(_) => Err(btleplug::Error::TimedOut(BLE_ADAPTER_OP_TIMEOUT)),
            }
        },
        BLE_ADAPTER_READY_TIMEOUT,
        BLE_ADAPTER_READY_POLL_INTERVAL,
    )
    .await;

    match readiness {
        BleAdapterReadiness::PoweredOn => {
            record_ble_adapter_diagnostic(BleAdapterReadiness::PoweredOn, None);
        }
        BleAdapterReadiness::PoweredOff => {
            tracing::warn!("BLE 适配器处于 PoweredOff 状态，请开启系统蓝牙");
            record_ble_adapter_diagnostic(
                BleAdapterReadiness::PoweredOff,
                Some("系统蓝牙处于关闭状态（PoweredOff）".to_owned()),
            );
        }
        BleAdapterReadiness::Unauthorized => {
            tracing::warn!("BLE 适配器未获系统蓝牙授权（Unauthorized）");
            record_ble_adapter_diagnostic(
                BleAdapterReadiness::Unauthorized,
                Some("应用缺少系统蓝牙访问权限（Unauthorized）".to_owned()),
            );
        }
        BleAdapterReadiness::NotReadyTimeout => {
            tracing::warn!(
                timeout_ms = duration_to_timeout_ms(BLE_ADAPTER_READY_TIMEOUT),
                "等待 BLE 适配器进入 PoweredOn 超时（仍为 Unknown/Resetting）"
            );
            record_ble_adapter_diagnostic(
                BleAdapterReadiness::NotReadyTimeout,
                Some("等待 BLE 适配器进入 PoweredOn 状态超时".to_owned()),
            );
        }
        BleAdapterReadiness::Error => {
            tracing::warn!("读取 BLE 适配器状态失败，将自动失效并尝试重建适配器单例");
            record_ble_adapter_diagnostic(
                BleAdapterReadiness::Error,
                Some("查询 BLE 适配器状态异常".to_owned()),
            );
        }
    }
    readiness
}

#[derive(Debug, Clone)]
struct KnownBleEntry {
    id_str: String,
    native_id: Option<PeripheralId>,
}

#[derive(Debug, Default)]
struct KnownMm3aBleCache {
    entries: VecDeque<KnownBleEntry>,
}

impl KnownMm3aBleCache {
    fn upsert(&mut self, id_str: &str, native_id: Option<PeripheralId>) {
        let trimmed = id_str.trim();
        if trimmed.is_empty() || is_placeholder_serial(trimmed) {
            return;
        }
        let normalized = trimmed.to_owned();
        let existing_native = self
            .entries
            .iter()
            .find(|e| e.id_str.eq_ignore_ascii_case(&normalized))
            .and_then(|e| e.native_id.clone());
        self.entries
            .retain(|e| !e.id_str.eq_ignore_ascii_case(&normalized));
        let resolved_native = native_id
            .or(existing_native)
            .or_else(|| parse_peripheral_id(&normalized));
        self.entries.push_front(KnownBleEntry {
            id_str: normalized,
            native_id: resolved_native,
        });
        while self.entries.len() > MAX_KNOWN_MM3A_BLE_IDS {
            self.entries.pop_back();
        }
    }

    fn remove(&mut self, id_str: &str) {
        let trimmed = id_str.trim();
        self.entries
            .retain(|e| !e.id_str.eq_ignore_ascii_case(trimmed));
    }

    fn contains(&self, id_str: &str) -> bool {
        let trimmed = id_str.trim();
        self.entries
            .iter()
            .any(|e| e.id_str.eq_ignore_ascii_case(trimmed))
    }

    fn id_strings(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.id_str.clone()).collect()
    }

    fn native_ids(&self) -> Vec<PeripheralId> {
        let mut out = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            if let Some(native) = entry
                .native_id
                .clone()
                .or_else(|| parse_peripheral_id(&entry.id_str))
                && !out.contains(&native)
            {
                out.push(native);
            }
        }
        out
    }
}

static KNOWN_MM3A_BLE_IDS: LazyLock<Mutex<KnownMm3aBleCache>> =
    LazyLock::new(|| Mutex::new(KnownMm3aBleCache::default()));

/// 将持久化外设 ID 字符串解析为平台 `btleplug::platform::PeripheralId`（macOS/iOS 为 UUID，Windows 为 `BDAddr`）。
pub(super) fn parse_peripheral_id(raw: &str) -> Option<PeripheralId> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    #[cfg(target_vendor = "apple")]
    {
        // 借用 uuid_from_u16 推导 btleplug 内部 uuid::Uuid 类型，无需额外引入 uuid 依赖。
        fn parse_uuid_like<T: std::str::FromStr>(_witness: fn(u16) -> T, s: &str) -> Option<T> {
            s.parse().ok()
        }
        parse_uuid_like(uuid_from_u16, trimmed).map(PeripheralId::from)
    }

    #[cfg(target_os = "windows")]
    {
        let addr: btleplug::api::BDAddr = trimmed.parse().ok()?;
        Some(PeripheralId::from(addr))
    }

    #[cfg(not(any(target_vendor = "apple", target_os = "windows")))]
    {
        None
    }
}

/// 由宿主应用注入持久化保存的最近已验证 MM3A BLE 外设 ID 列表，
/// 使冷启动即可走 `retrieve_peripherals(identifiers)` 零射频 `< 5 ms` 快路径。
pub fn set_last_known_mm3a_ble_ids<I, S>(ids: I)
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut cache = KNOWN_MM3A_BLE_IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.entries.clear();
    let collected: Vec<String> = ids.into_iter().map(Into::into).collect();
    // 逆序 upsert 使输入列表靠前的 ID 保持最高优先级（位于队列头部）。
    for id in collected.into_iter().rev() {
        cache.upsert(&id, None);
    }
}

/// 记住单个已通过 Fail-Closed 校验的 MM3A BLE 外设 ID 字符串，供后续重连与二次扫描走零射频快路径。
pub fn remember_verified_mm3a_ble_id(peripheral_id: impl Into<String>) {
    let mut cache = KNOWN_MM3A_BLE_IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let id = peripheral_id.into();
    cache.upsert(&id, None);
}

/// 内部快路径：直接记录平台 `PeripheralId` 与其字符串表示（在 Linux/Android 上也能实现进程内零射频快路径）。
pub(super) fn remember_verified_mm3a_ble_peripheral(peripheral_id: &PeripheralId) {
    let mut cache = KNOWN_MM3A_BLE_IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let id = peripheral_id.to_string();
    cache.upsert(&id, Some(peripheral_id.clone()));
}

/// 当记忆中的外设 ID 经实测确认不再属于 MM3A 时自动将其从快路径缓存剔除。
pub(super) fn forget_known_mm3a_ble_id(peripheral_id: &str) {
    let mut cache = KNOWN_MM3A_BLE_IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.remove(peripheral_id);
}

pub(super) fn is_known_mm3a_ble_id(peripheral_id: &str) -> bool {
    KNOWN_MM3A_BLE_IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(peripheral_id)
}

/// 读取当前进程记住的已验证 MM3A BLE 外设 ID 列表（按最近优先排序，供宿主应用持久化落盘）。
pub fn last_known_mm3a_ble_ids() -> Vec<String> {
    KNOWN_MM3A_BLE_IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .id_strings()
}

/// 清空进程级已知 MM3A BLE 外设 ID 缓存（供测试隔离或用户主动重置）。
pub fn clear_last_known_mm3a_ble_ids() {
    KNOWN_MM3A_BLE_IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entries
        .clear();
}

pub(super) fn build_mm3a_retrieve_options(
    known_ids: Vec<PeripheralId>,
) -> RetrievePeripheralsOptions {
    let mut services = vec![uuid_from_u16(OTA_SERVICE_UUID_SHORT)];
    if let Ok(gaia_uuid) = GAIA_SERVICE_UUID.parse() {
        services.push(gaia_uuid);
    }
    let identifiers = if known_ids.is_empty() {
        None
    } else {
        Some(known_ids)
    };
    RetrievePeripheralsOptions {
        identifiers,
        services: Some(services),
    }
}

/// 构造 MM3A `retrieve_peripherals` 检索选项：同时携带 `[FF12, 1100]` 服务选择器与已记忆的 MM3A 外设 ID 集合。
pub(super) fn mm3a_retrieve_options() -> RetrievePeripheralsOptions {
    let known_ids = KNOWN_MM3A_BLE_IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .native_ids();
    build_mm3a_retrieve_options(known_ids)
}
