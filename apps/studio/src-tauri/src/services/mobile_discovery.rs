//! 移动端原生 BLE 发现与挂载服务。
//!
//! iOS 目标通过 `mm3a-transport/native-ble`（`CoreBluetooth` / `btleplug`）执行两阶段 Fail-Closed
//! GATT 扫描并挂载至 `Mm3aController`，且在应用切入后台时暂停轮询避免无谓唤醒；
//! Android 端原生 BLE/USB OTG JNI 驱动尚未接线，宿主跳过后台轮询循环，保持诚实离线态与零后台 CPU 唤醒。

#[cfg(target_os = "ios")]
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[cfg(target_os = "ios")]
use mm3a_core::Mm3aController;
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

/// iOS 原生 BLE 外设连接与特征发现上限超时。
#[cfg(target_os = "ios")]
pub(crate) const MOBILE_BLE_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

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

    pub(crate) fn set_backgrounded(&self, backgrounded: bool) {
        let was_backgrounded = self.backgrounded.swap(backgrounded, Ordering::AcqRel);
        if was_backgrounded && !backgrounded {
            self.foreground_notify.notify_waiters();
        }
    }

    pub(crate) async fn wait_until_foreground(&self) {
        loop {
            let notified = self.foreground_notify.notified();
            if !self.is_backgrounded() {
                return;
            }
            notified.await;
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

/// 刷新移动端原生 BLE 传输句柄；返回 BLE 挂载态或固件轨道是否发生变化。
#[cfg(target_os = "ios")]
pub(crate) async fn refresh_mobile_ble_transports(
    controller: &Arc<Mm3aController>,
    scan_timeout: Duration,
) -> bool {
    let (_, had_ble) = controller.transport_status().await;
    let prev_track = controller.track();

    let _ = controller.prune_disconnected_ble().await;
    let (_, cur_ble) = controller.transport_status().await;

    if !cur_ble {
        let total_timeout = scan_timeout.saturating_add(Duration::from_secs(5));
        if let Ok(Ok(peripherals)) = tokio::time::timeout(
            total_timeout,
            mm3a_transport::native_ble::scan_mm3a_ble_peripherals(scan_timeout),
        )
        .await
        {
            let mut attached = false;
            for item in peripherals {
                if attached || item.identity.verify_ble_fail_closed().is_err() {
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

    let (_, after_ble) = controller.transport_status().await;
    if after_ble && controller.needs_capability_probe() {
        let _ = controller.probe_capabilities_if_needed().await;
    }
    after_ble != had_ble || controller.track() != prev_track
}

/// iOS 后台 BLE 轻量轮询（切后台自动挂起零唤醒；Android 尚未接线原生驱动，宿主不启动此任务）。
#[cfg(target_os = "ios")]
pub(crate) fn spawn_mobile_ble_monitor(
    app_handle: tauri::AppHandle,
    controller: Arc<Mm3aController>,
    monitor_gate: Arc<MobileMonitorGate>,
) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(5));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            monitor_gate.wait_until_foreground().await;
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
                let _ = refresh_mobile_ble_transports(&controller, DEFAULT_MOBILE_BLE_SCAN_TIMEOUT)
                    .await;
            }
            if monitor_gate.is_backgrounded()
                || state.is_ota_active()
                || mm3a_core::session::should_backoff_background_poll()
            {
                continue;
            }
            let app_emit = app_handle.clone();
            let notifier: SnapshotNotifier = Arc::new(move |snap| {
                commands::broadcast_snapshot(&app_emit, snap);
            });
            let _ = state
                .refresh_snapshot_with_notifier_and_ble(Some(&notifier), false)
                .await;
        }
    });
}

/// 将 Tauri 移动端窗口焦点 / 恢复事件同步至 [`MobileMonitorGate`]，保证后台零轮询唤醒。
#[cfg(target_os = "ios")]
pub(crate) fn sync_mobile_monitor_run_event(
    app_handle: &tauri::AppHandle,
    event: &tauri::RunEvent,
) {
    if let Some(gate) = app_handle.try_state::<Arc<MobileMonitorGate>>() {
        match event {
            tauri::RunEvent::Resumed => gate.set_backgrounded(false),
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::Focused(focused),
                ..
            } => gate.set_backgrounded(!*focused),
            _ => {}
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
}
