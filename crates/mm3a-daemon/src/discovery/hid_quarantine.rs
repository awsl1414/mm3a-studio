//! USB HID 预挂载健康检查与故障隔离表（`HidHealthQuarantine`）。
//!
//! 当枚举到的 USB HID 接口（如 macOS `IOHIDDeviceSetReport` 返回 `0xE00002D6` 超时卡死）
//! 在只读 `HID 0x03 FirmwareVersion` 快速探活中失败时，将其按规范设备键（`path` + `serial`）
//! 隔离 `15 s -> 30 s -> 60 s` 指数退避，立即放行 BLE 主动发现并在物理拔插或用户手动重试时瞬间清零。

use std::collections::HashMap;
use std::sync::{Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant};

use mm3a_protocol::{HidCommand, hid};
use mm3a_transport::{HidTransport, TransportError};

/// 故障 USB HID 指数退避隔离档位（秒）：`15 s -> 30 s -> 60 s`（封顶）。
pub const HID_QUARANTINE_BACKOFF_SECS: [u64; 3] = [15, 30, 60];

/// 挂载前只读 `HID 0x03` 探活的硬上限时长（ms）：
/// 即使底层 `IOHIDDeviceSetReport` 阻塞 5,000 ms，异步探活也在此上限内快速返回超时并隔离，
/// 防止拖慢并发 BLE 发现或冻结控制器互斥锁。
pub const DEFAULT_HID_PRE_ATTACH_HEALTH_TIMEOUT: Duration = Duration::from_millis(600);

/// 构造 USB HID 隔离表的规范键（优先组合 `path` 与 `serial`，确保同口重插与多机隔离准确）。
pub fn canonical_hid_quarantine_key(path: &str, serial: Option<&str>) -> String {
    let trimmed_path = path.trim();
    let trimmed_serial = serial.map(str::trim).filter(|s| !s.is_empty());
    match (trimmed_path.is_empty(), trimmed_serial) {
        (false, Some(s)) => format!("{trimmed_path}#serial:{s}"),
        (false, None) => trimmed_path.to_owned(),
        (true, Some(s)) => format!("serial:{s}"),
        (true, None) => "unknown-hid".to_owned(),
    }
}

#[derive(Debug, Clone)]
struct QuarantineEntry {
    failures: u32,
    quarantined_until: Instant,
}

/// 确定性、可注入 `Instant` 的 USB HID 故障隔离状态机。
#[derive(Debug, Default, Clone)]
pub struct HidHealthQuarantine {
    entries: HashMap<String, QuarantineEntry>,
}

impl HidHealthQuarantine {
    pub fn new() -> Self {
        Self::default()
    }

    /// 记录指定 USB HID 设备的探活/传输失败，推进 `15 s -> 30 s -> 60 s` 退避并返回本轮隔离时长。
    pub fn record_failure(&mut self, key: &str, now: Instant) -> Duration {
        let entry = self
            .entries
            .entry(key.to_owned())
            .or_insert(QuarantineEntry {
                failures: 0,
                quarantined_until: now,
            });
        entry.failures = entry.failures.saturating_add(1);
        let idx = usize::try_from(entry.failures.saturating_sub(1))
            .unwrap_or(HID_QUARANTINE_BACKOFF_SECS.len() - 1)
            .min(HID_QUARANTINE_BACKOFF_SECS.len() - 1);
        let backoff = Duration::from_secs(HID_QUARANTINE_BACKOFF_SECS[idx]);
        entry.quarantined_until = now + backoff;
        backoff
    }

    /// 探活成功后立即清除该设备的隔离记录与失败计数。
    pub fn record_success(&mut self, key: &str) {
        self.entries.remove(key);
    }

    /// 判断指定 USB HID 设备在 `now` 时刻是否处于隔离期。
    pub fn is_quarantined(&self, key: &str, now: Instant) -> bool {
        self.entries
            .get(key)
            .is_some_and(|entry| now < entry.quarantined_until)
    }

    /// 判断当前是否存在任意处于隔离期的 USB HID 设备（供诊断提示判定 USB 失败回退 BLE）。
    pub fn has_any_active(&self, now: Instant) -> bool {
        self.entries
            .values()
            .any(|entry| now < entry.quarantined_until)
    }

    /// 返回指定设备当前剩余隔离时长（未隔离或已到期时返回 `None`）。
    pub fn remaining_at(&self, key: &str, now: Instant) -> Option<Duration> {
        let entry = self.entries.get(key)?;
        if now < entry.quarantined_until {
            Some(entry.quarantined_until.saturating_duration_since(now))
        } else {
            None
        }
    }

    /// 观测当前物理枚举到的全部 USB HID 规范键：
    /// 凡物理消失（已拔线）的键立刻移出隔离表，确保用户重新插拔 USB 时瞬间解除隔离。
    pub fn observe_present_keys(&mut self, present_keys: &[String]) {
        self.entries
            .retain(|key, _| present_keys.iter().any(|present| present == key));
    }

    /// 清空全部隔离记录（供用户显式点击「重试连接」时立即复测）。
    pub fn clear_all(&mut self) {
        self.entries.clear();
    }
}

/// 在挂载至 `Mm3aController` 之前对新打开的 USB HID 句柄执行单次只读 `HID 0x03 FirmwareVersion` 探活。
///
/// 通过异步外层 `tokio::time::timeout` 封顶，避免卡死的 USB HID 写报告阻塞并发 BLE 发现。
pub async fn check_hid_pre_attach_health(
    transport: &dyn HidTransport,
    timeout: Duration,
) -> Result<(), TransportError> {
    let frame = hid::encode_hid_read(HidCommand::FirmwareVersion, &[]).map_err(|err| {
        TransportError::Io {
            message: format!("构造 HID 0x03 预挂载探活帧失败：{err}"),
        }
    })?;
    let timeout_ms = u64::try_from(timeout.as_millis()).unwrap_or(600).max(50);

    let probe_fut = async {
        let _ = transport.drain_stale_reports(4).await;
        transport.write_report(&frame).await?;
        match transport.read_report(timeout_ms).await? {
            Some(reply) => {
                hid::decode_firmware_version_response(&reply).map_err(|err| {
                    TransportError::Io {
                        message: format!("HID 0x03 预挂载探活应答校验失败：{err}"),
                    }
                })?;
                Ok(())
            }
            None => Err(TransportError::Timeout { timeout_ms }),
        }
    };

    match tokio::time::timeout(timeout, probe_fut).await {
        Ok(result) => result,
        Err(_) => Err(TransportError::Timeout { timeout_ms }),
    }
}

fn global_quarantine() -> &'static StdMutex<HidHealthQuarantine> {
    static INSTANCE: OnceLock<StdMutex<HidHealthQuarantine>> = OnceLock::new();
    INSTANCE.get_or_init(|| StdMutex::new(HidHealthQuarantine::new()))
}

/// 同步当前物理枚举到的全部 USB HID 键，自动清除已拔出设备的隔离记录。
pub fn observe_global_hid_present_keys(present_keys: &[String]) {
    global_quarantine()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .observe_present_keys(present_keys);
}

/// 查询指定 USB HID 规范键当前是否处于进程级故障隔离期。
pub fn is_global_hid_quarantined(key: &str) -> bool {
    global_quarantine()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_quarantined(key, Instant::now())
}

/// 记录指定 USB HID 规范键探活/传输失败并置入指数退避隔离。
pub fn record_global_hid_failure(key: &str) -> Duration {
    global_quarantine()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .record_failure(key, Instant::now())
}

/// 探活成功后清除指定 USB HID 规范键的隔离记录。
pub fn record_global_hid_success(key: &str) {
    global_quarantine()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .record_success(key);
}

/// 返回当前是否存在任意处于故障隔离期的 USB HID 设备。
pub fn is_any_hid_health_quarantined() -> bool {
    global_quarantine()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .has_any_active(Instant::now())
}

/// 立即清空进程级 USB HID 故障隔离表（用户显式手动重试连接时调用）。
pub fn clear_hid_health_quarantine() {
    global_quarantine()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear_all();
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mm3a_core::{ControllerTiming, Mm3aController};
    use mm3a_protocol::FirmwareTrack;
    use mm3a_protocol::constants::HID_REPORT_LEN;
    use mm3a_transport::{BoxFuture, InMemoryMockTransport, PhysicalDeviceIdentity};

    use super::*;
    use crate::discovery::{
        BleDiscoveryAction, UsbAttachSettleGate, refresh_native_transports_with_hooks,
    };

    struct WedgedHidTransport {
        delay: Duration,
        writes: AtomicUsize,
    }

    impl HidTransport for WedgedHidTransport {
        fn write_report<'a>(
            &'a self,
            _frame: &'a [u8; HID_REPORT_LEN],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            self.writes.fetch_add(1, Ordering::AcqRel);
            let delay = self.delay;
            Box::pin(async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                Err(TransportError::Io {
                    message: "IOHIDDeviceSetReport failed: (0xE00002D6) I/O Timeout".to_owned(),
                })
            })
        }

        fn read_report(
            &self,
            _timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
            Box::pin(async { Ok(None) })
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            None
        }
    }

    #[test]
    fn hid_quarantine_exponential_backoff_replug_and_manual_clear() {
        let t0 = Instant::now();
        let mut q = HidHealthQuarantine::new();
        let key = canonical_hid_quarantine_key("/dev/hidraw0", Some("20170726905926"));

        assert!(!q.is_quarantined(&key, t0));
        assert!(!q.has_any_active(t0));

        // 第 1 次失败：隔离 15 s
        assert_eq!(q.record_failure(&key, t0), Duration::from_secs(15));
        assert!(q.is_quarantined(&key, t0 + Duration::from_secs(14)));
        assert!(q.has_any_active(t0 + Duration::from_secs(14)));
        assert!(!q.is_quarantined(&key, t0 + Duration::from_secs(15)));

        // 第 2 次失败：升级至 30 s
        let t1 = t0 + Duration::from_secs(15);
        assert_eq!(q.record_failure(&key, t1), Duration::from_secs(30));
        assert!(q.is_quarantined(&key, t1 + Duration::from_secs(29)));
        assert!(!q.is_quarantined(&key, t1 + Duration::from_secs(30)));

        // 第 3/4 次失败：封顶 60 s
        let t2 = t1 + Duration::from_secs(30);
        assert_eq!(q.record_failure(&key, t2), Duration::from_secs(60));
        assert_eq!(
            q.record_failure(&key, t2 + Duration::from_secs(60)),
            Duration::from_secs(60)
        );

        // 物理拔出（枚举列表不再含该键）后重插：立刻清零隔离！
        q.observe_present_keys(&[]);
        assert!(!q.is_quarantined(&key, t2 + Duration::from_secs(61)));
        assert!(!q.has_any_active(t2 + Duration::from_secs(61)));

        // 再次隔离后由用户手动重试 clear_all() 瞬间清除。
        let _ = q.record_failure(&key, t2 + Duration::from_secs(62));
        assert!(q.is_quarantined(&key, t2 + Duration::from_secs(63)));
        q.clear_all();
        assert!(!q.is_quarantined(&key, t2 + Duration::from_secs(63)));
    }

    #[tokio::test]
    async fn pre_attach_health_check_passes_healthy_hid_and_bounds_wedged_hid() {
        let healthy = InMemoryMockTransport::new(FirmwareTrack::V2Full);
        assert!(
            check_hid_pre_attach_health(&healthy, Duration::from_millis(200))
                .await
                .is_ok()
        );

        // 模拟 macOS 5,000 ms 内核卡死写报告：必须在超时上限（80 ms）内快速失败返回 Timeout。
        let wedged = WedgedHidTransport {
            delay: Duration::from_secs(5),
            writes: AtomicUsize::new(0),
        };
        let started = Instant::now();
        let err = check_hid_pre_attach_health(&wedged, Duration::from_millis(80))
            .await
            .expect_err("卡死 HID 必须在有界超时内失败");
        assert!(matches!(err, TransportError::Timeout { .. }));
        assert!(
            started.elapsed() < Duration::from_millis(400),
            "预挂载探活不得等待 5 s 内核阻塞，实际耗时 {:?}",
            started.elapsed()
        );
    }

    struct QuarantineTestHarness {
        ctrl: Arc<Mm3aController>,
        quarantine: Arc<StdMutex<HidHealthQuarantine>>,
        settle_gate: Arc<StdMutex<UsbAttachSettleGate>>,
        key: String,
        wedged_hid: Arc<WedgedHidTransport>,
        healthy_ble: Arc<InMemoryMockTransport>,
        hid_open_attempts: Arc<AtomicUsize>,
        ble_active_scans: Arc<AtomicUsize>,
    }

    impl QuarantineTestHarness {
        async fn run_tick(
            &self,
            allow_ble_scan: bool,
            bypass_usb_settle: bool,
        ) -> (bool, Option<Duration>) {
            let q_find = Arc::clone(&self.quarantine);
            let q_open = Arc::clone(&self.quarantine);
            let g_eval = Arc::clone(&self.settle_gate);
            let g_reset = Arc::clone(&self.settle_gate);
            let key_find = self.key.clone();
            let key_open = self.key.clone();
            let wedged = Arc::clone(&self.wedged_hid);
            let ble_scans = Arc::clone(&self.ble_active_scans);
            let hid_opens = Arc::clone(&self.hid_open_attempts);
            let ble_dev = Arc::clone(&self.healthy_ble);
            let ctrl_for_ble = Arc::clone(&self.ctrl);

            refresh_native_transports_with_hooks(
                &self.ctrl,
                allow_ble_scan,
                bypass_usb_settle,
                || async { Some(true) },
                move || {
                    let q = Arc::clone(&q_find);
                    let k = key_find.clone();
                    async move {
                        let guard = q.lock().unwrap();
                        (!guard.is_quarantined(&k, Instant::now())).then_some(k)
                    }
                },
                move |cand, cur_hid, bypass| {
                    g_eval
                        .lock()
                        .unwrap()
                        .evaluate(Instant::now(), cand, cur_hid, bypass)
                },
                move || g_reset.lock().unwrap().reset(),
                move || {
                    let q = Arc::clone(&q_open);
                    let k = key_open.clone();
                    let h = Arc::clone(&wedged);
                    let opens = Arc::clone(&hid_opens);
                    async move {
                        opens.fetch_add(1, Ordering::AcqRel);
                        if check_hid_pre_attach_health(h.as_ref(), Duration::from_millis(80))
                            .await
                            .is_ok()
                        {
                            Some(h as Arc<dyn HidTransport>)
                        } else {
                            q.lock().unwrap().record_failure(&k, Instant::now());
                            None
                        }
                    }
                },
                move |action| {
                    let scans = Arc::clone(&ble_scans);
                    let dev = Arc::clone(&ble_dev);
                    let c = Arc::clone(&ctrl_for_ble);
                    async move {
                        if action == BleDiscoveryAction::ActiveScan {
                            scans.fetch_add(1, Ordering::AcqRel);
                            c.attach_ble(dev).await;
                        }
                    }
                },
            )
            .await
        }
    }

    #[tokio::test]
    async fn quarantined_broken_hid_unlocks_ble_and_never_reattaches_on_subsequent_ticks() {
        let harness = QuarantineTestHarness {
            ctrl: Arc::new(Mm3aController::with_timing(
                None,
                None,
                ControllerTiming::fast_for_tests(),
            )),
            quarantine: Arc::new(StdMutex::new(HidHealthQuarantine::new())),
            settle_gate: Arc::new(StdMutex::new(UsbAttachSettleGate::default_window())),
            key: canonical_hid_quarantine_key("IOService:/MM3A", Some("20170726905926")),
            wedged_hid: Arc::new(WedgedHidTransport {
                delay: Duration::from_millis(5),
                writes: AtomicUsize::new(0),
            }),
            healthy_ble: Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full)),
            hid_open_attempts: Arc::new(AtomicUsize::new(0)),
            ble_active_scans: Arc::new(AtomicUsize::new(0)),
        };

        // 第 1 轮（冷启动）：发现坏 USB HID -> 预挂载探活失败并进入隔离 -> 并发 BLE ActiveScan 接管。
        let (changed, settle_rem) = harness.run_tick(true, true).await;
        assert!(changed);
        assert_eq!(settle_rem, None);
        assert_eq!(harness.ctrl.transport_status().await, (false, true));
        assert_eq!(harness.ble_active_scans.load(Ordering::Acquire), 1);
        assert_eq!(harness.hid_open_attempts.load(Ordering::Acquire), 1);
        assert!(
            harness
                .quarantine
                .lock()
                .unwrap()
                .is_quarantined(&harness.key, Instant::now())
        );

        // 第 2..=4 轮（后续每 3 秒轮询）：坏 USB HID 处于隔离期，绝不再打开或重复挂载，BLE 稳态零抖动。
        for _ in 0..3 {
            let (changed, settle_rem) = harness.run_tick(false, false).await;
            assert!(!changed);
            assert_eq!(settle_rem, None);
            assert_eq!(harness.ctrl.transport_status().await, (false, true));
        }

        assert_eq!(
            harness.hid_open_attempts.load(Ordering::Acquire),
            1,
            "故障 USB HID 隔离期内不得在后续 3 秒轮询中重复打开/挂载"
        );
    }
}
