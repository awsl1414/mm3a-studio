//! Studio → 操作系统 USB 音频端点异步合并队列与防回环守卫。
//!
//! - 生产路径通过 `mm3a_os_audio::sync_mm3a_usb_audio` 同步 UAC1 主音量/静音；
//! - 单元测试默认绑定无副作用空操作 Sink，且支持经 `set_sink` 注入记录/故障模拟 Sink，
//!   从而 100% 实测真实合并队列、`max_vol` 绑定与 RAII `in_flight` 守卫而绝不触碰宿主机系统音量。

use std::sync::{Arc, Mutex};

use mm3a_protocol::InputSource;

use crate::snapshot::StudioSnapshotDto;

/// 可注入 OS USB 音频同步回调。
pub(crate) type OsAudioSyncSink =
    Arc<dyn Fn(mm3a_os_audio::OsAudioSyncTarget) -> Result<(), String> + Send + Sync>;

#[derive(Default)]
struct CoalescedOsAudioSync {
    pending: Option<mm3a_os_audio::OsAudioSyncTarget>,
    in_flight: bool,
}

pub(crate) struct OsAudioSyncQueue {
    inner: Mutex<CoalescedOsAudioSync>,
    sink: Mutex<OsAudioSyncSink>,
}

impl OsAudioSyncQueue {
    pub(crate) fn default_for_runtime() -> Self {
        let sink: OsAudioSyncSink = if cfg!(test) {
            Arc::new(|_target| Ok(()))
        } else {
            Arc::new(|target| {
                mm3a_os_audio::sync_mm3a_usb_audio(target)
                    .map(|outcome| {
                        tracing::debug!(
                            ?target,
                            ?outcome,
                            "完成 Studio -> 操作系统 USB 音频端点同步"
                        );
                    })
                    .map_err(|err| err.to_string())
            })
        };
        Self {
            inner: Mutex::new(CoalescedOsAudioSync::default()),
            sink: Mutex::new(sink),
        }
    }

    #[cfg(test)]
    pub(crate) fn set_sink(&self, sink: OsAudioSyncSink) {
        let mut guard = self
            .sink
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = sink;
    }

    #[cfg(test)]
    pub(crate) fn is_in_flight(&self) -> bool {
        self.inner
            .lock()
            .is_ok_and(|g| g.in_flight || g.pending.is_some())
    }

    fn current_sink(&self) -> OsAudioSyncSink {
        Arc::clone(
            &self
                .sink
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    pub(crate) fn enqueue(self: &Arc<Self>, target: mm3a_os_audio::OsAudioSyncTarget) {
        let should_spawn = {
            let Ok(mut state) = self.inner.lock() else {
                return;
            };
            state.pending = Some(merge_sync_target(state.pending, target));
            if state.in_flight {
                false
            } else {
                state.in_flight = true;
                true
            }
        };

        if should_spawn {
            let queue = Arc::clone(self);
            tokio::task::spawn_blocking(move || drain_os_usb_audio_sync_queue(&queue));
        }
    }
}

pub(crate) fn merge_sync_target(
    prev: Option<mm3a_os_audio::OsAudioSyncTarget>,
    next: mm3a_os_audio::OsAudioSyncTarget,
) -> mm3a_os_audio::OsAudioSyncTarget {
    match prev {
        Some(existing) => {
            // `max_vol` 必须严格绑定提供 `volume_step` 的一方：避免仅静音更新（`volume_step: None`）
            // 把待同步的 100 档音量上限错覆为 16 档导致 `min(16) -> 0 dB` 满音爆轰。
            let (volume_step, max_vol) = match (next.volume_step, existing.volume_step) {
                (Some(step), _) => (
                    Some(step),
                    if next.max_vol > 0 {
                        next.max_vol
                    } else {
                        existing.max_vol
                    },
                ),
                (None, Some(step)) => (Some(step), existing.max_vol),
                (None, None) => (
                    None,
                    if next.max_vol > 0 {
                        next.max_vol
                    } else {
                        existing.max_vol
                    },
                ),
            };
            mm3a_os_audio::OsAudioSyncTarget {
                volume_step,
                max_vol,
                muted: next.muted.or(existing.muted),
            }
        }
        None => next,
    }
}

fn transport_mode_has_usb(transport_mode: &str) -> bool {
    matches!(transport_mode, "usb_hid" | "usb_hid+ble_gaia")
}

/// 严格守卫 Studio → 操作系统 USB 音频端点同步条件：
/// 仅在桌面端真实硬件后端（非预览、非 `dev-debug` 内存 Mock）、固件支持 UAC1 主音量
/// （`v2-lite`/`v2-full`/`v2-debug`，排除原厂 `1.2.5`）、当前存在 USB 链路且输入源为 `USB` 时允许同步。
pub(crate) fn should_sync_os_usb_audio(
    is_real_hardware_backend: bool,
    is_dev_mock_active: bool,
    snap: &StudioSnapshotDto,
) -> bool {
    is_real_hardware_backend
        && !is_dev_mock_active
        && snap.connected
        && snap.capabilities.supports_uac_master_vol
        && transport_mode_has_usb(&snap.transport_mode)
        && snap.input_source == InputSource::Usb
}

struct OsAudioInFlightGuard<'a>(&'a OsAudioSyncQueue);

impl Drop for OsAudioInFlightGuard<'_> {
    fn drop(&mut self) {
        let mut state = self
            .0
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.in_flight = false;
    }
}

fn drain_os_usb_audio_sync_queue(queue: &OsAudioSyncQueue) {
    // RAII 守卫确保即使底层 OS 音频驱动 panic 或提前退出，`in_flight` 标志也绝不永久泄漏。
    let _in_flight_guard = OsAudioInFlightGuard(queue);
    loop {
        let next_target = {
            let mut state = queue
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(target) = state.pending.take() else {
                return;
            };
            target
        };

        let sink = queue.current_sink();
        if let Err(err) = sink(next_target) {
            tracing::debug!(
                ?next_target,
                error = %err,
                "Studio -> 操作系统 USB 音频端点同步已忽略（best-effort）"
            );
        }
    }
}
