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
///   若新插 USB 正处于 `800 ms` 建流避让窗口则缩短唤醒间隔并暂缓 BLE 扫描；否则再补做一次 BLE 扫描；
/// - 守护进程离线期间每 3 秒（跳过 OTA 活动期与用户写入 1.5 秒退避窗口）轮询 USB HID 与周期性 BLE 热插拔，状态变化时由回调广播快照。
#[cfg(desktop)]
pub async fn run_host_connection_loop<F, Fut, G>(
    daemon: DaemonRpcBackend,
    daemon_reachable: Option<Arc<AtomicBool>>,
    is_ota_active: G,
    on_refresh: F,
    shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    G: Fn() -> bool,
    F: FnMut(bool) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    run_host_connection_loop_with_settle_probe(
        daemon,
        daemon_reachable,
        is_ota_active,
        on_refresh,
        should_backoff_background_poll,
        mm3a_daemon::discovery::pending_usb_attach_settle_wait,
        std::time::Duration::from_millis(DIRECT_DISCOVERY_POLL_INTERVAL_MS),
        shutdown_rx,
    )
    .await;
}

#[cfg(desktop)]
#[allow(clippy::too_many_arguments)]
async fn run_host_connection_loop_with_settle_probe<F, Fut, G, B, P>(
    daemon: DaemonRpcBackend,
    daemon_reachable: Option<Arc<AtomicBool>>,
    is_ota_active: G,
    mut on_refresh: F,
    should_backoff: B,
    pending_settle: P,
    default_poll_interval: std::time::Duration,
    mut shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    G: Fn() -> bool,
    F: FnMut(bool) -> Fut,
    Fut: std::future::Future<Output = bool>,
    B: Fn() -> bool,
    P: Fn() -> Option<std::time::Duration>,
{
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
        let mut next_sleep = default_poll_interval;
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
                    if !connected && !is_ota_active() && pending_settle().is_none() {
                        let _ = on_refresh(true).await;
                    }
                } else if !should_backoff() {
                    // 仅当最近 1.5 秒无用户高频交互写入时才执行 3 秒轮询，避免与滑块拖拽争抢单拥有者锁。
                    offline_tick = offline_tick.wrapping_add(1);
                    let allow_ble_scan =
                        offline_tick.is_multiple_of(DIRECT_DISCOVERY_BLE_SCAN_EVERY_TICKS);
                    let _ = on_refresh(allow_ble_scan).await;
                }
                next_sleep = mm3a_daemon::discovery::compute_next_discovery_poll_interval(
                    default_poll_interval,
                    pending_settle(),
                );
            }
        }

        if let Some(rx) = shutdown_rx.as_mut() {
            tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() || *rx.borrow() {
                        break;
                    }
                }
                () = tokio::time::sleep(next_sleep) => {}
            }
        } else {
            tokio::time::sleep(next_sleep).await;
        }
    }
}

#[cfg(all(desktop, test))]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    use super::*;

    #[tokio::test]
    async fn host_connection_loop_shortens_sleep_and_skips_initial_ble_while_usb_settling() {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let ble_calls = Arc::new(AtomicUsize::new(0));
        let settle_checks = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let ble_ref = Arc::clone(&ble_calls);
        let settle_ref = Arc::clone(&settle_checks);
        let shutdown_trigger = shutdown_tx.clone();

        // 指向不可能存在的端点以稳定走离线发现分支。
        let missing_daemon = DaemonRpcBackend::new(
            std::path::PathBuf::from("/tmp/mm3a-nonexistent-w125b-discovery-test.sock"),
            "mm3a-studio-test",
        );

        let started = Instant::now();
        run_host_connection_loop_with_settle_probe(
            missing_daemon,
            None,
            || false,
            move |allow_ble_scan| {
                if allow_ble_scan {
                    ble_ref.fetch_add(1, Ordering::AcqRel);
                }
                let n = calls_ref.fetch_add(1, Ordering::AcqRel) + 1;
                if n >= 2 {
                    let _ = shutdown_trigger.send(true);
                }
                async move { false }
            },
            || false,
            move || {
                let idx = settle_ref.fetch_add(1, Ordering::AcqRel);
                if idx < 2 {
                    Some(Duration::from_millis(25))
                } else {
                    None
                }
            },
            Duration::from_millis(3_000),
            Some(shutdown_rx),
        )
        .await;
        let elapsed = started.elapsed();

        assert_eq!(
            ble_calls.load(Ordering::Acquire),
            0,
            "首轮探测发现 USB 处于避让窗口时不得立即抢跑 BLE 扫描"
        );
        assert!(calls.load(Ordering::Acquire) >= 2);
        assert!(
            elapsed < Duration::from_millis(500),
            "后台轮询必须按避让剩余时间短唤醒（远小于 3,000 ms），实际耗时：{elapsed:?}"
        );
    }
}
