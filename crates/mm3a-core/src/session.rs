//! 单拥有者异步串行会话调度、代际围栏核验、Fail-Closed 身份门控与完整时序配置。

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use mm3a_protocol::constants::{HID_OP_READ, HID_REPORT_ID, HID_REPORT_LEN, HID_STALE_DRAIN_LIMIT};
use mm3a_transport::{
    ActivationFence, BleTransport, HidTransport, IdentityRejection, TransportError,
};
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::error::CoreError;

/// 单次 HID 读默认超时（ms）。
pub const DEFAULT_HID_READ_TIMEOUT_MS: u64 = 250;
/// 连续查询指令默认间隔（ms）。
pub const DEFAULT_QUERY_GAP_MS: u64 = 50;
/// 多段 `PEQ` 相邻频段写入默认间隔（ms）。
pub const DEFAULT_PEQ_BAND_DELAY_MS: u64 = 25;
/// 切换 `EQ_ACTIVE` 预设后默认稳定等待时长（ms）。
pub const DEFAULT_EQ_PRESET_SETTLE_MS: u64 = 150;
/// 触发 `HID 0x01` Flash 提交后默认稳定等待时长（ms）。
pub const DEFAULT_FLASH_COMMIT_SETTLE_MS: u64 = 200;
/// 设备打开或系统唤醒后默认稳定等待时长（ms）。
pub const DEFAULT_OPEN_OR_WAKE_SETTLE_MS: u64 = 1_000;
/// 原厂 `1.2.5` 上允许的低频 `PEQ` 余量提交（`HID 0x23`）最小间隔（ADR-002）。
pub const STOCK_PRE_GAIN_MIN_INTERVAL_MS: u64 = 500;
/// 离线单测模式下的 HID 读超时（ms）。
const TEST_HID_READ_TIMEOUT_MS: u64 = 50;

/// 完整实测控制器时序基线（`50/25/150/200/250/500/1000 ms`），允许离线单测设为 0 ms 延迟。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControllerTiming {
    /// 单次 HID 读超时（默认 `250 ms`）。
    pub hid_read_timeout_ms: u64,
    /// 连续查询指令间隔（默认 `50 ms`）。
    pub query_gap_ms: u64,
    /// 多段 `PEQ` 相邻频段写入间隔（默认 `25 ms`）。
    pub peq_band_delay_ms: u64,
    /// 切换 `EQ_ACTIVE` 预设后稳定等待时长（默认 `150 ms`）。
    pub eq_preset_settle_ms: u64,
    /// 触发 `HID 0x01` Flash 提交后稳定等待时长（默认 `200 ms`）。
    pub flash_commit_settle_ms: u64,
    /// 设备打开或系统唤醒后稳定等待时长（默认 `1_000 ms`）。
    pub open_or_wake_settle_ms: u64,
    /// 原厂 `1.2.5` 上允许的 `HID 0x23` 最小写入间隔（默认 `500 ms`）。
    pub stock_pre_gain_min_interval_ms: u64,
}

impl Default for ControllerTiming {
    fn default() -> Self {
        Self {
            hid_read_timeout_ms: DEFAULT_HID_READ_TIMEOUT_MS,
            query_gap_ms: DEFAULT_QUERY_GAP_MS,
            peq_band_delay_ms: DEFAULT_PEQ_BAND_DELAY_MS,
            eq_preset_settle_ms: DEFAULT_EQ_PRESET_SETTLE_MS,
            flash_commit_settle_ms: DEFAULT_FLASH_COMMIT_SETTLE_MS,
            open_or_wake_settle_ms: DEFAULT_OPEN_OR_WAKE_SETTLE_MS,
            stock_pre_gain_min_interval_ms: STOCK_PRE_GAIN_MIN_INTERVAL_MS,
        }
    }
}

impl ControllerTiming {
    /// 供离线单元测试使用的零等待时序配置（保留磨损限频间隔）。
    pub const fn fast_for_tests() -> Self {
        Self {
            hid_read_timeout_ms: TEST_HID_READ_TIMEOUT_MS,
            query_gap_ms: 0,
            peq_band_delay_ms: 0,
            eq_preset_settle_ms: 0,
            flash_commit_settle_ms: 0,
            open_or_wake_settle_ms: 0,
            stock_pre_gain_min_interval_ms: STOCK_PRE_GAIN_MIN_INTERVAL_MS,
        }
    }
}

/// 由单拥有者异步互斥锁保护的动态传输句柄、限频与互斥护栏状态。
pub(crate) struct SessionState {
    pub hid: Option<Arc<dyn HidTransport>>,
    pub ble: Option<Arc<dyn BleTransport>>,
    pub last_stock_pre_gain_write: Option<Instant>,
    pub multipoint_labs_enabled: bool,
    pub ldac_enabled: Option<bool>,
}

/// 代际绑定句柄，用于在休眠或热插拔后拦截旧代际在途请求。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionGeneration(pub u64);

/// 封装 `ActivationFence` 与单拥有者异步串行互斥锁的底层会话管理器。
pub(crate) struct SessionManager {
    pub state: Mutex<SessionState>,
    pub fence: ActivationFence,
    pub bound_generation: AtomicU64,
}

impl SessionManager {
    pub fn new(hid: Option<Arc<dyn HidTransport>>, ble: Option<Arc<dyn BleTransport>>) -> Self {
        let fence = ActivationFence::new();
        let initial_gen = fence.activate();
        Self {
            state: Mutex::new(SessionState {
                hid,
                ble,
                last_stock_pre_gain_write: None,
                multipoint_labs_enabled: false,
                ldac_enabled: None,
            }),
            fence,
            bound_generation: AtomicU64::new(initial_gen),
        }
    }

    pub fn current_bound_generation(&self) -> u64 {
        self.bound_generation.load(Ordering::Acquire)
    }

    pub fn reactivate(&self) -> u64 {
        let next = self.fence.activate();
        self.bound_generation.store(next, Ordering::Release);
        next
    }

    /// 校验当前绑定代际或显式代际令牌是否仍然活跃，失效立即返回 `CoreError::StaleGeneration`。
    pub fn verify_live(&self, expected_gen: u64) -> Result<(), CoreError> {
        if !self.fence.is_live(expected_gen) {
            let current = self.fence.state().generation;
            return Err(CoreError::StaleGeneration {
                expected: expected_gen,
                current,
            });
        }
        Ok(())
    }

    pub fn verify_current_live(&self) -> Result<(), CoreError> {
        self.verify_live(self.current_bound_generation())
    }
}

/// 每次 USB HID I/O 前强制执行 Fail-Closed 物理身份校验，彻底根除 `identity() == None` 静默放行。
pub(crate) fn verify_hid_identity(hid: &dyn HidTransport) -> Result<(), CoreError> {
    let identity = hid.identity().ok_or(TransportError::IdentityRejected(
        IdentityRejection::MissingIdentity,
    ))?;
    identity
        .verify_usb_device_fail_closed()
        .map_err(TransportError::IdentityRejected)?;
    Ok(())
}

/// 每次 BLE I/O 前强制执行 Fail-Closed 身份校验。
pub(crate) fn verify_ble_identity(ble: &dyn BleTransport) -> Result<(), CoreError> {
    let identity = ble.identity().ok_or(TransportError::IdentityRejected(
        IdentityRejection::MissingIdentity,
    ))?;
    identity
        .verify_ble_fail_closed()
        .map_err(TransportError::IdentityRejected)?;
    Ok(())
}

/// 在已持有单拥有者会话锁的前提下执行一次 `HID 0x4B` 写-读交换。
///
/// 1. 强制校验 USB Fail-Closed 物理身份；
/// 2. 最多执行 64 次非阻塞排空读；
/// 3. 收到合法 `4B 80` 响应但 `buf[2] != request[2]` 时显式返回 `CoreError::HidCommandCollision`（`WebHID` 串包告警）。
pub(crate) async fn hid_exchange_locked(
    hid: &dyn HidTransport,
    request: &[u8; HID_REPORT_LEN],
    timeout_ms: u64,
) -> Result<Option<[u8; HID_REPORT_LEN]>, CoreError> {
    verify_hid_identity(hid)?;
    let _ = hid.drain_stale_reports(HID_STALE_DRAIN_LIMIT).await?;
    hid.write_report(request).await?;
    let reply = hid.read_report(timeout_ms).await?;
    if let Some(buf) = reply {
        let expected_cmd = request[2];
        if buf[0] == HID_REPORT_ID && buf[1] == HID_OP_READ && buf[2] != expected_cmd {
            return Err(CoreError::HidCommandCollision {
                expected: expected_cmd,
                actual: buf[2],
            });
        }
    }
    Ok(reply)
}

/// 在已持有单拥有者会话锁的前提下执行一次 `HID 0x4B` 纯写入。
pub(crate) async fn hid_write_locked(
    hid: &dyn HidTransport,
    request: &[u8; HID_REPORT_LEN],
) -> Result<(), CoreError> {
    verify_hid_identity(hid)?;
    hid.write_report(request).await?;
    Ok(())
}

/// 在已持有单拥有者会话锁的前提下执行一次 BLE GAIA 纯写入（如 `F14`/`F16`/`F24`）。
pub(crate) async fn ble_gaia_write_locked(
    ble: &dyn BleTransport,
    pdu: &[u8],
) -> Result<(), CoreError> {
    verify_ble_identity(ble)?;
    if !ble.is_connected() {
        return Err(CoreError::Transport(TransportError::Disconnected));
    }
    ble.write_gaia(pdu).await?;
    Ok(())
}

/// 在已持有单拥有者会话锁的前提下执行一次 BLE GAIA 写-读交换。
pub(crate) async fn ble_gaia_exchange_locked(
    ble: &dyn BleTransport,
    pdu: &[u8],
    timeout_ms: u64,
) -> Result<Option<Vec<u8>>, CoreError> {
    verify_ble_identity(ble)?;
    if !ble.is_connected() {
        return Err(CoreError::Transport(TransportError::Disconnected));
    }
    let _ = ble
        .drain_stale_gaia_notifications(HID_STALE_DRAIN_LIMIT)
        .await?;
    ble.write_gaia(pdu).await?;
    Ok(ble.read_gaia_notification(timeout_ms).await?)
}
