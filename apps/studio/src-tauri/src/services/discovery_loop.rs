//! 后台连接监控与设备发现循环：
//! 优先订阅运行中的 `mm3a-daemon` 事件流并实时维护 `daemon_reachable` 原子缓存；
//! 守护进程离线时每 3 秒轮询进程内 USB HID / BLE 发现，并在 OTA 活动期或用户交互写入 1.5 秒退避窗口内自动让路。

#[cfg(desktop)]
use std::sync::Arc;
#[cfg(desktop)]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(desktop)]
use mm3a_core::session::should_backoff_background_poll;
#[cfg(desktop)]
use mm3a_daemon::{DaemonRpcBackend, EventTopic};

#[cfg(all(unix, desktop, test))]
const DAEMON_RECONNECT_INITIAL_MS: u64 = 1_000;
#[cfg(all(unix, desktop, test))]
const DAEMON_RECONNECT_MAX_MS: u64 = 10_000;
#[cfg(desktop)]
const DIRECT_DISCOVERY_POLL_INTERVAL_MS: u64 = 3_000;
#[cfg(desktop)]
const DIRECT_DISCOVERY_BLE_SCAN_EVERY_TICKS: u64 = 3;

/// 后台持久订阅 `mm3a-daemon` 热插拔与快照变更事件（失败指数退避重连，绝不阻塞宿主启动）。
#[cfg(all(unix, desktop, test))]
pub async fn run_daemon_event_loop<F, Fut>(
    daemon: DaemonRpcBackend,
    mut on_refresh: F,
    mut shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let mut backoff_ms = DAEMON_RECONNECT_INITIAL_MS;
    loop {
        if shutdown_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
            break;
        }
        match daemon.connect_client().await {
            Ok(mut client) => {
                backoff_ms = DAEMON_RECONNECT_INITIAL_MS;
                if client
                    .subscribe(&[
                        EventTopic::DeviceSnapshotUpdated,
                        EventTopic::DeviceConnectionChanged,
                    ])
                    .await
                    .is_ok()
                {
                    on_refresh().await;
                    loop {
                        let next_res = if let Some(rx) = shutdown_rx.as_mut() {
                            tokio::select! {
                                changed = rx.changed() => {
                                    if changed.is_err() || *rx.borrow() {
                                        return;
                                    }
                                    continue;
                                }
                                evt = client.next_event() => evt,
                            }
                        } else {
                            client.next_event().await
                        };
                        match next_res {
                            Ok(Some(evt))
                                if matches!(
                                    evt.topic,
                                    EventTopic::DeviceSnapshotUpdated
                                        | EventTopic::DeviceConnectionChanged
                                ) =>
                            {
                                on_refresh().await;
                            }
                            Ok(Some(_)) => {}
                            Ok(None) | Err(_) => break,
                        }
                    }
                    // 守护进程断开或重启时立刻刷新，促使已连接状态自动回退为 Fail-Closed 离线态。
                    on_refresh().await;
                }
            }
            Err(_) => {
                on_refresh().await;
            }
        }

        let wait = std::time::Duration::from_millis(backoff_ms);
        backoff_ms = backoff_ms.saturating_mul(2).min(DAEMON_RECONNECT_MAX_MS);
        if let Some(rx) = shutdown_rx.as_mut() {
            tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() || *rx.borrow() {
                        break;
                    }
                }
                () = tokio::time::sleep(wait) => {}
            }
        } else {
            tokio::time::sleep(wait).await;
        }
    }
}

/// 宿主后台连接管理循环（`mm3a-daemon` 优先订阅 + 进程内原生 USB HID/BLE 自动发现与 3 秒热插拔轮询）。
///
/// - `daemon_reachable`：由本循环实时更新，使热路径控制写入可直接读原子缓存而免去串行 `ping().await`；
/// - 首次探测优先连接运行中的 `mm3a-daemon`；不可达时立刻执行一次无 BLE 阻塞的快速 USB HID 探测（< 1 s 内点亮真机），
///   若仍未连接再补做一次 BLE 扫描；
/// - 守护进程离线期间每 3 秒（跳过 OTA 活动期与用户写入 1.5 秒退避窗口）轮询 USB HID 与周期性 BLE 热插拔，状态变化时由回调广播快照。
#[cfg(desktop)]
pub async fn run_host_connection_loop<F, Fut, G>(
    daemon: DaemonRpcBackend,
    daemon_reachable: Option<Arc<AtomicBool>>,
    is_ota_active: G,
    mut on_refresh: F,
    mut shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    G: Fn() -> bool,
    F: FnMut(bool) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let poll_interval = std::time::Duration::from_millis(DIRECT_DISCOVERY_POLL_INTERVAL_MS);
    let mut first_offline_probe = true;
    let mut offline_tick: u64 = 0;

    let set_reachable = |val: bool| {
        if let Some(flag) = &daemon_reachable {
            flag.store(val, Ordering::Release);
        }
    };

    loop {
        if shutdown_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
            break;
        }
        if let Ok(mut client) = daemon.connect_client().await {
            set_reachable(true);
            first_offline_probe = false;
            offline_tick = 0;
            if client
                .subscribe(&[
                    EventTopic::DeviceSnapshotUpdated,
                    EventTopic::DeviceConnectionChanged,
                ])
                .await
                .is_ok()
            {
                if !is_ota_active() {
                    let _ = on_refresh(false).await;
                }
                loop {
                    let next_res = if let Some(rx) = shutdown_rx.as_mut() {
                        tokio::select! {
                            changed = rx.changed() => {
                                if changed.is_err() || *rx.borrow() {
                                    return;
                                }
                                continue;
                            }
                            evt = client.next_event() => evt,
                        }
                    } else {
                        client.next_event().await
                    };
                    match next_res {
                        Ok(Some(evt))
                            if matches!(
                                evt.topic,
                                EventTopic::DeviceSnapshotUpdated
                                    | EventTopic::DeviceConnectionChanged
                            ) =>
                        {
                            if !is_ota_active() {
                                let _ = on_refresh(false).await;
                            }
                        }
                        Ok(Some(_)) => {}
                        Ok(None) | Err(_) => break,
                    }
                }
                set_reachable(false);
                if !is_ota_active() {
                    let _ = on_refresh(false).await;
                }
            } else {
                set_reachable(false);
            }
        } else {
            set_reachable(false);
            if !is_ota_active() {
                if first_offline_probe {
                    first_offline_probe = false;
                    let connected = on_refresh(false).await;
                    if !connected && !is_ota_active() {
                        let _ = on_refresh(true).await;
                    }
                } else if !should_backoff_background_poll() {
                    // 仅当最近 1.5 秒无用户高频交互写入时才执行 3 秒轮询，避免与滑块拖拽争抢单拥有者锁。
                    offline_tick = offline_tick.wrapping_add(1);
                    let allow_ble_scan =
                        offline_tick.is_multiple_of(DIRECT_DISCOVERY_BLE_SCAN_EVERY_TICKS);
                    let _ = on_refresh(allow_ble_scan).await;
                }
            }
        }

        if let Some(rx) = shutdown_rx.as_mut() {
            tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() || *rx.borrow() {
                        break;
                    }
                }
                () = tokio::time::sleep(poll_interval) => {}
            }
        } else {
            tokio::time::sleep(poll_interval).await;
        }
    }
}
