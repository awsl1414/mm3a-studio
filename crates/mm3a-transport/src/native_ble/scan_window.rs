//! 异步取消安全的 BLE 主动扫描窗口与事件驱动早退执行器。

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::time::Duration;

use futures_core::Stream;
use tokio::time::{Instant, sleep, sleep_until, timeout};

use super::io::duration_to_timeout_ms;
use crate::traits::TransportError;

/// 异步取消安全的扫描停止守卫：正常结束显式 `disarm()` + `stop_async()`；
/// 任何提前返回、错误、`tokio::select!` 取消或 Future Drop 均通过 `on_drop` 自动触发异步停扫。
pub(super) struct ScanStopGuard<F: FnOnce()> {
    on_drop: Option<F>,
}

impl<F: FnOnce()> ScanStopGuard<F> {
    pub(super) const fn new(on_drop: F) -> Self {
        Self {
            on_drop: Some(on_drop),
        }
    }

    pub(super) fn disarm(&mut self) {
        self.on_drop = None;
    }
}

impl<F: FnOnce()> Drop for ScanStopGuard<F> {
    fn drop(&mut self) {
        if let Some(cleanup) = self.on_drop.take() {
            cleanup();
        }
    }
}

/// 可测试的有限时长主动扫描窗口执行器：保证正常完成、启动超时或中途取消均触发停扫，绝不泄漏 1M PHY 主动扫描。
#[cfg(test)]
pub(super) async fn run_active_scan_window_with_guard<St, StF, Sp, SpF, D, E>(
    start_scan: St,
    start_timeout: Duration,
    scan_duration: Duration,
    stop_scan_async: Sp,
    on_drop_stop: D,
    map_start_err: impl FnOnce(E) -> TransportError,
) -> Result<(), TransportError>
where
    St: FnOnce() -> StF,
    StF: Future<Output = Result<(), E>>,
    Sp: FnOnce() -> SpF,
    SpF: Future<Output = ()>,
    D: FnOnce(),
{
    let mut guard = ScanStopGuard::new(on_drop_stop);
    match timeout(start_timeout, start_scan()).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            guard.disarm();
            return Err(map_start_err(err));
        }
        Err(_) => {
            guard.disarm();
            stop_scan_async().await;
            return Err(TransportError::Timeout {
                timeout_ms: duration_to_timeout_ms(start_timeout),
            });
        }
    }
    sleep(scan_duration).await;
    guard.disarm();
    stop_scan_async().await;
    Ok(())
}

/// 扫描事件判定结果：用于事件驱动早退循环。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScanEventSignal {
    Ignore,
    CandidateHit,
    AdapterPoweredOff,
}

/// 事件驱动早退主动扫描窗口执行器：
/// - 在 `start_scan` 之前已订阅事件流；
/// - 收到首个 `CandidateHit` 后仅等待 `coalesce_window`（`0` 则立刻退出）即早退并停扫；
/// - `scan_duration` 严格作为最大上限；所有正常/超时/取消路径均受 [`ScanStopGuard`] 保护。
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_event_driven_scan_window_with_guard<St, StF, Sp, SpF, D, E, Ev, Cl, ClF>(
    mut events_stream: Option<Pin<Box<dyn Stream<Item = Ev> + Send>>>,
    start_scan: St,
    start_timeout: Duration,
    scan_duration: Duration,
    coalesce_window: Duration,
    mut classify_event: Cl,
    stop_scan_async: Sp,
    on_drop_stop: D,
    map_start_err: impl FnOnce(E) -> TransportError,
) -> Result<bool, TransportError>
where
    St: FnOnce() -> StF,
    StF: Future<Output = Result<(), E>>,
    Sp: FnOnce() -> SpF,
    SpF: Future<Output = ()>,
    D: FnOnce(),
    Cl: FnMut(Ev) -> ClF,
    ClF: Future<Output = ScanEventSignal>,
{
    let mut guard = ScanStopGuard::new(on_drop_stop);
    match timeout(start_timeout, start_scan()).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            guard.disarm();
            return Err(map_start_err(err));
        }
        Err(_) => {
            guard.disarm();
            stop_scan_async().await;
            return Err(TransportError::Timeout {
                timeout_ms: duration_to_timeout_ms(start_timeout),
            });
        }
    }

    let mut early_hit = false;
    let deadline = Instant::now() + scan_duration;
    if let Some(stream) = events_stream.as_mut() {
        let mut early_exit_at: Option<Instant> = None;
        loop {
            let wake_at = early_exit_at.map_or(deadline, |early| early.min(deadline));
            tokio::select! {
                maybe_event = poll_fn(|cx| Stream::poll_next(stream.as_mut(), cx)) => {
                    let Some(event) = maybe_event else {
                        break;
                    };
                    match classify_event(event).await {
                        ScanEventSignal::Ignore => {}
                        ScanEventSignal::AdapterPoweredOff => {
                            break;
                        }
                        ScanEventSignal::CandidateHit => {
                            early_hit = true;
                            if coalesce_window.is_zero() {
                                break;
                            }
                            if early_exit_at.is_none() {
                                early_exit_at = Some((Instant::now() + coalesce_window).min(deadline));
                            }
                        }
                    }
                }
                () = sleep_until(wake_at) => {
                    break;
                }
            }
        }
    } else {
        sleep(scan_duration).await;
    }

    guard.disarm();
    stop_scan_async().await;
    Ok(early_hit)
}
