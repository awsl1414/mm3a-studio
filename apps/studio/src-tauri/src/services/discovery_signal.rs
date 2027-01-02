//! 后台连接循环的传输状态分类、断连 BLE 扫描指数退避状态机与切源/前景唤醒信号。

#[cfg(desktop)]
use std::sync::OnceLock;
#[cfg(desktop)]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(desktop)]
use std::time::{Duration, Instant};

/// 断连态主动 BLE 扫描指数退避序列（秒）：`9s -> 18s -> 36s -> 60s`（封顶）。
#[cfg(desktop)]
pub(crate) const DISCONNECTED_BLE_SCAN_BACKOFF_SECS: [u64; 4] = [9, 18, 36, 60];
/// 切源物理交接空窗内的快速重挂轮询间隔（ms）。
#[cfg(desktop)]
pub(crate) const HANDOFF_REATTACH_POLL_INTERVAL_MS: u64 = 300;
/// 宽限期到期后唤醒执行 Fail-Closed 最终核验的额外余量（ms）。
#[cfg(desktop)]
const HANDOFF_EXPIRY_WAKE_PADDING_MS: u64 = 15;

/// 单次后台刷新后的连接拓扑摘要（驱动自适应轮询周期与断连 BLE 扫描指数退避）。
#[cfg(desktop)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollTransportState {
    /// 未连接任何传输通道（USB 3 s 热插拔检测 + BLE 指数退避扫描）。
    Disconnected,
    /// USB HID 已挂载（纯 USB 或 USB+BLE 双链路）：保持 3 s 轮询，不发起周期性主动 BLE 扫描。
    UsbHidActive,
    /// 仅纯 BLE 连接（`has_ble && !has_hid`）：放宽至 12 s 轮询，全窗隐藏时完全暂停。
    PureBleOnly,
}

#[cfg(desktop)]
impl PollTransportState {
    pub fn from_snapshot(snap: &crate::snapshot::StudioSnapshotDto) -> Self {
        if !snap.connected {
            return Self::Disconnected;
        }
        if snap.transport_mode == "ble_gaia" && !snap.can_control_off_timer {
            Self::PureBleOnly
        } else {
            Self::UsbHidActive
        }
    }
}

/// 断连态主动 BLE 扫描指数退避状态机（`9s -> 18s -> 36s -> 60s` 封顶）。
#[cfg(desktop)]
#[derive(Debug, Clone)]
pub(crate) struct BleScanBackoff {
    schedule: [Duration; 4],
    step: usize,
    next_due: tokio::time::Instant,
}

#[cfg(desktop)]
impl BleScanBackoff {
    #[cfg(test)]
    pub(crate) fn new(now: tokio::time::Instant) -> Self {
        Self::with_schedule(
            DISCONNECTED_BLE_SCAN_BACKOFF_SECS.map(Duration::from_secs),
            now,
        )
    }

    pub(crate) fn with_schedule(schedule: [Duration; 4], now: tokio::time::Instant) -> Self {
        Self {
            schedule,
            step: 0,
            next_due: now + schedule[0],
        }
    }

    /// 立即重置退避至首档（9 s），用于手动刷新、窗口聚焦/显现、USB 插拔或切离 USB 主动补扫。
    pub(crate) fn reset(&mut self, now: tokio::time::Instant) {
        self.step = 0;
        self.next_due = now + self.schedule[0];
    }

    #[cfg(test)]
    pub(crate) fn current_interval(&self) -> Duration {
        self.schedule[self.step]
    }

    pub(crate) fn time_until_due(&self, now: tokio::time::Instant) -> Duration {
        self.next_due.saturating_duration_since(now)
    }

    /// 到期则消费本次主动 BLE 扫描并推进退避档位（封顶至末档 60 s）。
    pub(crate) fn take_due(&mut self, now: tokio::time::Instant) -> bool {
        if now < self.next_due {
            return false;
        }
        if self.step + 1 < self.schedule.len() {
            self.step += 1;
        }
        self.next_due = now + self.schedule[self.step];
        true
    }
}

/// 切源交接快速重挂、主动 BLE 补链、前景唤醒与退避重置信号（无锁单调时钟 + `Notify`，零跨测试污染）。
#[cfg(desktop)]
pub(crate) struct HandoffSignal {
    origin: Instant,
    reattach_until_ms: AtomicU64,
    expiry_check_due_ms: AtomicU64,
    proactive_ble_due_ms: AtomicU64,
    foreground_resume_pending: AtomicBool,
    ble_scan_backoff_reset_pending: AtomicBool,
    ble_scan_due_immediately: AtomicBool,
    wake: tokio::sync::Notify,
}

#[cfg(desktop)]
impl HandoffSignal {
    pub(crate) fn new() -> Self {
        Self {
            origin: Instant::now(),
            reattach_until_ms: AtomicU64::new(0),
            expiry_check_due_ms: AtomicU64::new(0),
            proactive_ble_due_ms: AtomicU64::new(0),
            foreground_resume_pending: AtomicBool::new(false),
            ble_scan_backoff_reset_pending: AtomicBool::new(false),
            ble_scan_due_immediately: AtomicBool::new(false),
            wake: tokio::sync::Notify::new(),
        }
    }

    #[inline]
    fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    pub(crate) fn request_reattach(&self, grace_remaining_ms: u64) {
        if grace_remaining_ms == 0 {
            return;
        }
        let deadline = self.now_ms().saturating_add(grace_remaining_ms).max(1);
        self.reattach_until_ms.fetch_max(deadline, Ordering::AcqRel);
        self.expiry_check_due_ms
            .fetch_max(deadline, Ordering::AcqRel);
        self.wake.notify_one();
    }

    /// 预约一次切源宽限期到期后的单次对账刷新（无需在宽限期内 300 ms 快速轮询）。
    pub(crate) fn schedule_expiry_check_after(&self, grace_remaining_ms: u64) {
        if grace_remaining_ms == 0 {
            return;
        }
        let deadline = self.now_ms().saturating_add(grace_remaining_ms).max(1);
        self.expiry_check_due_ms
            .fetch_max(deadline, Ordering::AcqRel);
        self.wake.notify_one();
    }

    pub(crate) fn clear_reattach(&self) {
        self.reattach_until_ms.store(0, Ordering::Release);
        self.expiry_check_due_ms.store(0, Ordering::Release);
    }

    pub(crate) fn schedule_proactive_ble_after(&self, delay_ms: u64) {
        let due = self.now_ms().saturating_add(delay_ms).max(1);
        let mut current = self.proactive_ble_due_ms.load(Ordering::Acquire);
        loop {
            if current > 0 && current <= due {
                break;
            }
            match self.proactive_ble_due_ms.compare_exchange_weak(
                current,
                due,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
        self.ble_scan_backoff_reset_pending
            .store(true, Ordering::Release);
        self.wake.notify_one();
    }

    pub(crate) fn clear_proactive_ble(&self) {
        self.proactive_ble_due_ms.store(0, Ordering::Release);
    }

    /// Studio 窗口由隐藏/最小化回到前台时调用：立即唤醒后台循环执行新鲜轮询；
    /// 若当前处于离线态，触发 `0 ms` 立即 BLE 发现而非将退避推迟到 `+9 s`。
    pub(crate) fn request_foreground_resume(&self) {
        self.foreground_resume_pending
            .store(true, Ordering::Release);
        self.request_immediate_ble_scan();
    }

    /// 显式要求后台循环在断开态下以 `0 ms` 延迟立即触发一次 BLE 扫描（用于手动重试/前景恢复）。
    pub(crate) fn request_immediate_ble_scan(&self) {
        self.ble_scan_due_immediately.store(true, Ordering::Release);
        self.wake.notify_one();
    }

    /// 窗口重新聚焦或用户手动刷新时重置断连 BLE 扫描指数退避并唤醒循环。
    pub(crate) fn request_ble_scan_backoff_reset(&self) {
        self.ble_scan_backoff_reset_pending
            .store(true, Ordering::Release);
        self.wake.notify_one();
    }

    /// 窗口可见性变化（含隐藏）时通知循环重新评估休眠/暂停策略。
    pub(crate) fn notify_visibility_changed(&self) {
        self.wake.notify_one();
    }

    pub(crate) fn take_foreground_resume(&self) -> bool {
        self.foreground_resume_pending.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn take_ble_scan_backoff_reset(&self) -> bool {
        self.ble_scan_backoff_reset_pending
            .swap(false, Ordering::AcqRel)
    }

    pub(crate) fn take_ble_scan_due_immediately(&self) -> bool {
        self.ble_scan_due_immediately.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn has_pending_wake_work(&self) -> bool {
        self.foreground_resume_pending.load(Ordering::Acquire)
            || self.ble_scan_backoff_reset_pending.load(Ordering::Acquire)
            || self.ble_scan_due_immediately.load(Ordering::Acquire)
            || self.expiry_check_due_ms.load(Ordering::Acquire) > 0
            || self.proactive_ble_due_ms.load(Ordering::Acquire) > 0
            || self.is_reattach_active()
    }

    pub(crate) fn is_reattach_active(&self) -> bool {
        let until = self.reattach_until_ms.load(Ordering::Acquire);
        until > 0 && self.now_ms() < until
    }

    pub(crate) fn take_expiry_check_due(&self) -> bool {
        let due = self.expiry_check_due_ms.load(Ordering::Acquire);
        if due == 0 || self.now_ms() < due {
            return false;
        }
        // CAS 消费到期时间戳：若并发 `request_reattach` 已推迟截止时刻则失败返回 `false`，绝不误清新预约。
        if self
            .expiry_check_due_ms
            .compare_exchange(due, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let until = self.reattach_until_ms.load(Ordering::Acquire);
            if until > 0 && until <= due {
                let _ = self.reattach_until_ms.compare_exchange(
                    until,
                    0,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
            }
            true
        } else {
            false
        }
    }

    pub(crate) fn take_due_proactive_ble_scan(&self) -> bool {
        let due = self.proactive_ble_due_ms.load(Ordering::Acquire);
        due > 0
            && self.now_ms() >= due
            && self
                .proactive_ble_due_ms
                .compare_exchange(due, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }

    pub(crate) fn next_wake_delay(&self, poll_interval: Duration) -> Option<Duration> {
        let now = self.now_ms();
        let mut earliest_ms: Option<u64> = None;

        let until = self.reattach_until_ms.load(Ordering::Acquire);
        if until > now {
            let to_expiry = until
                .saturating_sub(now)
                .saturating_add(HANDOFF_EXPIRY_WAKE_PADDING_MS);
            let poll_ms = u64::try_from(poll_interval.as_millis())
                .unwrap_or(HANDOFF_REATTACH_POLL_INTERVAL_MS);
            earliest_ms = Some(poll_ms.min(to_expiry).max(1));
        }

        let expiry_due = self.expiry_check_due_ms.load(Ordering::Acquire);
        if expiry_due > 0 {
            let wait = if expiry_due > now {
                expiry_due
                    .saturating_sub(now)
                    .saturating_add(HANDOFF_EXPIRY_WAKE_PADDING_MS)
            } else {
                0
            };
            earliest_ms = Some(earliest_ms.map_or(wait, |cur| cur.min(wait)));
        }

        let ble_due = self.proactive_ble_due_ms.load(Ordering::Acquire);
        if ble_due > 0 {
            let wait = ble_due.saturating_sub(now);
            earliest_ms = Some(earliest_ms.map_or(wait, |cur| cur.min(wait)));
        }

        earliest_ms.map(Duration::from_millis)
    }

    pub(crate) fn notified(&self) -> tokio::sync::futures::Notified<'_> {
        self.wake.notified()
    }
}

#[cfg(desktop)]
pub(crate) fn global_handoff_signal() -> &'static HandoffSignal {
    static SIGNAL: OnceLock<HandoffSignal> = OnceLock::new();
    SIGNAL.get_or_init(HandoffSignal::new)
}

/// 通知后台连接循环进入 300 ms 切源物理交接快速重挂模式（桌面端生效，移动端为空操作）。
pub(crate) fn request_input_switch_handoff_reattach(grace_remaining_ms: u64) {
    #[cfg(desktop)]
    global_handoff_signal().request_reattach(grace_remaining_ms);
    #[cfg(not(desktop))]
    let _ = grace_remaining_ms;
}

/// 预约切源宽限期到期后的单次状态核验（用于双链切源等无需 300 ms 轮询的场景）。
pub(crate) fn schedule_input_switch_expiry_check(grace_remaining_ms: u64) {
    #[cfg(desktop)]
    global_handoff_signal().schedule_expiry_check_after(grace_remaining_ms);
    #[cfg(not(desktop))]
    let _ = grace_remaining_ms;
}

/// 传输通道重新挂载或离线收敛后停止 300 ms 快速重挂轮询。
pub(crate) fn clear_input_switch_handoff_reattach() {
    #[cfg(desktop)]
    global_handoff_signal().clear_reattach();
}

/// 桌面无 BLE 下切离 USB 后预约一次定向短时 BLE 发现扫描（~600 ms 后触发）。
pub(crate) fn schedule_proactive_ble_discovery_after(delay_ms: u64) {
    #[cfg(desktop)]
    global_handoff_signal().schedule_proactive_ble_after(delay_ms);
    #[cfg(not(desktop))]
    let _ = delay_ms;
}

/// BLE 已成功挂载后取消尚未触发的主动补扫预约。
pub(crate) fn clear_proactive_ble_discovery() {
    #[cfg(desktop)]
    global_handoff_signal().clear_proactive_ble();
}

/// 窗口从隐藏/最小化恢复到前台：立即触发一次新鲜快照轮询并重置断连 BLE 扫描退避。
#[cfg(desktop)]
pub(crate) fn notify_foreground_resume() {
    global_handoff_signal().request_foreground_resume();
}

/// 手动刷新或窗口聚焦时重置断连 BLE 扫描指数退避至首档 9 秒。
pub(crate) fn reset_disconnected_ble_scan_backoff() {
    #[cfg(desktop)]
    global_handoff_signal().request_ble_scan_backoff_reset();
}

/// 通知后台连接循环窗口隐藏态已更新（纯 BLE 全窗隐藏时尽快进入零轮询挂起态）。
#[cfg(desktop)]
pub(crate) fn notify_window_visibility_changed() {
    global_handoff_signal().notify_visibility_changed();
}

/// 纯函数：判断主窗口事件发生时是否应更新 `main_window_visible`。
///
/// 冷启动期间主窗口尚未完成 `notify_main_window_ready()`，系统发出的隐藏态 `Resized`/`Moved`/`Focused(false)`
/// 不得将 `main_window_visible` 误置为 `false`，否则会跳过首轮 BLE 发现。
#[cfg(desktop)]
pub(crate) const fn resolve_main_window_visibility_on_event(
    main_window_shown: bool,
    effectively_visible: bool,
) -> Option<bool> {
    if !main_window_shown && !effectively_visible {
        None
    } else {
        Some(effectively_visible)
    }
}
