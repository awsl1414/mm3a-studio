//! BLE 读写超时控制、`CoreBluetooth` 写卡顿自恢复与异步通知队列转发。

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use btleplug::api::ValueNotification;
use btleplug::platform::Peripheral;
use futures_core::Stream;
use mm3a_protocol::constants::{GAIA_TX_CHAR_UUID, OTA_TX_CHAR_UUID};
use tokio::sync::{Mutex as AsyncMutex, mpsc};
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior, interval_at, timeout};

use super::gatt::{PeripheralLiveness, probe_peripheral_liveness};
use crate::traits::TransportError;

/// 单个 BLE 通知转发队列的有界容量（防止慢消费导致无界内存增长）。
pub(super) const BLE_NOTIFICATION_QUEUE_CAPACITY: usize = 256;
/// 通知泵周期性复核本地 OS 连接态的间隔（零射频，仅读取本地 `CBPeripheral.state`/BlueZ/WinRT 内存状态）。
pub(super) const BLE_LINK_LIVENESS_POLL_INTERVAL: Duration = Duration::from_secs(5);
/// 本地 OS 连接态查询允许连续瞬时失败的最大次数，达到后驱逐僵尸句柄。
pub(super) const BLE_LINK_LIVENESS_MAX_TRANSIENT_FAILURES: u8 = 2;
/// BLE `FF15` OTA 写入单次调用硬超时上限（防止 `CoreBluetooth` 丢回调导致永久死等并锁死控制器互斥锁）。
pub const BLE_WRITE_OTA_TIMEOUT: Duration = Duration::from_secs(10);
/// macOS `CoreBluetooth` 下单次 `WriteWithoutResponse` 卡顿恢复窗口：
/// `btleplug` 0.13 在 `canSendWriteWithoutResponse()` 与 `peripheralIsReadyToSendWriteWithoutResponse:`
/// 跨线程竞态丢失唤醒时会滞留队列；超时丢弃旧 Future（自动标为 abandoned 不重复发包）后重入写队列即可重新排空。
#[cfg(any(target_os = "macos", test))]
pub const BLE_WRITE_OTA_STALL_RETRY_TIMEOUT: Duration = Duration::from_millis(1_000);
/// BLE `1101` GAIA 写入硬超时上限。
pub const BLE_WRITE_GAIA_TIMEOUT: Duration = Duration::from_secs(5);

#[inline]
pub(super) fn duration_to_timeout_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub(super) async fn await_ble_is_connected_with_timeout<F, E>(fut: F, limit: Duration) -> bool
where
    F: Future<Output = Result<bool, E>>,
{
    matches!(timeout(limit, fut).await, Ok(Ok(true)))
}

pub(super) async fn await_ble_write_with_timeout<F, E>(
    fut: F,
    limit: Duration,
    map_err: impl FnOnce(&E) -> TransportError,
) -> Result<(), TransportError>
where
    F: Future<Output = Result<(), E>>,
{
    match timeout(limit, fut).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(map_err(&err)),
        Err(_) => Err(TransportError::Timeout {
            timeout_ms: duration_to_timeout_ms(limit),
        }),
    }
}

pub(super) async fn await_ble_ota_write_with_recovery<W, WF, E, C, CF>(
    total_timeout: Duration,
    stall_retry_timeout: Option<Duration>,
    mut write_once: W,
    mut is_connected: C,
    map_err: impl Fn(&E) -> TransportError,
) -> Result<(), TransportError>
where
    W: FnMut() -> WF,
    WF: Future<Output = Result<(), E>>,
    C: FnMut() -> CF,
    CF: Future<Output = bool>,
{
    let deadline = Instant::now() + total_timeout;
    let total_ms = duration_to_timeout_ms(total_timeout);

    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(TransportError::Timeout {
                timeout_ms: total_ms,
            });
        }
        let attempt_limit = stall_retry_timeout
            .filter(|limit| !limit.is_zero())
            .map_or(remaining, |limit| remaining.min(limit));

        match timeout(attempt_limit, write_once()).await {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(err)) => {
                let mapped = map_err(&err);
                if matches!(mapped, TransportError::Disconnected) || !is_connected().await {
                    return Err(TransportError::Disconnected);
                }
                return Err(mapped);
            }
            Err(_) => {
                if stall_retry_timeout.is_none() || Instant::now() >= deadline {
                    return Err(TransportError::Timeout {
                        timeout_ms: total_ms,
                    });
                }
                if !is_connected().await {
                    return Err(TransportError::Disconnected);
                }
            }
        }
    }
}

pub(super) async fn read_from_queue(
    queue: &AsyncMutex<mpsc::Receiver<Vec<u8>>>,
    connected: &AtomicBool,
    timeout_ms: u64,
) -> Result<Option<Vec<u8>>, TransportError> {
    let mut rx = queue.lock().await;
    if timeout_ms == 0 {
        return match rx.try_recv() {
            Ok(pkt) => Ok(Some(pkt)),
            Err(mpsc::error::TryRecvError::Empty) => {
                if connected.load(Ordering::Acquire) {
                    Ok(None)
                } else {
                    Err(TransportError::Disconnected)
                }
            }
            Err(mpsc::error::TryRecvError::Disconnected) => {
                connected.store(false, Ordering::Release);
                Err(TransportError::Disconnected)
            }
        };
    }

    if !connected.load(Ordering::Acquire) {
        return match rx.try_recv() {
            Ok(pkt) => Ok(Some(pkt)),
            Err(_) => Err(TransportError::Disconnected),
        };
    }

    match timeout(Duration::from_millis(timeout_ms), rx.recv()).await {
        Ok(Some(pkt)) => Ok(Some(pkt)),
        Ok(None) => {
            connected.store(false, Ordering::Release);
            Err(TransportError::Disconnected)
        }
        Err(_) => {
            if connected.load(Ordering::Acquire) {
                Ok(None)
            } else {
                Err(TransportError::Disconnected)
            }
        }
    }
}

pub(super) async fn run_notification_pump_with_liveness<L, LF>(
    mut notif_stream: Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
    gaia_tx_sender: mpsc::Sender<Vec<u8>>,
    ota_tx_sender: mpsc::Sender<Vec<u8>>,
    connected: Arc<AtomicBool>,
    ota_tx_subscribed: Arc<AtomicBool>,
    liveness_interval: Duration,
    mut check_liveness: L,
) where
    L: FnMut() -> LF,
    LF: Future<Output = PeripheralLiveness>,
{
    let mut liveness_timer = interval_at(Instant::now() + liveness_interval, liveness_interval);
    liveness_timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut consecutive_transient_failures: u8 = 0;

    loop {
        tokio::select! {
            maybe_notif = poll_fn(|cx| Stream::poll_next(notif_stream.as_mut(), cx)) => {
                let Some(notif) = maybe_notif else {
                    break;
                };
                if gaia_tx_sender.is_closed() && ota_tx_sender.is_closed() {
                    break;
                }
                let uuid_str = notif.uuid.to_string();
                if uuid_str.eq_ignore_ascii_case(GAIA_TX_CHAR_UUID) {
                    if let Err(err) = gaia_tx_sender.try_send(notif.value) {
                        if matches!(err, mpsc::error::TrySendError::Full(_)) {
                            tracing::warn!("BLE GAIA 通知队列已满，丢弃最新包");
                        } else if ota_tx_sender.is_closed() {
                            break;
                        }
                    }
                } else if uuid_str.eq_ignore_ascii_case(OTA_TX_CHAR_UUID)
                    && let Err(err) = ota_tx_sender.try_send(notif.value)
                {
                    if matches!(err, mpsc::error::TrySendError::Full(_)) {
                        tracing::warn!("BLE OTA 通知队列已满，丢弃最新包");
                    } else if gaia_tx_sender.is_closed() {
                        break;
                    }
                }
            }
            _ = liveness_timer.tick() => {
                if !connected.load(Ordering::Acquire) {
                    break;
                }
                match check_liveness().await {
                    PeripheralLiveness::Connected => {
                        consecutive_transient_failures = 0;
                    }
                    PeripheralLiveness::Disconnected => {
                        tracing::debug!("本地 BLE 链路状态变为已断开，自动终止通知泵并标记离线");
                        break;
                    }
                    PeripheralLiveness::TransientError => {
                        consecutive_transient_failures =
                            consecutive_transient_failures.saturating_add(1);
                        if consecutive_transient_failures >= BLE_LINK_LIVENESS_MAX_TRANSIENT_FAILURES {
                            tracing::warn!("本地 BLE 链路状态连续查询异常，主动清理僵尸连接句柄");
                            break;
                        }
                    }
                }
            }
        }
    }
    connected.store(false, Ordering::Release);
    ota_tx_subscribed.store(false, Ordering::Release);
}

pub(super) fn spawn_notification_pump(
    peripheral: Peripheral,
    notif_stream: Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
    gaia_tx_sender: mpsc::Sender<Vec<u8>>,
    ota_tx_sender: mpsc::Sender<Vec<u8>>,
    connected: Arc<AtomicBool>,
    ota_tx_subscribed: Arc<AtomicBool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        run_notification_pump_with_liveness(
            notif_stream,
            gaia_tx_sender,
            ota_tx_sender,
            connected,
            ota_tx_subscribed,
            BLE_LINK_LIVENESS_POLL_INTERVAL,
            move || {
                let p = peripheral.clone();
                async move { probe_peripheral_liveness(&p).await }
            },
        )
        .await;
    })
}
