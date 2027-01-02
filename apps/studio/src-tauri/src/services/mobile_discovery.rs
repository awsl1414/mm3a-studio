//! 移动端原生 BLE 发现与挂载服务。
//!
//! iOS 目标通过 `mm3a-transport/native-ble`（`CoreBluetooth` / `btleplug`）执行两阶段 Fail-Closed
//! GATT 扫描并挂载至 `Mm3aController`，且在应用切入后台时暂停轮询避免无谓唤醒；
//! Android 端原生 BLE/USB OTG JNI 驱动尚未接线，宿主跳过后台轮询循环，保持诚实离线态与零后台 CPU 唤醒。

#[cfg(target_os = "ios")]
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

#[cfg(target_os = "ios")]
use mm3a_core::Mm3aController;
#[cfg(target_os = "ios")]
use mm3a_transport::BleTransport;
#[cfg(target_os = "ios")]
use tauri::Manager;
use tokio::sync::Notify;

#[cfg(target_os = "ios")]
use crate::commands;
#[cfg(target_os = "ios")]
use crate::state::{SnapshotNotifier, StudioState};

/// 移动端后台单次 BLE 扫描窗口（兼顾发现率与功耗）。
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) const DEFAULT_MOBILE_BLE_SCAN_TIMEOUT: Duration = Duration::from_secs(4);
/// iOS 纯 BLE 已连接态后台快照轮询间隔（12 s，与桌面纯 BLE 自适应节拍一致）。
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
pub(crate) const MOBILE_BLE_CONNECTED_POLL_INTERVAL: Duration = Duration::from_secs(12);
/// iOS 断连态主动 BLE 扫描指数退避序列（秒）：`9s -> 18s -> 36s -> 60s`（封顶）。
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
pub(crate) const MOBILE_BLE_DISCONNECTED_SCAN_BACKOFF_SECS: [u64; 4] = [9, 18, 36, 60];

/// iOS 原生 BLE 外设连接与特征发现上限超时。
#[cfg(target_os = "ios")]
pub(crate) const MOBILE_BLE_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// 移动端纯 BLE 轮询与断连扫描退避节拍器（已连 12 s；断连 9→18→36→60 s 封顶；回前台归零）。
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
#[derive(Debug, Clone, Default)]
pub(crate) struct MobileBlePollSchedule {
    disconnected_step: usize,
}

#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
impl MobileBlePollSchedule {
    pub(crate) fn reset(&mut self) {
        self.disconnected_step = 0;
    }

    pub(crate) fn next_delay(&mut self, has_ble: bool) -> Duration {
        if has_ble {
            self.disconnected_step = 0;
            return MOBILE_BLE_CONNECTED_POLL_INTERVAL;
        }
        let secs = MOBILE_BLE_DISCONNECTED_SCAN_BACKOFF_SECS[self.disconnected_step];
        if self.disconnected_step + 1 < MOBILE_BLE_DISCONNECTED_SCAN_BACKOFF_SECS.len() {
            self.disconnected_step += 1;
        }
        Duration::from_secs(secs)
    }
}

/// 当前编译目标是否已接线真实移动端硬件传输驱动（当前仅 iOS `CoreBluetooth` 就绪）。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const fn has_mobile_transport_backend() -> bool {
    cfg!(target_os = "ios")
}

/// 仅当目标移动平台存在真实传输后端时才启动后台 BLE 轮询任务，避免无驱动平台空转唤醒 CPU。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const fn should_spawn_mobile_ble_monitor(has_backend: bool) -> bool {
    has_backend
}

/// 移动端前后台暂停闸门：后台态挂起轮询协程，切回前台时立即唤醒，零丢唤醒竞态。
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
#[derive(Debug, Default)]
pub(crate) struct MobileMonitorGate {
    backgrounded: AtomicBool,
    resume_epoch: AtomicU64,
    foreground_notify: Notify,
}

#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
impl MobileMonitorGate {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn is_backgrounded(&self) -> bool {
        self.backgrounded.load(Ordering::Acquire)
    }

    pub(crate) fn resume_epoch(&self) -> u64 {
        self.resume_epoch.load(Ordering::Acquire)
    }

    pub(crate) fn set_backgrounded(&self, backgrounded: bool) {
        let was_backgrounded = self.backgrounded.swap(backgrounded, Ordering::AcqRel);
        if was_backgrounded && !backgrounded {
            self.resume_epoch.fetch_add(1, Ordering::AcqRel);
            self.foreground_notify.notify_waiters();
        }
    }

    pub(crate) async fn wait_until_foreground(&self) {
        loop {
            let notified = self.foreground_notify.notified();
            tokio::pin!(notified);
            // 必须在读取 `is_backgrounded()` 前显式注册 waiter，消除 `notify_waiters()` 丢唤醒死锁。
            notified.as_mut().enable();
            if !self.is_backgrounded() {
                return;
            }
            notified.await;
        }
    }

    /// 休眠 `delay` 或在应用切回前台时立即中断返回 `true`（消除切回前台后等待 12s/60s 的延迟）。
    #[cfg(test)]
    pub(crate) async fn sleep_or_foreground_resume(&self, delay: Duration) -> bool {
        let observed = self.resume_epoch();
        self.sleep_or_foreground_resume_since(delay, observed).await
    }

    /// 带代际校验的睡眠等待：若在本轮扫描/刷新期间已发生前台恢复则立即返回 `true`。
    #[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
    pub(crate) async fn sleep_or_foreground_resume_since(
        &self,
        delay: Duration,
        observed_epoch: u64,
    ) -> bool {
        let notified = self.foreground_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if self.resume_epoch() != observed_epoch {
            return true;
        }
        tokio::select! {
            () = notified => true,
            () = tokio::time::sleep(delay) => false,
        }
    }
}

/// 移动端后台 BLE 扫描门控输入上下文。
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) struct MobileBleScanContext {
    pub ota_active: bool,
    pub preview_active: bool,
    pub backoff_active: bool,
    pub has_ble: bool,
    pub app_backgrounded: bool,
}

/// 判断当前移动端后台轮询周期是否允许发起 BLE 扫描（OTA、预览、退避、已连或后台态时跳过）。
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) const fn should_run_mobile_ble_scan(ctx: MobileBleScanContext) -> bool {
    !ctx.ota_active
        && !ctx.preview_active
        && !ctx.backoff_active
        && !ctx.has_ble
        && !ctx.app_backgrounded
}

/// 在调用方已持有 `discovery_lock` 与 `ble_scan_in_progress` 守卫时执行 iOS 原生 BLE 扫描与挂载；
/// 扫描/建连完成后再次复核 `is_ota_active()`，绝不在 OTA 启动后误挂载或探测新句柄。
#[cfg(target_os = "ios")]
pub(crate) async fn refresh_mobile_ble_transports_locked(
    controller: &Arc<Mm3aController>,
    state: &StudioState,
    scan_timeout: Duration,
) -> bool {
    if state.is_ota_active() {
        return false;
    }
    let (_, had_ble) = controller.transport_status().await;
    let prev_track = controller.track();

    let _ = controller.prune_disconnected_ble().await;
    let (_, cur_ble) = controller.transport_status().await;

    if !cur_ble && !state.is_ota_active() {
        let total_timeout = scan_timeout.saturating_add(Duration::from_secs(5));
        if let Ok(Ok(peripherals)) = tokio::time::timeout(
            total_timeout,
            mm3a_transport::native_ble::scan_mm3a_ble_peripherals(scan_timeout),
        )
        .await
        {
            let mut attached = false;
            for item in peripherals {
                if attached
                    || state.is_ota_active()
                    || item.identity.verify_ble_fail_closed().is_err()
                {
                    mm3a_transport::native_ble::disconnect_discovered_peripheral(&item.peripheral)
                        .await;
                    continue;
                }
                let advertised_name = item.identity.advertised_name.clone();
                match tokio::time::timeout(
                    MOBILE_BLE_CONNECT_TIMEOUT,
                    mm3a_transport::native_ble::NativeBleTransport::connect(
                        item.peripheral.clone(),
                        advertised_name,
                    ),
                )
                .await
                {
                    Ok(Ok(transport)) => {
                        if state.is_ota_active() {
                            let _ = transport.disconnect().await;
                            continue;
                        }
                        controller.attach_ble(Arc::new(transport)).await;
                        attached = true;
                    }
                    Ok(Err(err)) => {
                        tracing::warn!(error = %err, "iOS BLE 外设连接失败，已安全断开");
                        mm3a_transport::native_ble::disconnect_discovered_peripheral(
                            &item.peripheral,
                        )
                        .await;
                    }
                    Err(_) => {
                        tracing::warn!("iOS BLE 外设连接超时，已安全断开");
                        mm3a_transport::native_ble::disconnect_discovered_peripheral(
                            &item.peripheral,
                        )
                        .await;
                    }
                }
            }
        }
    }

    if state.is_ota_active() {
        return false;
    }
    let (_, after_ble) = controller.transport_status().await;
    if after_ble && controller.needs_capability_probe() {
        let _ = controller.probe_capabilities_if_needed().await;
    }
    after_ble != had_ble || controller.track() != prev_track
}

/// 刷新移动端原生 BLE 传输句柄（受 `discovery_lock` 与 `ble_scan_in_progress` 互斥保护）。
#[cfg(target_os = "ios")]
pub(crate) async fn refresh_mobile_ble_transports(
    controller: &Arc<Mm3aController>,
    state: &StudioState,
    scan_timeout: Duration,
) -> bool {
    struct MobileBleScanGuard<'a>(&'a AtomicBool);
    impl Drop for MobileBleScanGuard<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }

    if state.is_ota_active() {
        return false;
    }
    let Ok(_discovery_guard) = state.discovery_lock.try_lock() else {
        return false;
    };
    state.ble_scan_in_progress.store(true, Ordering::Release);
    let _scan_guard = MobileBleScanGuard(&state.ble_scan_in_progress);
    refresh_mobile_ble_transports_locked(controller, state, scan_timeout).await
}

/// iOS 后台 BLE 自适应轮询（已连 12 s、断连 9→18→36→60 s 退避、切后台自动挂起零唤醒、回前台立即补采；
/// Android 尚未接线原生驱动，宿主不启动此任务）。
#[cfg(target_os = "ios")]
pub(crate) fn spawn_mobile_ble_monitor(
    app_handle: tauri::AppHandle,
    controller: Arc<Mm3aController>,
    monitor_gate: Arc<MobileMonitorGate>,
) {
    tauri::async_runtime::spawn(async move {
        let mut schedule = MobileBlePollSchedule::default();
        loop {
            monitor_gate.wait_until_foreground().await;
            let epoch_before = monitor_gate.resume_epoch();
            let state = app_handle.state::<StudioState>();
            let (_, has_ble) = controller.transport_status().await;
            let scan_allowed = should_run_mobile_ble_scan(MobileBleScanContext {
                ota_active: state.is_ota_active(),
                preview_active: state.is_preview_active(),
                backoff_active: mm3a_core::session::should_backoff_background_poll(),
                has_ble,
                app_backgrounded: monitor_gate.is_backgrounded(),
            });
            if scan_allowed {
                let _ = refresh_mobile_ble_transports(
                    &controller,
                    &state,
                    DEFAULT_MOBILE_BLE_SCAN_TIMEOUT,
                )
                .await;
            }
            if !monitor_gate.is_backgrounded()
                && !state.is_ota_active()
                && !mm3a_core::session::should_backoff_background_poll()
            {
                let app_emit = app_handle.clone();
                let notifier: SnapshotNotifier = Arc::new(move |snap| {
                    commands::broadcast_snapshot(&app_emit, snap);
                });
                let _ = state
                    .refresh_snapshot_with_notifier_and_ble(Some(&notifier), false)
                    .await;
            }
            if monitor_gate.is_backgrounded() {
                continue;
            }
            let (_, connected_after) = controller.transport_status().await;
            let delay = schedule.next_delay(connected_after);
            if monitor_gate
                .sleep_or_foreground_resume_since(delay, epoch_before)
                .await
            {
                schedule.reset();
            }
        }
    });
}

/// 将 Tauri 移动端窗口焦点 / 恢复事件同步至 [`MobileMonitorGate`] 与 `StudioState` 可见性，保证后台零轮询唤醒。
#[cfg(target_os = "ios")]
pub(crate) fn sync_mobile_monitor_run_event(
    app_handle: &tauri::AppHandle,
    event: &tauri::RunEvent,
) {
    let next_backgrounded = match event {
        tauri::RunEvent::Resumed => Some(false),
        tauri::RunEvent::WindowEvent {
            event: tauri::WindowEvent::Focused(focused),
            ..
        } => Some(!*focused),
        _ => None,
    };
    if let Some(bg) = next_backgrounded {
        if let Some(st) = app_handle.try_state::<StudioState>() {
            let _ = st.set_main_window_visible(!bg);
        }
        if let Some(gate) = app_handle.try_state::<Arc<MobileMonitorGate>>() {
            gate.set_backgrounded(bg);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::dto::PlatformCapabilities;

    #[test]
    fn mobile_ble_scan_gate_blocks_ota_preview_backoff_connected_and_backgrounded() {
        let base = MobileBleScanContext {
            ota_active: false,
            preview_active: false,
            backoff_active: false,
            has_ble: false,
            app_backgrounded: false,
        };
        assert!(should_run_mobile_ble_scan(base));
        assert!(!should_run_mobile_ble_scan(MobileBleScanContext {
            ota_active: true,
            ..base
        }));
        assert!(!should_run_mobile_ble_scan(MobileBleScanContext {
            preview_active: true,
            ..base
        }));
        assert!(!should_run_mobile_ble_scan(MobileBleScanContext {
            backoff_active: true,
            ..base
        }));
        assert!(!should_run_mobile_ble_scan(MobileBleScanContext {
            has_ble: true,
            ..base
        }));
        assert!(!should_run_mobile_ble_scan(MobileBleScanContext {
            app_backgrounded: true,
            ..base
        }));
    }

    #[test]
    fn mobile_ble_monitor_spawn_gate_requires_active_transport_backend() {
        assert!(!should_spawn_mobile_ble_monitor(false));
        assert!(should_spawn_mobile_ble_monitor(true));
        #[cfg(target_os = "ios")]
        assert!(has_mobile_transport_backend());
        #[cfg(not(target_os = "ios"))]
        assert!(!has_mobile_transport_backend());
    }

    #[tokio::test]
    async fn mobile_monitor_gate_pauses_in_background_and_resumes_on_foreground() {
        let gate = Arc::new(MobileMonitorGate::new());
        assert!(!gate.is_backgrounded());
        gate.wait_until_foreground().await;

        gate.set_backgrounded(true);
        assert!(gate.is_backgrounded());

        let gate_clone = Arc::clone(&gate);
        let waiter = tokio::spawn(async move {
            gate_clone.wait_until_foreground().await;
        });

        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(
            !waiter.is_finished(),
            "后台态期间轮询任务必须保持挂起，不得空转唤醒"
        );

        gate.set_backgrounded(false);
        tokio::time::timeout(Duration::from_secs(1), waiter)
            .await
            .expect("切回前台后应在 1 秒内唤醒")
            .expect("waiter 任务不应 panic");
        assert!(!gate.is_backgrounded());
    }

    #[test]
    fn android_and_ios_capabilities_do_not_overclaim_usb_hid() {
        assert!(!PlatformCapabilities::for_os("android").supports_usb_hid);
        assert!(!PlatformCapabilities::for_os("ios").supports_usb_hid);
    }

    #[test]
    fn mobile_ble_poll_schedule_uses_12s_connected_and_9_18_36_60_disconnected_backoff() {
        let mut sched = MobileBlePollSchedule::default();
        assert_eq!(sched.next_delay(true), Duration::from_secs(12));
        assert_eq!(sched.next_delay(false), Duration::from_secs(9));
        assert_eq!(sched.next_delay(false), Duration::from_secs(18));
        assert_eq!(sched.next_delay(false), Duration::from_secs(36));
        assert_eq!(sched.next_delay(false), Duration::from_secs(60));
        assert_eq!(sched.next_delay(false), Duration::from_secs(60));
        sched.reset();
        assert_eq!(sched.next_delay(false), Duration::from_secs(9));
        assert_eq!(sched.next_delay(true), Duration::from_secs(12));
        assert_eq!(sched.next_delay(false), Duration::from_secs(9));
    }

    #[tokio::test]
    async fn mobile_monitor_gate_sleep_interrupts_immediately_on_foreground_resume() {
        let gate = Arc::new(MobileMonitorGate::new());
        gate.set_backgrounded(true);
        let gate_bg = Arc::clone(&gate);
        let resume_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            gate_bg.set_backgrounded(false);
        });
        let started = std::time::Instant::now();
        let resumed = gate
            .sleep_or_foreground_resume(Duration::from_secs(30))
            .await;
        let _ = resume_task.await;
        assert!(resumed);
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
