//! 后台自动发现 USB HID 建流避让闸门（非阻塞 `800 ms` 窗口）。

use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};

/// 后台自动发现检测到新插入 USB HID 设备后的非阻塞音频建流避让窗口（ms）。
///
/// 避免在 macOS `usbaudiod::performStartIO` 或单核 BT8961B UAC1 启动瞬间抢发 20+ 帧只读 HID 探针。
pub const DEFAULT_USB_ATTACH_SETTLE_MS: u64 = 800;

/// 处于 USB 建流避让窗口期间，唤醒定时器额外增加的微小余量（ms），避免到点早醒多转一轮。
const USB_ATTACH_SETTLE_WAKE_MARGIN_MS: u64 = 10;

/// USB 建流避让闸门评估结果（纯非阻塞状态机）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbAttachSettleDecision {
    /// 当前无待挂载的 USB 候选设备（状态已清零）。
    Absent,
    /// 新插入的 USB 候选设备仍在避让窗口内，调用方应在 `remaining` 后尽快复查。
    Settling { remaining: Duration },
    /// 可立即打开并探测 USB HID（避让窗口已满、已连接 USB 或用户手动触发跳过等待）。
    Ready,
}

/// 确定性、非阻塞的 USB 热插拔建流避让追踪器（支持注入 `Instant` 单测）。
///
/// 区分冷启动已在线 USB 设备（首轮观测立即放行 `Ready`，`0 ms` 零延迟）与运行期热插拔
/// （`Absent -> Present` 完整等待 `800 ms` 音频建流避让窗口）。
#[derive(Debug, Clone)]
pub struct UsbAttachSettleGate {
    settle_window: Duration,
    cold_boot_pending: bool,
    cold_boot_settled_key: Option<String>,
    first_seen_at: Option<Instant>,
    last_candidate_key: Option<String>,
}

impl Default for UsbAttachSettleGate {
    fn default() -> Self {
        Self::default_window()
    }
}

impl UsbAttachSettleGate {
    pub const fn new(settle_window: Duration) -> Self {
        Self {
            settle_window,
            cold_boot_pending: true,
            cold_boot_settled_key: None,
            first_seen_at: None,
            last_candidate_key: None,
        }
    }

    pub const fn default_window() -> Self {
        Self::new(Duration::from_millis(DEFAULT_USB_ATTACH_SETTLE_MS))
    }

    pub const fn settle_window(&self) -> Duration {
        self.settle_window
    }

    pub fn reset(&mut self) {
        self.cold_boot_pending = false;
        self.cold_boot_settled_key = None;
        self.first_seen_at = None;
        self.last_candidate_key = None;
    }

    /// 评估当前时刻是否允许打开/探测发现到的 USB HID 候选设备。
    pub fn evaluate(
        &mut self,
        now: Instant,
        candidate_key: Option<&str>,
        already_attached: bool,
        bypass_settle: bool,
    ) -> UsbAttachSettleDecision {
        let is_cold_boot = self.cold_boot_pending;
        self.cold_boot_pending = false;

        if already_attached {
            self.reset();
            return UsbAttachSettleDecision::Ready;
        }
        let Some(key) = candidate_key else {
            self.reset();
            return UsbAttachSettleDecision::Absent;
        };
        if bypass_settle || is_cold_boot || self.settle_window.is_zero() {
            // 冷启动时已插在主机上的 USB 设备已完成操作系统枚举与音频初始化，
            // 无需额外 800 ms 热插拔避让；记录该候选键，仅当后续物理拔插时才启动避让窗。
            self.first_seen_at = None;
            self.last_candidate_key = Some(key.to_owned());
            if is_cold_boot {
                self.cold_boot_settled_key = Some(key.to_owned());
            } else {
                self.cold_boot_settled_key = None;
            }
            return UsbAttachSettleDecision::Ready;
        }
        if self.cold_boot_settled_key.as_deref() == Some(key) {
            return UsbAttachSettleDecision::Ready;
        }
        self.cold_boot_settled_key = None;

        let same_candidate = self.last_candidate_key.as_deref() == Some(key);
        let first_seen = if same_candidate {
            if let Some(ts) = self.first_seen_at {
                ts
            } else {
                self.first_seen_at = Some(now);
                return UsbAttachSettleDecision::Settling {
                    remaining: self.settle_window,
                };
            }
        } else {
            self.first_seen_at = Some(now);
            self.last_candidate_key = Some(key.to_owned());
            return UsbAttachSettleDecision::Settling {
                remaining: self.settle_window,
            };
        };

        let elapsed = now.saturating_duration_since(first_seen);
        if elapsed >= self.settle_window {
            UsbAttachSettleDecision::Ready
        } else {
            UsbAttachSettleDecision::Settling {
                remaining: self.settle_window.saturating_sub(elapsed),
            }
        }
    }

    /// 只读查看当前仍需等待的剩余避让时长（无候选或已到点时返回 `None`）。
    pub fn remaining_at(&self, now: Instant) -> Option<Duration> {
        let first_seen = self.first_seen_at?;
        let elapsed = now.saturating_duration_since(first_seen);
        if elapsed >= self.settle_window {
            None
        } else {
            Some(self.settle_window.saturating_sub(elapsed))
        }
    }
}

static GLOBAL_USB_ATTACH_SETTLE_GATE: StdMutex<UsbAttachSettleGate> =
    StdMutex::new(UsbAttachSettleGate::default_window());

pub(super) fn evaluate_global_usb_settle(
    now: Instant,
    candidate_key: Option<&str>,
    already_attached: bool,
    bypass_settle: bool,
) -> UsbAttachSettleDecision {
    GLOBAL_USB_ATTACH_SETTLE_GATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .evaluate(now, candidate_key, already_attached, bypass_settle)
}

pub(super) fn reset_global_usb_settle() {
    GLOBAL_USB_ATTACH_SETTLE_GATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .reset();
}

/// 读取进程级后台 USB 建流避让闸门当前剩余等待时长（供轮询循环缩短唤醒周期）。
pub fn pending_usb_attach_settle_wait() -> Option<Duration> {
    GLOBAL_USB_ATTACH_SETTLE_GATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remaining_at(Instant::now())
}

/// 计算后台发现循环下一次唤醒间隔：避让期内缩短至 `remaining + 10 ms`（不超过默认轮询周期）。
pub fn compute_next_discovery_poll_interval(
    default_interval: Duration,
    settle_remaining: Option<Duration>,
) -> Duration {
    match settle_remaining {
        Some(remaining) => remaining
            .saturating_add(Duration::from_millis(USB_ATTACH_SETTLE_WAKE_MARGIN_MS))
            .min(default_interval),
        None => default_interval,
    }
}
