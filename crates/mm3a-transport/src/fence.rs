//! Sleep/wake generation counter (`ActivationFence`) with strictly idempotent deactivation.
//!
//! Directly prevents the `mm3a-ctl` `2026-09-12` macOS wake-recovery wedge where calling
//! `deactivate(old_gen)` while the core was already inactive wedged subsequent re-activation.

use std::sync::Mutex;

/// Snapshot of the fence's current lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FenceState {
    pub generation: u64,
    pub active: bool,
}

/// Outcome of calling [`ActivationFence::deactivate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeactivateOutcome {
    /// Transitioned cleanly from active to inactive for the matching generation.
    Deactivated { generation: u64 },
    /// Already inactive: treated as a safe, idempotent no-op (never wedges wake recovery).
    AlreadyInactive { current_generation: u64 },
    /// Generation did not match the active generation (stale callback ignored).
    StaleGeneration {
        expected: u64,
        current_generation: u64,
    },
}

/// Thread-safe generation fence guarding transport activation across OS sleep/wake cycles.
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

    /// Advances the generation counter, marks the fence active, and returns the new generation token.
    pub fn activate(&self) -> u64 {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.generation = guard.generation.wrapping_add(1);
        guard.active = true;
        guard.generation
    }

    /// Deactivates the fence for `expected_gen`.
    ///
    /// If the fence is already inactive, returns [`DeactivateOutcome::AlreadyInactive`] as a
    /// strict idempotent no-op without mutating or blocking subsequent [`Self::activate`] calls.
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

    /// Forces deactivation on OS sleep notification regardless of prior generation and increments
    /// the generation so any in-flight operations carrying an older token are invalidated.
    pub fn invalidate_for_sleep(&self) -> u64 {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.generation = guard.generation.wrapping_add(1);
        guard.active = false;
        guard.generation
    }

    /// Returns true only if the fence is currently active AND `gen` matches the live generation.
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
