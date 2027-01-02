//! Stage-2 BLE 探针保留连接的进程级 RAII 断连守卫与接管登记表。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use btleplug::platform::Peripheral;

use super::gatt::{BLE_GATT_PROBE_DISCONNECT_TIMEOUT, disconnect_peripheral_best_effort};

#[derive(Debug)]
pub(super) struct KeptOpenProbeGuard {
    peripheral: Peripheral,
    peripheral_id: String,
    disarmed: Arc<AtomicBool>,
}

impl KeptOpenProbeGuard {
    pub(super) fn new(peripheral: Peripheral, peripheral_id: String) -> Self {
        let disarmed = Arc::new(AtomicBool::new(false));
        global_kept_open_guard_registry().register(&peripheral_id, &disarmed);
        Self {
            peripheral,
            peripheral_id,
            disarmed,
        }
    }

    pub(super) fn disarm(&self) {
        self.disarmed.store(true, Ordering::Release);
        global_kept_open_guard_registry().prune_id(&self.peripheral_id);
    }
}

impl Drop for KeptOpenProbeGuard {
    fn drop(&mut self) {
        global_kept_open_guard_registry().prune_id(&self.peripheral_id);
        if !self.disarmed.swap(true, Ordering::AcqRel)
            && let Ok(handle) = tokio::runtime::Handle::try_current()
        {
            let peripheral = self.peripheral.clone();
            handle.spawn(async move {
                disconnect_peripheral_best_effort(&peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT)
                    .await;
            });
        }
    }
}

/// 进程级 Stage-2 保留连接守卫登记表：允许 `NativeBleTransport::connect` 与
/// `disconnect_discovered_peripheral` 在接管所有权时按 `peripheral_id` 解除对应守卫。
#[derive(Default)]
pub(super) struct KeptOpenGuardRegistry {
    entries: Mutex<HashMap<String, Vec<Weak<AtomicBool>>>>,
}

impl KeptOpenGuardRegistry {
    pub(super) fn register(&self, peripheral_id: &str, flag: &Arc<AtomicBool>) {
        let mut map = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let list = map.entry(peripheral_id.to_owned()).or_default();
        list.retain(|w| w.strong_count() > 0);
        list.push(Arc::downgrade(flag));
    }

    pub(super) fn disarm(&self, peripheral_id: &str) {
        let mut map = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(flags) = map.remove(peripheral_id) {
            for weak in flags {
                if let Some(flag) = weak.upgrade() {
                    flag.store(true, Ordering::Release);
                }
            }
        }
    }

    pub(super) fn prune_id(&self, peripheral_id: &str) {
        let mut map = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let should_remove = if let Some(list) = map.get_mut(peripheral_id) {
            list.retain(|w| w.strong_count() > 0);
            list.is_empty()
        } else {
            false
        };
        if should_remove {
            map.remove(peripheral_id);
        }
    }
}

fn global_kept_open_guard_registry() -> &'static KeptOpenGuardRegistry {
    static REGISTRY: OnceLock<KeptOpenGuardRegistry> = OnceLock::new();
    REGISTRY.get_or_init(KeptOpenGuardRegistry::default)
}

/// 在 `NativeBleTransport::connect` 或显式断连接管外设所有权前解除其 Stage-2 保留守卫。
pub(super) fn disarm_kept_open_probe_guard(peripheral_id: &str) {
    global_kept_open_guard_registry().disarm(peripheral_id);
}
