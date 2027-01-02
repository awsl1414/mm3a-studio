//! Stage-2 GATT 探针负缓存（带 TTL 与容量上限）。
//!
//! 防止桌面上暴露 Bluetrum 厂商 ID `0x0642` 但并非 MM3A 的无关外设在每次主动 BLE 扫描时
//! 反复触发 `connect()` + `discover_services()` 射频干扰。

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Stage-2 GATT 核验确认非 MM3A 的外设 ID 负缓存默认 TTL（5 分钟）。
pub const DEFAULT_NEGATIVE_PROBE_TTL: Duration = Duration::from_secs(300);
/// Stage-2 负缓存最大条目上限（防长运行进程内存无界增长）。
pub const DEFAULT_NEGATIVE_PROBE_MAX_ENTRIES: usize = 256;

/// 确定性、带 TTL 与容量上限的 BLE Stage-2 负缓存（支持注入 `Instant` 单测）。
#[derive(Debug, Clone)]
pub struct NegativeProbeCache {
    ttl: Duration,
    max_entries: usize,
    entries: HashMap<String, Instant>,
}

impl Default for NegativeProbeCache {
    fn default() -> Self {
        Self::default_cache()
    }
}

impl NegativeProbeCache {
    pub fn new(ttl: Duration, max_entries: usize) -> Self {
        Self {
            ttl,
            max_entries,
            entries: HashMap::new(),
        }
    }

    pub fn default_cache() -> Self {
        Self::new(
            DEFAULT_NEGATIVE_PROBE_TTL,
            DEFAULT_NEGATIVE_PROBE_MAX_ENTRIES,
        )
    }

    pub const fn ttl(&self) -> Duration {
        self.ttl
    }

    pub const fn max_entries(&self) -> usize {
        self.max_entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 清理所有在 `now` 时刻已过期的缓存项。
    pub fn prune_expired_at(&mut self, now: Instant) {
        if self.ttl.is_zero() {
            self.entries.clear();
            return;
        }
        self.entries
            .retain(|_, recorded_at| now.saturating_duration_since(*recorded_at) < self.ttl);
    }

    /// 查询外设 ID 在 `now` 时刻是否仍处于负缓存有效期内；若已过期则就地移除并返回 `false`。
    pub fn is_blocked_at(&mut self, peripheral_id: &str, now: Instant) -> bool {
        if self.ttl.is_zero() {
            self.entries.remove(peripheral_id);
            return false;
        }
        if let Some(&recorded_at) = self.entries.get(peripheral_id) {
            if now.saturating_duration_since(recorded_at) < self.ttl {
                return true;
            }
            self.entries.remove(peripheral_id);
        }
        false
    }

    /// 记录在 `now` 时刻完成 Stage-2 GATT 探针并确认非 MM3A 的外设 ID。
    ///
    /// 写入前先驱逐过期条目；若仍超过容量上限则按最旧记录淘汰（同时间戳按字典序稳定淘汰）。
    pub fn record_failure_at(&mut self, peripheral_id: impl Into<String>, now: Instant) {
        if self.ttl.is_zero() || self.max_entries == 0 {
            return;
        }
        self.prune_expired_at(now);
        let id = peripheral_id.into();
        self.entries.insert(id, now);
        while self.entries.len() > self.max_entries {
            let oldest_key = self
                .entries
                .iter()
                .min_by(|(k1, t1), (k2, t2)| t1.cmp(t2).then_with(|| k1.cmp(k2)))
                .map(|(k, _)| k.clone());
            if let Some(key) = oldest_key {
                self.entries.remove(&key);
            } else {
                break;
            }
        }
    }

    /// 移除指定外设 ID（例如外设经服务校验确认为合法 MM3A 时自愈清理）。
    pub fn remove(&mut self, peripheral_id: &str) -> bool {
        self.entries.remove(peripheral_id).is_some()
    }

    /// 清空全部负缓存条目。
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

static GLOBAL_NEGATIVE_PROBE_CACHE: LazyLock<Mutex<NegativeProbeCache>> =
    LazyLock::new(|| Mutex::new(NegativeProbeCache::default_cache()));

/// 查询进程级 Stage-2 负缓存是否屏蔽指定外设 ID。
pub fn is_stage2_probe_negatively_cached(peripheral_id: &str) -> bool {
    GLOBAL_NEGATIVE_PROBE_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_blocked_at(peripheral_id, Instant::now())
}

/// 将 Stage-2 GATT 核验确认非 MM3A 的外设 ID 写入进程级负缓存。
pub(super) fn record_stage2_probe_negative_cache(peripheral_id: &str) {
    GLOBAL_NEGATIVE_PROBE_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .record_failure_at(peripheral_id.to_owned(), Instant::now());
}

/// 若外设被验证为合法 MM3A，从进程级负缓存移除该 ID 以实现自愈。
pub(super) fn remove_stage2_probe_negative_cache(peripheral_id: &str) {
    GLOBAL_NEGATIVE_PROBE_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(peripheral_id);
}

/// 清空进程级 Stage-2 负缓存（供显式故障排查或测试重置）。
pub fn clear_stage2_probe_negative_cache() {
    GLOBAL_NEGATIVE_PROBE_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}
