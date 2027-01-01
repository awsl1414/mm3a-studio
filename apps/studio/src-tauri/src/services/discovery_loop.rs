//! 后台连接监控与设备发现循环：
//! 优先订阅运行中的 `mm3a-daemon` 事件流并实时维护 `daemon_reachable` 原子缓存；
//! 守护进程离线时每 3 秒轮询进程内 USB HID / BLE 发现，并在 OTA 活动期或用户交互写入 1.5 秒退避窗口内自动让路。

#[cfg(desktop)]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(desktop)]
use std::sync::{Arc, OnceLock};
#[cfg(desktop)]
use std::time::{Duration, Instant};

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
/// 切源物理交接空窗内的快速重挂轮询间隔（ms）。
#[cfg(desktop)]
const HANDOFF_REATTACH_POLL_INTERVAL_MS: u64 = 300;
/// 宽限期到期后唤醒执行 Fail-Closed 最终核验的额外余量（ms）。
#[cfg(desktop)]
const HANDOFF_EXPIRY_WAKE_PADDING_MS: u64 = 15;

/// 切源交接快速重挂与主动 BLE 补链唤醒信号（无锁单调时钟 + `Notify`，零跨测试污染）。
#[cfg(desktop)]
pub(crate) struct HandoffSignal {
    origin: Instant,
    reattach_until_ms: AtomicU64,
    expiry_check_pending: AtomicBool,
    proactive_ble_due_ms: AtomicU64,
    wake: tokio::sync::Notify,
}

#[cfg(desktop)]
impl HandoffSignal {
    pub(crate) fn new() -> Self {
        Self {
            origin: Instant::now(),
            reattach_until_ms: AtomicU64::new(0),
            expiry_check_pending: AtomicBool::new(false),
            proactive_ble_due_ms: AtomicU64::new(0),
            wake: tokio::sync::Notify::new(),
        }
    }

    #[inline]
    fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    pub(crate) fn request_reattach(&self, grace_remaining_ms: u64) {
        if grace_remaining_ms == 0 {
            return;
        }
        let deadline = self.now_ms().saturating_add(grace_remaining_ms).max(1);
        self.reattach_until_ms.fetch_max(deadline, Ordering::AcqRel);
        self.expiry_check_pending.store(true, Ordering::Release);
        self.wake.notify_one();
    }

    pub(crate) fn clear_reattach(&self) {
        self.reattach_until_ms.store(0, Ordering::Release);
        self.expiry_check_pending.store(false, Ordering::Release);
    }

    pub(crate) fn schedule_proactive_ble_after(&self, delay_ms: u64) {
        let due = self.now_ms().saturating_add(delay_ms).max(1);
        let mut current = self.proactive_ble_due_ms.load(Ordering::Acquire);
        loop {
            if current > 0 && current <= due {
                break;
            }
            match self.proactive_ble_due_ms.compare_exchange_weak(
                current,
                due,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
        self.wake.notify_one();
    }

    pub(crate) fn clear_proactive_ble(&self) {
        self.proactive_ble_due_ms.store(0, Ordering::Release);
    }

    pub(crate) fn is_reattach_active(&self) -> bool {
        let until = self.reattach_until_ms.load(Ordering::Acquire);
        until > 0 && self.now_ms() < until
    }

    pub(crate) fn take_expiry_check_due(&self) -> bool {
        let until = self.reattach_until_ms.load(Ordering::Acquire);
        if (until == 0 || self.now_ms() >= until)
            && self.expiry_check_pending.swap(false, Ordering::AcqRel)
        {
            self.reattach_until_ms.store(0, Ordering::Release);
            true
        } else {
            false
        }
    }

    pub(crate) fn take_due_proactive_ble_scan(&self) -> bool {
        let due = self.proactive_ble_due_ms.load(Ordering::Acquire);
        if due > 0 && self.now_ms() >= due {
            self.proactive_ble_due_ms
                .compare_exchange(due, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        } else {
            false
        }
    }

    pub(crate) fn next_wake_delay(&self, poll_interval: Duration) -> Option<Duration> {
        let now = self.now_ms();
        let mut earliest_ms: Option<u64> = None;

        let until = self.reattach_until_ms.load(Ordering::Acquire);
        if until > now {
            let to_expiry = until
                .saturating_sub(now)
                .saturating_add(HANDOFF_EXPIRY_WAKE_PADDING_MS);
            let poll_ms = u64::try_from(poll_interval.as_millis())
                .unwrap_or(HANDOFF_REATTACH_POLL_INTERVAL_MS);
            earliest_ms = Some(poll_ms.min(to_expiry).max(1));
        } else if self.expiry_check_pending.load(Ordering::Acquire) {
            earliest_ms = Some(0);
        }

        let ble_due = self.proactive_ble_due_ms.load(Ordering::Acquire);
        if ble_due > 0 {
            let wait = ble_due.saturating_sub(now);
            earliest_ms = Some(earliest_ms.map_or(wait, |cur| cur.min(wait)));
        }

        earliest_ms.map(Duration::from_millis)
    }

    pub(crate) fn notified(&self) -> tokio::sync::futures::Notified<'_> {
        self.wake.notified()
    }
}

#[cfg(desktop)]
fn global_handoff_signal() -> &'static HandoffSignal {
    static SIGNAL: OnceLock<HandoffSignal> = OnceLock::new();
    SIGNAL.get_or_init(HandoffSignal::new)
}

/// 通知后台连接循环进入 300 ms 切源物理交接快速重挂模式（桌面端生效，移动端为空操作）。
pub(crate) fn request_input_switch_handoff_reattach(grace_remaining_ms: u64) {
    #[cfg(desktop)]
    global_handoff_signal().request_reattach(grace_remaining_ms);
    #[cfg(not(desktop))]
    let _ = grace_remaining_ms;
}

/// 传输通道重新挂载或离线收敛后停止 300 ms 快速重挂轮询。
pub(crate) fn clear_input_switch_handoff_reattach() {
    #[cfg(desktop)]
    global_handoff_signal().clear_reattach();
}

/// 桌面无 BLE 下切离 USB 后预约一次定向短时 BLE 发现扫描（~600 ms 后触发）。
pub(crate) fn schedule_proactive_ble_discovery_after(delay_ms: u64) {
    #[cfg(desktop)]
    global_handoff_signal().schedule_proactive_ble_after(delay_ms);
    #[cfg(not(desktop))]
    let _ = delay_ms;
}

/// BLE 已成功挂载后取消尚未触发的主动补扫预约。
pub(crate) fn clear_proactive_ble_discovery() {
    #[cfg(desktop)]
    global_handoff_signal().clear_proactive_ble();
}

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
    run_host_connection_loop_with_handoff(
        daemon,
        daemon_reachable,
        is_ota_active,
        on_refresh,
        should_backoff_background_poll,
        mm3a_daemon::discovery::pending_usb_attach_settle_wait,
        Duration::from_millis(DIRECT_DISCOVERY_POLL_INTERVAL_MS),
        global_handoff_signal(),
        Duration::from_millis(HANDOFF_REATTACH_POLL_INTERVAL_MS),
        shutdown_rx,
    )
    .await;
}

#[cfg(all(desktop, test))]
#[allow(clippy::too_many_arguments)]
async fn run_host_connection_loop_with_settle_probe<F, Fut, G, B, P>(
    daemon: DaemonRpcBackend,
    daemon_reachable: Option<Arc<AtomicBool>>,
    is_ota_active: G,
    on_refresh: F,
    should_backoff: B,
    pending_settle: P,
    default_poll_interval: Duration,
    shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    G: Fn() -> bool,
    F: FnMut(bool) -> Fut,
    Fut: std::future::Future<Output = bool>,
    B: Fn() -> bool,
    P: Fn() -> Option<Duration>,
{
    let isolated_handoff = HandoffSignal::new();
    run_host_connection_loop_with_handoff(
        daemon,
        daemon_reachable,
        is_ota_active,
        on_refresh,
        should_backoff,
        pending_settle,
        default_poll_interval,
        &isolated_handoff,
        Duration::from_millis(HANDOFF_REATTACH_POLL_INTERVAL_MS),
        shutdown_rx,
    )
    .await;
}

#[cfg(desktop)]
enum DaemonWaitOutcome<E> {
    Shutdown,
    HandoffTick,
    Event(E),
}

/// 守护进程在线期间的事件订阅会话：返回 `true` 表示收到关闭信号需终止外层循环，`false` 表示连接断开。
#[cfg(desktop)]
async fn run_daemon_event_session<F, Fut, G>(
    client: &mut mm3a_daemon::DaemonClient,
    is_ota_active: &G,
    on_refresh: &mut F,
    handoff_signal: &HandoffSignal,
    handoff_poll_interval: Duration,
    mut shutdown_rx: Option<&mut tokio::sync::watch::Receiver<bool>>,
) -> bool
where
    G: Fn() -> bool,
    F: FnMut(bool) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    if !is_ota_active() {
        let _ = on_refresh(false).await;
    }
    loop {
        let handoff_wait = handoff_signal.next_wake_delay(handoff_poll_interval);
        let wake_fut = handoff_signal.notified();
        let outcome = match (shutdown_rx.as_deref_mut(), handoff_wait) {
            (Some(rx), Some(wait)) => tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() || *rx.borrow() {
                        DaemonWaitOutcome::Shutdown
                    } else {
                        continue;
                    }
                }
                () = wake_fut => DaemonWaitOutcome::HandoffTick,
                () = tokio::time::sleep(wait) => DaemonWaitOutcome::HandoffTick,
                evt = client.next_event() => DaemonWaitOutcome::Event(evt),
            },
            (Some(rx), None) => tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() || *rx.borrow() {
                        DaemonWaitOutcome::Shutdown
                    } else {
                        continue;
                    }
                }
                () = wake_fut => DaemonWaitOutcome::HandoffTick,
                evt = client.next_event() => DaemonWaitOutcome::Event(evt),
            },
            (None, Some(wait)) => tokio::select! {
                () = wake_fut => DaemonWaitOutcome::HandoffTick,
                () = tokio::time::sleep(wait) => DaemonWaitOutcome::HandoffTick,
                evt = client.next_event() => DaemonWaitOutcome::Event(evt),
            },
            (None, None) => tokio::select! {
                () = wake_fut => DaemonWaitOutcome::HandoffTick,
                evt = client.next_event() => DaemonWaitOutcome::Event(evt),
            },
        };
        match outcome {
            DaemonWaitOutcome::Shutdown => return true,
            DaemonWaitOutcome::HandoffTick => {
                if !is_ota_active() && handoff_signal.take_expiry_check_due() {
                    let _ = on_refresh(false).await;
                }
            }
            DaemonWaitOutcome::Event(Ok(Some(evt)))
                if matches!(
                    evt.topic,
                    EventTopic::DeviceSnapshotUpdated | EventTopic::DeviceConnectionChanged
                ) =>
            {
                if !is_ota_active() {
                    let _ = on_refresh(false).await;
                }
            }
            DaemonWaitOutcome::Event(Ok(Some(_))) => {}
            DaemonWaitOutcome::Event(Ok(None) | Err(_)) => return false,
        }
    }
}

#[cfg(desktop)]
#[allow(clippy::too_many_arguments)]
async fn run_host_connection_loop_with_handoff<F, Fut, G, B, P>(
    daemon: DaemonRpcBackend,
    daemon_reachable: Option<Arc<AtomicBool>>,
    is_ota_active: G,
    mut on_refresh: F,
    should_backoff: B,
    pending_settle: P,
    default_poll_interval: Duration,
    handoff_signal: &HandoffSignal,
    handoff_poll_interval: Duration,
    mut shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    G: Fn() -> bool,
    F: FnMut(bool) -> Fut,
    Fut: std::future::Future<Output = bool>,
    B: Fn() -> bool,
    P: Fn() -> Option<Duration>,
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
                let should_stop = run_daemon_event_session(
                    &mut client,
                    &is_ota_active,
                    &mut on_refresh,
                    handoff_signal,
                    handoff_poll_interval,
                    shutdown_rx.as_mut(),
                )
                .await;
                if should_stop {
                    return;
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
                } else if handoff_signal.take_due_proactive_ble_scan() {
                    // 桌面无 BLE 切离 USB ~600 ms 后定向补扫 BLE，快速接管控制权。
                    let _ = on_refresh(true).await;
                } else if handoff_signal.is_reattach_active()
                    || handoff_signal.take_expiry_check_due()
                {
                    // 切源物理交接空窗期每 300 ms 快速探测重挂，到期后立刻执行 Fail-Closed 收敛。
                    let _ = on_refresh(false).await;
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
                if let Some(handoff_wait) = handoff_signal.next_wake_delay(handoff_poll_interval) {
                    next_sleep = next_sleep.min(handoff_wait);
                }
            }
        }

        let wake_fut = handoff_signal.notified();
        if let Some(rx) = shutdown_rx.as_mut() {
            tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() || *rx.borrow() {
                        break;
                    }
                }
                () = wake_fut => {}
                () = tokio::time::sleep(next_sleep) => {}
            }
        } else {
            tokio::select! {
                () = wake_fut => {}
                () = tokio::time::sleep(next_sleep) => {}
            }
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

    #[tokio::test]
    async fn host_connection_loop_handoff_reattach_and_proactive_ble_bypass_backoff() {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        let handoff = Arc::new(HandoffSignal::new());
        let non_ble_calls = Arc::new(AtomicUsize::new(0));
        let ble_calls = Arc::new(AtomicUsize::new(0));
        let non_ble_ref = Arc::clone(&non_ble_calls);
        let ble_ref = Arc::clone(&ble_calls);
        let shutdown_trigger = shutdown_tx.clone();
        let handoff_trigger = Arc::clone(&handoff);

        let missing_daemon = DaemonRpcBackend::new(
            std::path::PathBuf::from("/tmp/mm3a-nonexistent-w132b-handoff-test.sock"),
            "mm3a-studio-test",
        );

        let trigger_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            handoff_trigger.request_reattach(120);
            handoff_trigger.schedule_proactive_ble_after(35);
        });

        let started = Instant::now();
        run_host_connection_loop_with_handoff(
            missing_daemon,
            None,
            || false,
            move |allow_ble_scan| {
                if allow_ble_scan {
                    ble_ref.fetch_add(1, Ordering::AcqRel);
                } else {
                    non_ble_ref.fetch_add(1, Ordering::AcqRel);
                }
                if non_ble_ref.load(Ordering::Acquire) >= 3 && ble_ref.load(Ordering::Acquire) >= 1
                {
                    let _ = shutdown_trigger.send(true);
                }
                async move { true }
            },
            // 模拟用户控制退避窗激活：普通 3 s 轮询必须让路，但切源交接快速重挂与主动 BLE 补扫必须穿透唤醒。
            || true,
            || None,
            Duration::from_millis(3_000),
            &handoff,
            Duration::from_millis(25),
            Some(shutdown_rx),
        )
        .await;
        let _ = trigger_task.await;
        let elapsed = started.elapsed();

        assert!(
            non_ble_calls.load(Ordering::Acquire) >= 3,
            "切源交接宽限期内应按快速重挂间隔持续复查"
        );
        assert!(
            ble_calls.load(Ordering::Acquire) >= 1,
            "桌面无 BLE 切离 USB 后预约的主动 BLE 发现必须按时触发"
        );
        assert!(
            elapsed < Duration::from_millis(800),
            "快速交接重挂与主动 BLE 扫描绝不得卡在 3 s / 9 s 慢周期，实际耗时：{elapsed:?}"
        );
    }
}
