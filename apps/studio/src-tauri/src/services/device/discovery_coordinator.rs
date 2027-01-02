//! 单飞合并发现协调器、冷启动完整探测与显式用户手动重试连接。
//!
//! 关键不变量：
//! - 严禁对冷启动或用户手动重试使用静默丢扫的 `try_lock()`：并发请求要么有序等待锁、要么合并挂载至
//!   已在途的完整 BLE 发现轮次（经 `watch::Sender<u64>` 零丢失唤醒）；
//! - 显式手动重试必须立即清空 300 s BLE Stage-2 负缓存与 USB HID 故障隔离表，
//!   并在 `Connecting -> Scanning -> Connected/Disconnected` 全程广播真实连接阶段直至本轮彻底收敛。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use mm3a_core::Mm3aController;
#[cfg(all(desktop, not(test)))]
use mm3a_daemon::NativeDiscoverySource;
#[cfg(all(desktop, not(test)))]
use mm3a_daemon::discovery::refresh_native_transports_with_settle;

use super::snapshot::SnapshotRefreshOptions;
use crate::error::CommandError;
use crate::services::discovery_loop::reset_disconnected_ble_scan_backoff;
use crate::snapshot::{ConnectionPhase, SnapshotNotifier, StudioSnapshotDto, StudioState};

/// 常规非 BLE 刷新遇到后台在途快速 USB 探测时的最大有界等待窗口（ms）。
const INITIAL_USB_DISCOVERY_WAIT_MS: u64 = 250;
/// 冷启动与手动重试等待单飞发现锁或合并在途完整扫描的最大有界时长（ms）。
const COALESCED_DISCOVERY_WAIT_MS: u64 = 12_000;

struct DiscoveryPassGuard<'a> {
    ble_flag: Option<&'a AtomicBool>,
    pass_seq: &'a tokio::sync::watch::Sender<u64>,
}

impl Drop for DiscoveryPassGuard<'_> {
    fn drop(&mut self) {
        if let Some(flag) = self.ble_flag {
            flag.store(false, Ordering::Release);
        }
        let next = self.pass_seq.borrow().wrapping_add(1);
        let _ = self.pass_seq.send(next);
    }
}

struct ActiveDiscoveryGuard<'a>(&'a AtomicBool);

impl<'a> ActiveDiscoveryGuard<'a> {
    fn enter(flag: &'a AtomicBool) -> Self {
        flag.store(true, Ordering::Release);
        Self(flag)
    }
}

impl Drop for ActiveDiscoveryGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn clear_host_discovery_negative_caches() {
    #[cfg(any(desktop, target_os = "ios"))]
    mm3a_transport::clear_stage2_probe_negative_cache();
    #[cfg(desktop)]
    mm3a_daemon::clear_hid_health_quarantine();
}

impl StudioState {
    fn emit_phase_if_changed(
        &self,
        phase: ConnectionPhase,
        discovery_hint: Option<String>,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) {
        let prev_rev = self.snapshot_revision();
        if let Ok(updated) = self.set_disconnected_connection_phase(phase, discovery_hint)
            && updated.revision != prev_rev
            && let Some(cb) = on_snapshot_updated
        {
            cb(&updated);
        }
    }

    pub(super) async fn run_native_discovery_if_available(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_ble_scan: bool,
        bypass_usb_settle: bool,
        coalesce_wait: bool,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) {
        if self.is_ota_active() {
            return;
        }

        // 若已有完整 BLE 扫描在途且当前属于可合并请求（冷启动/并发重试），直接等待在途扫描结束复用结果，
        // 彻底消除 `try_lock()` 静默丢扫与重复触发底层 CoreBluetooth 扫描。
        if coalesce_wait && allow_ble_scan && self.ble_scan_in_progress.load(Ordering::Acquire) {
            let mut rx = self.discovery_pass_seq.subscribe();
            let _ = tokio::time::timeout(
                Duration::from_millis(COALESCED_DISCOVERY_WAIT_MS),
                rx.changed(),
            )
            .await;
            return;
        }

        let acquired_guard = if coalesce_wait {
            tokio::time::timeout(
                Duration::from_millis(COALESCED_DISCOVERY_WAIT_MS),
                self.discovery_lock.lock(),
            )
            .await
            .ok()
        } else if !allow_ble_scan && !self.ble_scan_in_progress.load(Ordering::Acquire) {
            tokio::time::timeout(
                Duration::from_millis(INITIAL_USB_DISCOVERY_WAIT_MS),
                self.discovery_lock.lock(),
            )
            .await
            .ok()
        } else {
            self.discovery_lock.try_lock().ok()
        };

        let Some(_guard) = acquired_guard else {
            return;
        };

        // 获取发现锁后二次复核 OTA 锁与实时传输状态，消除排队期间启动 OTA 的 TOCTOU 竞态。
        if self.is_ota_active() {
            return;
        }
        let (cur_hid, cur_ble) = ctrl.transport_status().await;
        // 仅控制是否允许射频主动扫描；零射频 PassiveCachedOnly 始终由 `mm3a-daemon` 策略在 `!cur_ble` 时执行
        // （含 `cur_hid == true && !cur_ble` 的伴生蓝牙检索）。
        let effective_allow_ble_scan =
            allow_ble_scan && !cur_ble && (!cur_hid || bypass_usb_settle);
        let will_active_ble_scan = effective_allow_ble_scan && !cur_hid && !cur_ble;
        let _pass_guard = if will_active_ble_scan {
            self.ble_scan_in_progress.store(true, Ordering::Release);
            self.emit_phase_if_changed(ConnectionPhase::Scanning, None, on_snapshot_updated);
            DiscoveryPassGuard {
                ble_flag: Some(&self.ble_scan_in_progress),
                pass_seq: &self.discovery_pass_seq,
            }
        } else {
            DiscoveryPassGuard {
                ble_flag: None,
                pass_seq: &self.discovery_pass_seq,
            }
        };

        #[cfg(all(desktop, not(test)))]
        {
            let source = NativeDiscoverySource::default();
            let _ = refresh_native_transports_with_settle(
                ctrl,
                &source,
                effective_allow_ble_scan,
                bypass_usb_settle,
            )
            .await;
        }
        #[cfg(all(target_os = "ios", not(test)))]
        {
            let _ = bypass_usb_settle;
            if effective_allow_ble_scan {
                let _ = crate::services::mobile_discovery::refresh_mobile_ble_transports_locked(
                    ctrl,
                    self,
                    crate::services::mobile_discovery::DEFAULT_MOBILE_BLE_SCAN_TIMEOUT,
                )
                .await;
            }
        }
        #[cfg(not(any(all(desktop, not(test)), all(target_os = "ios", not(test)))))]
        {
            let _ = (ctrl, effective_allow_ble_scan, bypass_usb_settle);
        }
    }

    /// 冷启动首帧后的单飞后台完整发现（USB 0 ms 零避让 + BLE 并发回退）：
    /// 未收口前始终维持 `Connecting`/`Scanning`，仅在完整 USB+BLE 轮次结束且无设备时才落位 `Disconnected`。
    #[cfg(desktop)]
    pub async fn run_cold_boot_discovery(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if self.is_ota_active() || self.is_preview_active() {
            self.mark_initial_discovery_completed();
            return self.snapshot();
        }
        let active_guard = ActiveDiscoveryGuard::enter(&self.active_discovery_in_flight);
        self.emit_phase_if_changed(ConnectionPhase::Connecting, None, on_snapshot_updated);

        let first = self
            .refresh_snapshot_with_notifier_options(
                on_snapshot_updated,
                SnapshotRefreshOptions {
                    allow_ble_scan: false,
                    bypass_usb_settle: true,
                    skip_daemon_probe: false,
                    coalesce_wait: true,
                },
            )
            .await;
        let final_res = match first {
            Ok(snap)
                if !snap.connected
                    && self.native_discovery_enabled()
                    && !self.is_ota_active()
                    && !self.is_preview_active() =>
            {
                self.refresh_snapshot_with_notifier_options(
                    on_snapshot_updated,
                    SnapshotRefreshOptions {
                        allow_ble_scan: true,
                        bypass_usb_settle: true,
                        skip_daemon_probe: false,
                        coalesce_wait: true,
                    },
                )
                .await
            }
            other => other,
        };

        drop(active_guard);
        self.mark_initial_discovery_completed();
        if let Ok(ref snap) = final_res
            && !snap.connected
        {
            let prev_rev = snap.revision;
            if let Ok(settled) = self.transition_disconnected_if_needed() {
                if settled.revision != prev_rev
                    && let Some(cb) = on_snapshot_updated
                {
                    cb(&settled);
                }
                return Ok(settled);
            }
        }
        final_res
    }

    /// 面向前端主动点击「重试连接 / 刷新状态」：
    /// - 立即清除预览覆写、纯 BLE 静态缓存、300 s BLE Stage-2 负缓存与 USB HID 故障隔离表；
    /// - 若当前处于离线态：广播 `Connecting -> Scanning` 并**完整等待**本轮有界 USB + BLE 发现收敛后再返回；
    /// - 若当前已在线：仅执行快速状态刷新，不发起多余主动 BLE 射频扫描。
    pub async fn refresh_snapshot_for_user_request(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if (self.has_daemon_backend()
            || self.controller.is_some()
            || self.has_dev_mock_controller())
            && self.is_preview_active()
            && let Ok(mut flag) = self.preview_active.lock()
        {
            *flag = false;
            self.set_peq_bands_hydrated(false);
        }
        clear_host_discovery_negative_caches();
        reset_disconnected_ble_scan_backoff();
        if let Some(ctrl) = &self.controller {
            ctrl.invalidate_ble_static_cache().await;
        }
        #[cfg(feature = "dev-debug")]
        if let Some(mock_ctrl) = self.dev_debug.mock_controller() {
            mock_ctrl.invalidate_ble_static_cache().await;
        }

        let currently_connected = self.snapshot().is_ok_and(|snap| snap.connected);
        let should_run_full_retry = !currently_connected
            && self.native_discovery_enabled()
            && !self.is_ota_active()
            && !self.is_preview_active();

        if !should_run_full_retry {
            let res = self
                .refresh_snapshot_with_notifier_options(
                    on_snapshot_updated,
                    SnapshotRefreshOptions {
                        allow_ble_scan: false,
                        bypass_usb_settle: true,
                        skip_daemon_probe: false,
                        coalesce_wait: true,
                    },
                )
                .await;
            if res.as_ref().is_ok_and(|snap| snap.connected) {
                self.mark_initial_discovery_completed();
            }
            return res;
        }

        let active_guard = ActiveDiscoveryGuard::enter(&self.active_discovery_in_flight);
        self.emit_phase_if_changed(ConnectionPhase::Connecting, None, on_snapshot_updated);

        let retry_res = self
            .refresh_snapshot_with_notifier_options(
                on_snapshot_updated,
                SnapshotRefreshOptions {
                    allow_ble_scan: true,
                    bypass_usb_settle: true,
                    skip_daemon_probe: false,
                    coalesce_wait: true,
                },
            )
            .await;

        drop(active_guard);
        self.mark_initial_discovery_completed();
        if let Ok(ref snap) = retry_res
            && !snap.connected
        {
            let prev_rev = snap.revision;
            if let Ok(settled) = self.transition_disconnected_if_needed() {
                if settled.revision != prev_rev
                    && let Some(cb) = on_snapshot_updated
                {
                    cb(&settled);
                }
                return Ok(settled);
            }
        }
        retry_res
    }
}
