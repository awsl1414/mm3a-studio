//! 后台连接监控与设备发现循环：
//! 优先订阅运行中的 `mm3a-daemon` 事件流并实时维护 `daemon_reachable` 原子缓存；
//! 守护进程离线时按传输形态自适应轮询（USB HID 3 秒 / 纯 BLE 12 秒，全窗隐藏时暂停纯 BLE 轮询，
//! 断连主动 BLE 扫描采用 9s→18s→36s→60s 指数退避），并在 OTA 活动期或用户交互写入 1.5 秒退避窗口内自动让路。

#[cfg(desktop)]
use std::sync::Arc;
#[cfg(desktop)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(desktop)]
use std::time::Duration;

#[cfg(desktop)]
use mm3a_core::session::should_backoff_background_poll;
#[cfg(desktop)]
use mm3a_daemon::{DaemonRpcBackend, EventTopic};

#[cfg(desktop)]
pub use crate::services::discovery_signal::PollTransportState;
#[cfg(desktop)]
pub(crate) use crate::services::discovery_signal::{
    BleScanBackoff, DISCONNECTED_BLE_SCAN_BACKOFF_SECS, HANDOFF_REATTACH_POLL_INTERVAL_MS,
    HandoffSignal, global_handoff_signal, notify_foreground_resume,
    notify_window_visibility_changed,
};
pub(crate) use crate::services::discovery_signal::{
    clear_input_switch_handoff_reattach, clear_proactive_ble_discovery,
    request_input_switch_handoff_reattach, reset_disconnected_ble_scan_backoff,
    schedule_input_switch_expiry_check, schedule_proactive_ble_discovery_after,
};

#[cfg(all(unix, desktop, test))]
const DAEMON_RECONNECT_INITIAL_MS: u64 = 1_000;
#[cfg(all(unix, desktop, test))]
const DAEMON_RECONNECT_MAX_MS: u64 = 10_000;
/// USB HID 在线与断连 USB 热插拔探测的基础轮询间隔（ms）。
#[cfg(desktop)]
pub(crate) const DIRECT_DISCOVERY_POLL_INTERVAL_MS: u64 = 3_000;
/// 纯 BLE（无 USB HID）在线时的后台快照轮询间隔（ms），避免 3 秒高频 GATT 抢占蓝牙 A2DP 通道。
#[cfg(desktop)]
pub(crate) const PURE_BLE_DISCOVERY_POLL_INTERVAL_MS: u64 = 12_000;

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

/// 单次后台连接循环触发刷新的显式意图（避免在循环与快照刷新间重复探测 `daemon.ping()`）。
#[cfg(desktop)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostRefreshTrigger {
    pub allow_ble_scan: bool,
    pub bypass_usb_settle: bool,
    /// 本轮已确认 `mm3a-daemon` 不可达，跳过快照层冗余 `daemon.ping().await`。
    pub skip_daemon_probe: bool,
}

#[cfg(desktop)]
impl HostRefreshTrigger {
    pub const fn daemon_event() -> Self {
        Self {
            allow_ble_scan: false,
            bypass_usb_settle: false,
            skip_daemon_probe: false,
        }
    }

    pub const fn offline(allow_ble_scan: bool, bypass_usb_settle: bool) -> Self {
        Self {
            allow_ble_scan,
            bypass_usb_settle,
            skip_daemon_probe: true,
        }
    }
}

/// 宿主后台连接管理循环（`mm3a-daemon` 优先订阅 + 进程内自适应 USB/BLE 轮询与退避）。
///
/// - `daemon_reachable`：由本循环实时更新，使热路径控制写入可直接读原子缓存而免去串行 `ping().await`；
/// - USB HID 在线时保持 3 s 轮询；纯 BLE 在线时放宽至 12 s 且全窗隐藏时完全暂停（恢复前景立即补采）；
/// - 断连态主动 BLE 扫描采用 `9s -> 18s -> 36s -> 60s` 指数退避（冷启动/前景恢复/手动重试以 0 ms 立即触发）。
#[cfg(desktop)]
pub async fn run_host_connection_loop<F, Fut, G, V>(
    daemon: DaemonRpcBackend,
    daemon_reachable: Option<Arc<AtomicBool>>,
    is_ota_active: G,
    is_any_window_visible: V,
    on_refresh: F,
    shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    G: Fn() -> bool,
    V: Fn() -> bool,
    F: FnMut(HostRefreshTrigger) -> Fut,
    Fut: std::future::Future<Output = PollTransportState>,
{
    let schedule = HostPollSchedule {
        usb_poll_interval: Duration::from_millis(DIRECT_DISCOVERY_POLL_INTERVAL_MS),
        pure_ble_poll_interval: Duration::from_millis(PURE_BLE_DISCOVERY_POLL_INTERVAL_MS),
        handoff_poll_interval: Duration::from_millis(HANDOFF_REATTACH_POLL_INTERVAL_MS),
        ble_scan_backoff_schedule: DISCONNECTED_BLE_SCAN_BACKOFF_SECS.map(Duration::from_secs),
    };
    run_host_connection_loop_with_handoff(
        daemon,
        daemon_reachable,
        is_ota_active,
        is_any_window_visible,
        on_refresh,
        should_backoff_background_poll,
        mm3a_daemon::discovery::pending_usb_attach_settle_wait,
        schedule,
        global_handoff_signal(),
        shutdown_rx,
    )
    .await;
}

#[cfg(desktop)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct HostPollSchedule {
    pub(crate) usb_poll_interval: Duration,
    pub(crate) pure_ble_poll_interval: Duration,
    pub(crate) handoff_poll_interval: Duration,
    pub(crate) ble_scan_backoff_schedule: [Duration; 4],
}

#[cfg(desktop)]
struct OfflineLoopState {
    first_offline_probe: bool,
    last_transport: PollTransportState,
    ble_scan_backoff: BleScanBackoff,
}

#[cfg(desktop)]
impl OfflineLoopState {
    fn new(backoff_schedule: [Duration; 4]) -> Self {
        Self {
            first_offline_probe: true,
            last_transport: PollTransportState::Disconnected,
            ble_scan_backoff: BleScanBackoff::with_schedule(
                backoff_schedule,
                tokio::time::Instant::now(),
            ),
        }
    }

    fn record_transport_transition(&mut self, next: PollTransportState) {
        let usb_changed = (self.last_transport == PollTransportState::UsbHidActive)
            != (next == PollTransportState::UsbHidActive);
        if usb_changed || next != PollTransportState::Disconnected {
            self.ble_scan_backoff.reset(tokio::time::Instant::now());
        }
        self.last_transport = next;
    }
}

#[cfg(desktop)]
enum DaemonWaitOutcome<E> {
    Shutdown,
    HandoffTick,
    Event(E),
}

#[cfg(desktop)]
struct AbortTaskOnDrop(tokio::task::JoinHandle<()>);

#[cfg(desktop)]
impl Drop for AbortTaskOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// 守护进程在线期间的事件订阅会话：返回 `true` 表示收到关闭信号需终止外层循环，`false` 表示连接断开。
///
/// 通过独立子任务顺序读取 `DaemonClient::next_event()` 并经取消安全的 `mpsc::Receiver` 转发，
/// 彻底避免 `tokio::select!` 中途取消半帧 NDJSON 读取导致帧错位或假断连；
/// 同时在进入会话与每次 `HandoffTick` 无条件消费到期标志，杜绝 `Duration::ZERO` 忙等死循环。
#[cfg(desktop)]
pub(crate) async fn run_daemon_event_session<F, Fut, G, V>(
    mut client: mm3a_daemon::DaemonClient,
    is_ota_active: &G,
    is_any_window_visible: &V,
    on_refresh: &mut F,
    handoff_signal: &HandoffSignal,
    handoff_poll_interval: Duration,
    mut shutdown_rx: Option<&mut tokio::sync::watch::Receiver<bool>>,
) -> bool
where
    G: Fn() -> bool,
    V: Fn() -> bool,
    F: FnMut(HostRefreshTrigger) -> Fut,
    Fut: std::future::Future<Output = PollTransportState>,
{
    // 守护进程在线期间由守护进程独占原生 BLE 发现，清空进程内主动补扫预约防止到期 0 ms 忙旋。
    handoff_signal.clear_proactive_ble();
    let _ = handoff_signal.take_ble_scan_due_immediately();

    let (evt_tx, mut evt_rx) = tokio::sync::mpsc::channel(64);
    let _reader_guard = AbortTaskOnDrop(tokio::spawn(async move {
        loop {
            match client.next_event().await {
                Ok(Some(evt)) => {
                    if evt_tx.send(Ok(evt)).await.is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    let _ = evt_tx.send(Err(err)).await;
                    break;
                }
            }
        }
    }));

    let mut last_transport = if is_ota_active() {
        PollTransportState::Disconnected
    } else {
        on_refresh(HostRefreshTrigger::daemon_event()).await
    };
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
                evt = evt_rx.recv() => DaemonWaitOutcome::Event(evt),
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
                evt = evt_rx.recv() => DaemonWaitOutcome::Event(evt),
            },
            (None, Some(wait)) => tokio::select! {
                () = wake_fut => DaemonWaitOutcome::HandoffTick,
                () = tokio::time::sleep(wait) => DaemonWaitOutcome::HandoffTick,
                evt = evt_rx.recv() => DaemonWaitOutcome::Event(evt),
            },
            (None, None) => tokio::select! {
                () = wake_fut => DaemonWaitOutcome::HandoffTick,
                evt = evt_rx.recv() => DaemonWaitOutcome::Event(evt),
            },
        };
        match outcome {
            DaemonWaitOutcome::Shutdown => return true,
            DaemonWaitOutcome::HandoffTick => {
                // 必须在 OTA 门控判断前无条件消费全部到期信号，避免 OTA 期间 `next_wake_delay()` 恒返 0 ms 忙旋。
                let resumed = handoff_signal.take_foreground_resume();
                let _ = handoff_signal.take_ble_scan_backoff_reset();
                let _ = handoff_signal.take_ble_scan_due_immediately();
                let _ = handoff_signal.take_due_proactive_ble_scan();
                let expiry_due = handoff_signal.take_expiry_check_due();
                if !is_ota_active() && (resumed || expiry_due) {
                    last_transport = on_refresh(HostRefreshTrigger::daemon_event()).await;
                }
            }
            DaemonWaitOutcome::Event(Some(Ok(evt)))
                if matches!(
                    evt.topic,
                    EventTopic::DeviceSnapshotUpdated | EventTopic::DeviceConnectionChanged
                ) =>
            {
                let paused_hidden_ble = last_transport == PollTransportState::PureBleOnly
                    && !is_any_window_visible()
                    && evt.topic == EventTopic::DeviceSnapshotUpdated;
                if !is_ota_active() && !paused_hidden_ble {
                    last_transport = on_refresh(HostRefreshTrigger::daemon_event()).await;
                }
            }
            DaemonWaitOutcome::Event(Some(Ok(_))) => {}
            DaemonWaitOutcome::Event(None | Some(Err(_))) => return false,
        }
    }
}

/// 执行一轮进程内离线发现/轮询：返回 `None` 表示当前处于纯 BLE 全窗隐藏暂停态（仅等唤醒/退出）。
#[cfg(desktop)]
#[allow(clippy::too_many_arguments)]
async fn run_offline_discovery_tick<F, Fut, G, V, B, P>(
    state: &mut OfflineLoopState,
    is_ota_active: &G,
    is_any_window_visible: &V,
    on_refresh: &mut F,
    should_backoff: &B,
    pending_settle: &P,
    schedule: HostPollSchedule,
    handoff_signal: &HandoffSignal,
) -> Option<Duration>
where
    G: Fn() -> bool,
    V: Fn() -> bool,
    F: FnMut(HostRefreshTrigger) -> Fut,
    Fut: std::future::Future<Output = PollTransportState>,
    B: Fn() -> bool,
    P: Fn() -> Option<Duration>,
{
    if is_ota_active() {
        return Some(schedule.usb_poll_interval);
    }

    let now = tokio::time::Instant::now();
    if handoff_signal.take_ble_scan_backoff_reset() {
        state.ble_scan_backoff.reset(now);
    }
    let foreground_resumed = handoff_signal.take_foreground_resume();
    let ble_scan_due_immediately = handoff_signal.take_ble_scan_due_immediately();
    let window_visible = is_any_window_visible();

    if state.first_offline_probe {
        // 冷启动首轮探测：立即可跳过 USB 热插拔避让（已插设备 0 ms 挂载）；
        // 若窗口尚隐藏则先试快速 USB，不永久消耗 `first_offline_probe`，待窗口可见后再跑立即 BLE 回退。
        let first_transport = on_refresh(HostRefreshTrigger::offline(false, true)).await;
        state.record_transport_transition(first_transport);
        if first_transport != PollTransportState::Disconnected {
            state.first_offline_probe = false;
        } else if window_visible {
            state.first_offline_probe = false;
            if !is_ota_active() && pending_settle().is_none() {
                let after_ble = on_refresh(HostRefreshTrigger::offline(true, true)).await;
                state.record_transport_transition(after_ble);
                state.ble_scan_backoff.reset(tokio::time::Instant::now());
            }
        }
    } else if handoff_signal.take_due_proactive_ble_scan() {
        // 桌面无 BLE 切离 USB ~600 ms 后定向补扫 BLE，快速接管控制权并重置退避。
        state.ble_scan_backoff.reset(now);
        let next = on_refresh(HostRefreshTrigger::offline(true, true)).await;
        state.record_transport_transition(next);
    } else if handoff_signal.is_reattach_active() || handoff_signal.take_expiry_check_due() {
        // 切源物理交接空窗期每 300 ms 快速探测重挂，到期后立刻执行 Fail-Closed 收敛。
        let next = on_refresh(HostRefreshTrigger::offline(false, false)).await;
        state.record_transport_transition(next);
    } else if foreground_resumed || ble_scan_due_immediately {
        // 窗口从隐藏/冷启动恢复到前台，或手动重试要求立即扫描：
        // 若当前处于离线态，以 0 ms 立即执行 USB+BLE 发现（绝不把退避推迟到 +9 s），扫描完成后再重置退避。
        let immediate_ble = state.last_transport == PollTransportState::Disconnected
            && window_visible
            && (ble_scan_due_immediately || foreground_resumed);
        let next = on_refresh(HostRefreshTrigger::offline(immediate_ble, immediate_ble)).await;
        state.record_transport_transition(next);
        state.ble_scan_backoff.reset(tokio::time::Instant::now());
    } else if state.last_transport == PollTransportState::PureBleOnly && !window_visible {
        // 纯 BLE 模式下所有 Studio 窗口已隐藏/最小化：完全暂停后台轮询，零 GATT 流量。
        if !handoff_signal.has_pending_wake_work() {
            return None;
        }
    } else if !should_backoff() {
        // 仅当断连、有可见窗口且到达指数退避期限时允许主动 BLE 扫描；USB/纯 BLE 在线永不扫。
        let allow_ble_scan = state.last_transport == PollTransportState::Disconnected
            && window_visible
            && state.ble_scan_backoff.take_due(now);
        let next = on_refresh(HostRefreshTrigger::offline(allow_ble_scan, false)).await;
        state.record_transport_transition(next);
    }

    let visible_after = is_any_window_visible();
    if state.last_transport == PollTransportState::PureBleOnly
        && !visible_after
        && !handoff_signal.has_pending_wake_work()
    {
        return None;
    }

    let base_interval = match state.last_transport {
        PollTransportState::PureBleOnly => schedule.pure_ble_poll_interval,
        PollTransportState::UsbHidActive | PollTransportState::Disconnected => {
            schedule.usb_poll_interval
        }
    };
    let mut next_sleep = mm3a_daemon::discovery::compute_next_discovery_poll_interval(
        base_interval,
        pending_settle(),
    );
    if state.last_transport == PollTransportState::Disconnected && visible_after {
        let to_ble_scan = state
            .ble_scan_backoff
            .time_until_due(tokio::time::Instant::now());
        if !to_ble_scan.is_zero() {
            next_sleep = next_sleep.min(to_ble_scan);
        }
    }
    if let Some(handoff_wait) = handoff_signal.next_wake_delay(schedule.handoff_poll_interval) {
        next_sleep = next_sleep.min(handoff_wait);
    }
    Some(next_sleep)
}

#[cfg(desktop)]
async fn wait_for_next_tick(
    next_sleep: Option<Duration>,
    handoff_signal: &HandoffSignal,
    shutdown_rx: Option<&mut tokio::sync::watch::Receiver<bool>>,
) -> bool {
    let wake_fut = handoff_signal.notified();
    match (shutdown_rx, next_sleep) {
        (Some(rx), Some(wait)) => tokio::select! {
            changed = rx.changed() => changed.is_err() || *rx.borrow(),
            () = wake_fut => false,
            () = tokio::time::sleep(wait) => false,
        },
        (Some(rx), None) => tokio::select! {
            changed = rx.changed() => changed.is_err() || *rx.borrow(),
            () = wake_fut => false,
        },
        (None, Some(wait)) => {
            tokio::select! {
                () = wake_fut => {}
                () = tokio::time::sleep(wait) => {}
            }
            false
        }
        (None, None) => {
            wake_fut.await;
            false
        }
    }
}

#[cfg(desktop)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_host_connection_loop_with_handoff<F, Fut, G, V, B, P>(
    daemon: DaemonRpcBackend,
    daemon_reachable: Option<Arc<AtomicBool>>,
    is_ota_active: G,
    is_any_window_visible: V,
    mut on_refresh: F,
    should_backoff: B,
    pending_settle: P,
    schedule: HostPollSchedule,
    handoff_signal: &HandoffSignal,
    mut shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    G: Fn() -> bool,
    V: Fn() -> bool,
    F: FnMut(HostRefreshTrigger) -> Fut,
    Fut: std::future::Future<Output = PollTransportState>,
    B: Fn() -> bool,
    P: Fn() -> Option<Duration>,
{
    let mut offline = OfflineLoopState::new(schedule.ble_scan_backoff_schedule);

    let set_reachable = |val: bool| {
        if let Some(flag) = &daemon_reachable {
            flag.store(val, Ordering::Release);
        }
    };

    loop {
        if shutdown_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
            break;
        }
        let next_sleep = if let Ok(mut client) = daemon.connect_client().await {
            set_reachable(true);
            offline.first_offline_probe = false;
            offline.ble_scan_backoff.reset(tokio::time::Instant::now());
            if client
                .subscribe(&[
                    EventTopic::DeviceSnapshotUpdated,
                    EventTopic::DeviceConnectionChanged,
                ])
                .await
                .is_ok()
            {
                let should_stop = run_daemon_event_session(
                    client,
                    &is_ota_active,
                    &is_any_window_visible,
                    &mut on_refresh,
                    handoff_signal,
                    schedule.handoff_poll_interval,
                    shutdown_rx.as_mut(),
                )
                .await;
                if should_stop {
                    return;
                }
                set_reachable(false);
                if !is_ota_active() {
                    let next = on_refresh(HostRefreshTrigger::offline(false, false)).await;
                    offline.record_transport_transition(next);
                }
            } else {
                set_reachable(false);
            }
            Some(schedule.usb_poll_interval)
        } else {
            set_reachable(false);
            run_offline_discovery_tick(
                &mut offline,
                &is_ota_active,
                &is_any_window_visible,
                &mut on_refresh,
                &should_backoff,
                &pending_settle,
                schedule,
                handoff_signal,
            )
            .await
        };

        if wait_for_next_tick(next_sleep, handoff_signal, shutdown_rx.as_mut()).await {
            break;
        }
    }
}

#[cfg(all(desktop, test))]
#[path = "discovery_loop_tests.rs"]
mod tests;
