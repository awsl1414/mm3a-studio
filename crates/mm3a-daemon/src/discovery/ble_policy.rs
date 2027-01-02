//! 守护进程 BLE 发现卫生策略（零射频被动检索 vs 主动扫描）与全断开指数退避状态机。

use std::time::{Duration, Instant};

/// 全断开态主动 BLE 扫描初始退避间隔（`9 s`）。
pub const DISCONNECTED_BLE_BACKOFF_INITIAL: Duration = Duration::from_secs(9);
/// 全断开态主动 BLE 扫描退避上限（`60 s`：`9 s -> 18 s -> 36 s -> 60 s`）。
pub const DISCONNECTED_BLE_BACKOFF_MAX: Duration = Duration::from_secs(60);
/// USB HID 在线但 BLE 尚未挂载时的零射频 OS 缓存检索间隔（不发起主动射频扫描）。
pub const USB_CONNECTED_PASSIVE_BLE_INTERVAL: Duration = Duration::from_secs(9);

/// 单次发现刷新中允许对 BLE 执行的动作等级。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BleDiscoveryAction {
    /// BLE 已在线或本轮显式关闭 BLE 发现，完全跳过。
    Skip,
    /// 仅执行零射频 OS 缓存/已连外设检索（`retrieve_peripherals`），严禁触发 `start_scan`。
    PassiveCachedOnly,
    /// 允许执行主动 BLE 扫描（底层仍优先走零射频 `retrieve_peripherals` 快路径）。
    ActiveScan,
}

/// 本轮传输刷新中用于决策 BLE 发现策略的上下文快照。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BleDiscoveryInput {
    pub cur_hid: bool,
    pub cur_ble: bool,
    pub allow_ble_scan: bool,
    pub bypass_usb_settle: bool,
}

/// 纯函数：判定本轮传输刷新允许执行的 BLE 发现动作。
///
/// 规则（修复 BUG-H1 与零射频伴生链路检索）：
/// - BLE 已连接：`Skip`；
/// - `!allow_ble_scan`（未到期或本轮禁用主动射频扫描）：仍始终允许零射频 `PassiveCachedOnly`
///   （检索操作系统已连外设缓存，含 `cur_hid == true && !cur_ble` 伴生链路检查，零射频开销）；
/// - USB HID 已在线且属于常规后台轮询（`cur_hid && !cur_ble && !bypass_usb_settle`）：
///   仅允许 `PassiveCachedOnly`（零射频检索已连外设），严禁周期性触发 1M PHY 主动扫描干扰 A2DP；
/// - 全断开态（`!cur_hid && !cur_ble && allow_ble_scan`）或用户显式刷新/切离 USB 主动交接
///   （`bypass_usb_settle && allow_ble_scan`）：允许 `ActiveScan`。
pub const fn decide_ble_discovery_action(input: BleDiscoveryInput) -> BleDiscoveryAction {
    if input.cur_ble {
        return BleDiscoveryAction::Skip;
    }
    if !input.allow_ble_scan {
        return BleDiscoveryAction::PassiveCachedOnly;
    }
    if input.cur_hid && !input.bypass_usb_settle {
        return BleDiscoveryAction::PassiveCachedOnly;
    }
    BleDiscoveryAction::ActiveScan
}

/// 确定性的守护进程全断开 BLE 扫描指数退避状态机（`9 s -> 18 s -> 36 s -> 60 s`）。
///
/// 任何连接态变化（设备连接、设备断开、USB 物理插拔/避让状态切换）都会立即重置退避为 `9 s`。
#[derive(Debug, Clone)]
pub struct DisconnectedBleBackoff {
    initial_interval: Duration,
    max_interval: Duration,
    passive_interval: Duration,
    current_disconnected_interval: Duration,
    next_due_at: Instant,
    last_hid: bool,
    last_ble: bool,
    last_usb_settling: bool,
}

impl DisconnectedBleBackoff {
    pub fn new(now: Instant, initial_hid: bool, initial_ble: bool) -> Self {
        Self::with_schedule(
            now,
            initial_hid,
            initial_ble,
            DISCONNECTED_BLE_BACKOFF_INITIAL,
            DISCONNECTED_BLE_BACKOFF_MAX,
            USB_CONNECTED_PASSIVE_BLE_INTERVAL,
        )
    }

    pub fn with_schedule(
        now: Instant,
        initial_hid: bool,
        initial_ble: bool,
        initial_interval: Duration,
        max_interval: Duration,
        passive_interval: Duration,
    ) -> Self {
        let clamped_max = max_interval.max(initial_interval);
        Self {
            initial_interval,
            max_interval: clamped_max,
            passive_interval,
            current_disconnected_interval: initial_interval,
            next_due_at: now + initial_interval,
            last_hid: initial_hid,
            last_ble: initial_ble,
            last_usb_settling: false,
        }
    }

    /// 返回当前全断开态下一次扫描的退避间隔。
    pub const fn current_disconnected_interval(&self) -> Duration {
        self.current_disconnected_interval
    }

    /// 返回下一次允许触发 BLE 发现的时间点。
    pub const fn next_due_at(&self) -> Instant {
        self.next_due_at
    }

    /// 重置退避间隔为初始值（`9 s`），并从 `now` 起算下一次到期时刻。
    pub fn reset(&mut self, now: Instant) {
        self.current_disconnected_interval = self.initial_interval;
        self.next_due_at = now + self.initial_interval;
    }

    /// 在本轮热插拔轮询前评估是否允许触发 BLE 发现（`allow_ble_scan`）。
    ///
    /// - 全断开态（`!has_hid && !has_ble`）到期放行后按 `9 s -> 18 s -> 36 s -> 60 s` 翻倍封顶；
    /// - USB 在线且无 BLE（`has_hid && !has_ble`）按固定间隔放行（底层受 `BUG-H1` 策略约束仅执行零射频被动检索）；
    /// - 切源静默窗内 `deferred_disconnect_pending == true` 时立即放行并重置退避；
    /// - 检测到连接态变化时立刻重置退避。
    pub fn evaluate_tick(
        &mut self,
        now: Instant,
        has_hid: bool,
        has_ble: bool,
        deferred_disconnect_pending: bool,
    ) -> bool {
        if has_hid != self.last_hid || has_ble != self.last_ble {
            self.last_hid = has_hid;
            self.last_ble = has_ble;
            self.reset(now);
        }

        if has_ble {
            return false;
        }

        if deferred_disconnect_pending {
            self.reset(now);
            return true;
        }

        if now < self.next_due_at {
            return false;
        }

        if has_hid {
            self.current_disconnected_interval = self.initial_interval;
            self.next_due_at = now + self.passive_interval;
        } else {
            let next_interval = self
                .current_disconnected_interval
                .saturating_mul(2)
                .min(self.max_interval);
            self.current_disconnected_interval = next_interval;
            self.next_due_at = now + next_interval;
        }
        true
    }

    /// 在一轮刷新结束后同步最新 USB/BLE 连接态与 USB 避让状态，发生任何变更立即重置退避。
    pub fn observe_after_refresh(
        &mut self,
        now: Instant,
        after_hid: bool,
        after_ble: bool,
        usb_settling: bool,
    ) {
        if after_hid != self.last_hid
            || after_ble != self.last_ble
            || usb_settling != self.last_usb_settling
        {
            self.last_hid = after_hid;
            self.last_ble = after_ble;
            self.last_usb_settling = usb_settling;
            self.reset(now);
        }
    }
}
