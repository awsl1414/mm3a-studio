//! 严格幂等失活的休眠/唤醒代际围栏（`ActivationFence`）。
//!
//! 防止 `mm3a-ctl` 2026-09-12 出现的 macOS 唤醒死锁问题：在核心已处于失活态时调用
//! `deactivate(old_gen)` 绝不能阻塞后续重新激活。

use std::sync::Mutex;

/// 围栏当前生命周期状态快照。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FenceState {
    pub generation: u64,
    pub active: bool,
}

/// [`ActivationFence::deactivate`] 的返回结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeactivateOutcome {
    /// 代际匹配，已从激活态正常切换至失活态。
    Deactivated { generation: u64 },
    /// 已处于失活态：按幂等空操作处理，避免阻塞唤醒恢复。
    AlreadyInactive { current_generation: u64 },
    /// 代际与当前激活代际不匹配，已忽略陈旧回调。
    StaleGeneration {
        expected: u64,
        current_generation: u64,
    },
}

/// 在系统休眠/唤醒周期内保护传输层激活态的线程安全代际围栏。
#[derive(Debug)]
pub struct ActivationFence {
    inner: Mutex<FenceState>,
}

impl Default for ActivationFence {
    fn default() -> Self {
        Self::new()
    }
}

impl ActivationFence {
    pub const fn new() -> Self {
        Self {
            inner: Mutex::new(FenceState {
                generation: 0,
                active: false,
            }),
        }
    }

    /// 推进代际计数、标记围栏为激活态，并返回新代际令牌。
    pub fn activate(&self) -> u64 {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.generation = guard.generation.wrapping_add(1);
        guard.active = true;
        guard.generation
    }

    /// 按 `expected_gen` 失活围栏。
    ///
    /// 若已处于失活态，直接返回 [`DeactivateOutcome::AlreadyInactive`] 作为幂等空操作，
    /// 不修改状态且不阻塞后续 [`Self::activate`]。
    pub fn deactivate(&self, expected_gen: u64) -> DeactivateOutcome {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !guard.active {
            return DeactivateOutcome::AlreadyInactive {
                current_generation: guard.generation,
            };
        }
        if guard.generation != expected_gen {
            return DeactivateOutcome::StaleGeneration {
                expected: expected_gen,
                current_generation: guard.generation,
            };
        }
        guard.active = false;
        DeactivateOutcome::Deactivated {
            generation: guard.generation,
        }
    }

    /// 在收到系统休眠通知时无条件强制失活并推进代际，使携带旧令牌的在途操作全部失效。
    pub fn invalidate_for_sleep(&self) -> u64 {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.generation = guard.generation.wrapping_add(1);
        guard.active = false;
        guard.generation
    }

    /// 仅当围栏处于激活态且 `generation` 等于当前代际时返回 `true`。
    pub fn is_live(&self, generation: u64) -> bool {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.active && guard.generation == generation
    }

    pub fn state(&self) -> FenceState {
        *self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
