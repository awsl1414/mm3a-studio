//! 桌面端 USB HID 实时 VU 遥测轻量轮询器（~12.5 Hz / 80 ms）：
//! - 仅在主窗口可见、已挂载 USB HID（`usb_hid` 或 `usb_hid+ble_gaia`）且固件具备 `supports_hid_snapshot` 能力时运行；
//! - 严格跳过纯 BLE（`ble_gaia`）与隐藏窗口，零新增蓝牙 GATT 流量；
//! - 避让 OTA、预览模式、切源交接宽限期及用户写操作 1.5 s 退避窗口；
//! - 原地刷新 `StudioState.vu` 并仅经轻量 `studio://vu-telemetry` 通道推送，绝不递增 `revision` 或广播 4 KB 全量快照。

#[cfg(desktop)]
use std::sync::OnceLock;
#[cfg(desktop)]
use std::sync::atomic::Ordering;
#[cfg(desktop)]
use std::time::Duration;

#[cfg(desktop)]
use mm3a_core::session::should_backoff_background_poll;
#[cfg(desktop)]
use mm3a_protocol::StereoVuTelemetry;
#[cfg(desktop)]
use tauri::Manager;

#[cfg(desktop)]
use crate::snapshot::StudioState;

/// USB HID 实时 VU 轮询间隔（80 ms = 12.5 Hz；USB 中断端点 1 ms 轮询，零无线开销）。
#[cfg(desktop)]
pub(crate) const USB_HID_VU_POLL_INTERVAL_MS: u64 = 80;
/// 隐藏/断连/纯 BLE/退避时的空闲等待间隔（ms），配合专用 `Notify` 在窗口显现时零延迟唤醒。
#[cfg(desktop)]
pub(crate) const VU_POLL_IDLE_WAIT_MS: u64 = 400;

#[cfg(desktop)]
fn global_vu_poller_wake() -> &'static tokio::sync::Notify {
    static WAKE: OnceLock<tokio::sync::Notify> = OnceLock::new();
    WAKE.get_or_init(tokio::sync::Notify::new)
}

/// 主窗口从隐藏恢复可见时唤醒 USB VU 轮询器，避免等待空闲退避周期。
#[cfg(desktop)]
pub(crate) fn notify_vu_poller_wake() {
    global_vu_poller_wake().notify_one();
}

#[cfg(desktop)]
fn is_usb_hid_transport_mode(transport_mode: &str) -> bool {
    matches!(transport_mode, "usb_hid" | "usb_hid+ble_gaia")
}

#[cfg(desktop)]
impl StudioState {
    /// 判断当前是否满足 USB HID 高频 VU 轮询前置条件（纯内存快检，零 I/O）。
    pub(crate) fn can_fast_poll_usb_vu_with_backoff<B>(&self, should_backoff: B) -> bool
    where
        B: Fn() -> bool,
    {
        if !self.is_main_window_visible()
            || self.is_preview_active()
            || self.is_ota_active()
            || self.is_in_input_switch_grace_window()
            || should_backoff()
        {
            return false;
        }
        self.lock().is_ok_and(|snap| {
            snap.connected
                && snap.capabilities.supports_hid_snapshot
                && is_usb_hid_transport_mode(&snap.transport_mode)
        })
    }

    /// 仅原地更新 `guard.vu` 并触发轻量 `studio://vu-telemetry` 推送，严禁递增 `revision` 或在断连态回写脏 VU。
    pub(crate) fn update_vu_telemetry_if_connected(&self, vu: StereoVuTelemetry) -> bool {
        let changed = {
            let Ok(mut guard) = self.lock() else {
                return false;
            };
            if !guard.connected || !is_usb_hid_transport_mode(&guard.transport_mode) {
                return false;
            }
            if guard.vu == Some(vu) {
                false
            } else {
                guard.vu = Some(vu);
                true
            }
        };
        if changed {
            self.notify_vu_telemetry(Some(vu));
        }
        changed
    }

    /// 执行一次轻量 USB HID VU 遥测读取；返回 `true` 表示本次走活跃 USB HID 节拍，返回 `false` 表示应进入空闲等待。
    pub(crate) async fn poll_usb_vu_telemetry_once(&self) -> bool {
        self.poll_usb_vu_telemetry_once_with_backoff(should_backoff_background_poll)
            .await
    }

    pub(crate) async fn poll_usb_vu_telemetry_once_with_backoff<B>(&self, should_backoff: B) -> bool
    where
        B: Fn() -> bool,
    {
        if !self.can_fast_poll_usb_vu_with_backoff(should_backoff) {
            return false;
        }

        #[cfg(feature = "dev-debug")]
        if let Some(mock_ctrl) = self.dev_debug.mock_controller() {
            let (has_hid, _) = mock_ctrl.transport_status().await;
            if !has_hid || mock_ctrl.is_in_input_switch_quiet_window() {
                return false;
            }
            return match mock_ctrl.read_vu_telemetry().await {
                Ok(vu) => {
                    let _ = self.update_vu_telemetry_if_connected(vu);
                    true
                }
                Err(_) => false,
            };
        }

        if self.daemon_reachable.load(Ordering::Acquire)
            && let Some(daemon) = &self.daemon_backend
        {
            return match daemon.read_vu_telemetry().await {
                Ok((_, vu)) => {
                    let _ = self.update_vu_telemetry_if_connected(vu);
                    true
                }
                Err(_) => false,
            };
        }

        if let Some(ctrl) = &self.controller {
            // 双重安全门控：读取前再次实查底层 HID 挂载状态，从物理上杜绝滑落至 BLE GATT 通道。
            let (has_hid, _) = ctrl.transport_status().await;
            if !has_hid || ctrl.is_in_input_switch_quiet_window() {
                return false;
            }
            return match ctrl.read_vu_telemetry().await {
                Ok(vu) => {
                    let _ = self.update_vu_telemetry_if_connected(vu);
                    true
                }
                Err(_) => false,
            };
        }

        false
    }
}

/// 驱动 USB HID 实时 VU 轮询循环（可注入节拍与关停通道供单元测试验证）。
#[cfg(desktop)]
pub(crate) async fn run_usb_vu_telemetry_loop<F, Fut>(
    mut poll_once: F,
    active_interval: Duration,
    idle_interval: Duration,
    wake: &tokio::sync::Notify,
    mut shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    loop {
        if shutdown_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
            break;
        }
        let active = poll_once().await;
        if active {
            if let Some(rx) = shutdown_rx.as_mut() {
                tokio::select! {
                    changed = rx.changed() => {
                        if changed.is_err() || *rx.borrow() {
                            break;
                        }
                    }
                    () = tokio::time::sleep(active_interval) => {}
                }
            } else {
                tokio::time::sleep(active_interval).await;
            }
        } else if let Some(rx) = shutdown_rx.as_mut() {
            tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() || *rx.borrow() {
                        break;
                    }
                }
                () = wake.notified() => {}
                () = tokio::time::sleep(idle_interval) => {}
            }
        } else {
            tokio::select! {
                () = wake.notified() => {}
                () = tokio::time::sleep(idle_interval) => {}
            }
        }
    }
}

/// 在桌面端后台启动 USB HID 实时 VU 遥测轮询任务。
#[cfg(desktop)]
pub(crate) fn spawn_usb_vu_telemetry_poller(app_handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        run_usb_vu_telemetry_loop(
            move || {
                let app = app_handle.clone();
                async move {
                    let state = app.state::<StudioState>();
                    state.poll_usb_vu_telemetry_once().await
                }
            },
            Duration::from_millis(USB_HID_VU_POLL_INTERVAL_MS),
            Duration::from_millis(VU_POLL_IDLE_WAIT_MS),
            global_vu_poller_wake(),
            None,
        )
        .await;
    });
}

#[cfg(all(desktop, test))]
mod tests {
    use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use mm3a_community::InMemoryCredentialStore;
    use mm3a_core::{InMemoryPreferenceStore, Mm3aController};
    use mm3a_protocol::constants::{HID_REPORT_LEN, HID_VU_TELEMETRY_V21_RSP_LEN};
    use mm3a_protocol::{FirmwareTrack, GaiaFeature, HidCommand, StereoVuTelemetry, gaia_ops};
    use mm3a_transport::{
        BleDeviceIdentity, BleTransport, BoxFuture, HidTransport, InMemoryMockTransport,
        PhysicalDeviceIdentity, TransportError,
    };

    use super::run_usb_vu_telemetry_loop;
    use crate::snapshot::StudioState;

    struct CountingVuTransport {
        inner: InMemoryMockTransport,
        override_left: AtomicU16,
        override_right: AtomicU16,
        hid_vu_reads: AtomicUsize,
        ble_vu_reads: AtomicUsize,
    }

    impl CountingVuTransport {
        fn new(track: FirmwareTrack) -> Self {
            Self {
                inner: InMemoryMockTransport::new(track),
                override_left: AtomicU16::new(8_192),
                override_right: AtomicU16::new(9_216),
                hid_vu_reads: AtomicUsize::new(0),
                ble_vu_reads: AtomicUsize::new(0),
            }
        }

        fn set_peaks(&self, left: u16, right: u16) {
            self.override_left.store(left, Ordering::Release);
            self.override_right.store(right, Ordering::Release);
        }
    }

    impl HidTransport for CountingVuTransport {
        fn write_report<'a>(
            &'a self,
            frame: &'a [u8; HID_REPORT_LEN],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            if frame[2] == HidCommand::VuTelemetry.as_u8() {
                self.hid_vu_reads.fetch_add(1, Ordering::AcqRel);
            }
            HidTransport::write_report(&self.inner, frame)
        }

        fn read_report(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
            let left = self.override_left.load(Ordering::Acquire);
            let right = self.override_right.load(Ordering::Acquire);
            Box::pin(async move {
                let mut maybe_frame = HidTransport::read_report(&self.inner, timeout_ms).await?;
                if let Some(ref mut frame) = maybe_frame
                    && frame[2] == HidCommand::VuTelemetry.as_u8()
                    && frame[3] == HID_VU_TELEMETRY_V21_RSP_LEN
                {
                    let avg = (left >> 1).saturating_add(right >> 1);
                    frame[4..6].copy_from_slice(&left.to_le_bytes());
                    frame[6..8].copy_from_slice(&right.to_le_bytes());
                    frame[8..10].copy_from_slice(&avg.to_le_bytes());
                }
                Ok(maybe_frame)
            })
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            HidTransport::identity(&self.inner)
        }
    }

    impl BleTransport for CountingVuTransport {
        fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            if pdu.len() >= 4
                && pdu[2] == GaiaFeature::UnifiedV2.request_byte()
                && pdu[3] == gaia_ops::F31_GET_VU_TELEMETRY
            {
                self.ble_vu_reads.fetch_add(1, Ordering::AcqRel);
            }
            BleTransport::write_gaia(&self.inner, pdu)
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            BleTransport::read_gaia_notification(&self.inner, timeout_ms)
        }

        fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            BleTransport::write_ota(&self.inner, data)
        }

        fn read_ota_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            BleTransport::read_ota_notification(&self.inner, timeout_ms)
        }

        fn identity(&self) -> Option<&BleDeviceIdentity> {
            BleTransport::identity(&self.inner)
        }

        fn negotiated_mtu(&self) -> usize {
            BleTransport::negotiated_mtu(&self.inner)
        }

        fn is_connected(&self) -> bool {
            BleTransport::is_connected(&self.inner)
        }

        fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
            BleTransport::disconnect(&self.inner)
        }
    }

    fn make_test_state(
        track: FirmwareTrack,
        attach_hid: bool,
        attach_ble: bool,
    ) -> (StudioState, Arc<CountingVuTransport>) {
        let mock = Arc::new(CountingVuTransport::new(track));
        let hid: Option<Arc<dyn HidTransport>> = if attach_hid {
            Some(Arc::clone(&mock) as Arc<dyn HidTransport>)
        } else {
            None
        };
        let ble: Option<Arc<dyn BleTransport>> = if attach_ble {
            Some(Arc::clone(&mock) as Arc<dyn BleTransport>)
        } else {
            None
        };
        let ctrl = Arc::new(Mm3aController::new(hid, ble));
        let state = StudioState::new_with_backends(
            Arc::new(InMemoryPreferenceStore::default()),
            Arc::new(InMemoryCredentialStore::default()),
            Some(ctrl),
            None,
            std::env::temp_dir().join("mm3a-test-vu-poller"),
            false,
            false,
        );
        (state, mock)
    }

    #[tokio::test]
    async fn usb_hid_v2_full_visible_polls_vu_without_bumping_revision() {
        let (state, mock) = make_test_state(FirmwareTrack::V2Full, true, false);
        let events: Arc<Mutex<Vec<Option<StereoVuTelemetry>>>> = Arc::new(Mutex::new(Vec::new()));
        let events_sink = Arc::clone(&events);
        state.set_vu_notifier(Arc::new(move |vu| {
            if let Ok(mut guard) = events_sink.lock() {
                guard.push(vu);
            }
        }));

        let initial = state.refresh_snapshot_with_ble_scan(false).await.unwrap();
        assert!(initial.connected);
        assert_eq!(initial.transport_mode, "usb_hid");
        let rev_before = initial.revision;
        let hid_reads_before = mock.hid_vu_reads.load(Ordering::Acquire);
        events.lock().unwrap().clear();

        // 模拟硬件电平变化并执行一次 USB HID 快速 VU 轮询（注入无退避门控避免并行测试全局时间戳干扰）
        mock.set_peaks(24_000, 18_500);
        let polled = state
            .poll_usb_vu_telemetry_once_with_backoff(|| false)
            .await;
        assert!(polled, "USB HID v2-full 且主窗可见时必须执行快速 VU 轮询");
        assert_eq!(
            mock.hid_vu_reads.load(Ordering::Acquire),
            hid_reads_before + 1
        );

        let after = state.snapshot().unwrap();
        assert_eq!(
            after.revision, rev_before,
            "纯 VU 刷新严禁递增主快照 revision"
        );
        let vu = after.vu.expect("VU 遥测应已原地刷新");
        assert_eq!(vu.left_peak, 24_000);
        assert_eq!(vu.right_peak, 18_500);
        assert_eq!(events.lock().unwrap().len(), 1);

        // 用户写入退避窗口内必须礼让（0 次新增 HID 读取）
        assert!(
            !state.poll_usb_vu_telemetry_once_with_backoff(|| true).await,
            "用户写操作退避窗内必须让路跳过 USB VU 轮询"
        );
        assert_eq!(
            mock.hid_vu_reads.load(Ordering::Acquire),
            hid_reads_before + 1
        );

        // 主窗口隐藏时立即停止轮询且零新增 HID 流量
        let _ = state.set_main_window_visible(false);
        mock.set_peaks(30_000, 29_000);
        assert!(
            !state
                .poll_usb_vu_telemetry_once_with_backoff(|| false)
                .await,
            "主窗口隐藏时必须跳过 USB VU 轮询"
        );
        assert_eq!(
            mock.hid_vu_reads.load(Ordering::Acquire),
            hid_reads_before + 1
        );
        assert_eq!(state.snapshot().unwrap().vu.unwrap().left_peak, 24_000);
    }

    #[tokio::test]
    async fn pure_ble_never_runs_fast_usb_vu_poller() {
        let (state, mock) = make_test_state(FirmwareTrack::V2Full, false, true);
        let initial = state.refresh_snapshot_with_ble_scan(false).await.unwrap();
        assert!(initial.connected);
        assert_eq!(initial.transport_mode, "ble_gaia");
        let ble_reads_before = mock.ble_vu_reads.load(Ordering::Acquire);
        let before_vu = initial.vu.unwrap();

        mock.set_peaks(55_000, 54_000);
        assert!(
            !state.can_fast_poll_usb_vu_with_backoff(|| false),
            "纯 BLE 连接绝不能启用高频 USB VU 轮询"
        );
        assert!(
            !state
                .poll_usb_vu_telemetry_once_with_backoff(|| false)
                .await
        );
        assert_eq!(
            mock.ble_vu_reads.load(Ordering::Acquire),
            ble_reads_before,
            "纯 BLE 模式下快速 VU 轮询器必须产生 0 次 GATT 流量"
        );
        assert_eq!(state.snapshot().unwrap().vu.unwrap(), before_vu);
    }

    #[tokio::test]
    async fn stock_track_and_ota_never_poll_fast_vu() {
        let (stock_state, stock_mock) = make_test_state(FirmwareTrack::Stock125, true, false);
        let snap = stock_state
            .refresh_snapshot_with_ble_scan(false)
            .await
            .unwrap();
        assert!(snap.connected);
        assert!(!stock_state.can_fast_poll_usb_vu_with_backoff(|| false));
        assert!(
            !stock_state
                .poll_usb_vu_telemetry_once_with_backoff(|| false)
                .await
        );
        assert_eq!(stock_mock.hid_vu_reads.load(Ordering::Acquire), 0);

        let (v2_state, v2_mock) = make_test_state(FirmwareTrack::V2Full, true, false);
        let _ = v2_state
            .refresh_snapshot_with_ble_scan(false)
            .await
            .unwrap();
        let reads_before = v2_mock.hid_vu_reads.load(Ordering::Acquire);
        v2_state.ota_in_progress.store(true, Ordering::Release);
        assert!(!v2_state.can_fast_poll_usb_vu_with_backoff(|| false));
        assert!(
            !v2_state
                .poll_usb_vu_telemetry_once_with_backoff(|| false)
                .await
        );
        assert_eq!(v2_mock.hid_vu_reads.load(Ordering::Acquire), reads_before);
    }

    #[tokio::test]
    async fn loop_wakes_immediately_from_idle_and_stops_on_shutdown() {
        let count = Arc::new(AtomicUsize::new(0));
        let count_ref = Arc::clone(&count);
        let wake = Arc::new(tokio::sync::Notify::new());
        let wake_ref = Arc::clone(&wake);
        let (tx, rx) = tokio::sync::watch::channel(false);

        let handle = tokio::spawn(async move {
            run_usb_vu_telemetry_loop(
                move || {
                    let c = Arc::clone(&count_ref);
                    async move {
                        let n = c.fetch_add(1, Ordering::AcqRel);
                        n >= 1
                    }
                },
                Duration::from_millis(15),
                Duration::from_secs(10),
                &wake_ref,
                Some(rx),
            )
            .await;
        });

        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(count.load(Ordering::Acquire), 1);

        // 触发窗口显现唤醒，无需等待 10s 空闲周期即可进入活跃节拍
        wake.notify_one();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(count.load(Ordering::Acquire) >= 3);

        let _ = tx.send(true);
        handle.await.unwrap();
    }

    #[test]
    fn disconnected_state_ignores_late_vu_update() {
        let state = StudioState::new_with_backends(
            Arc::new(InMemoryPreferenceStore::default()),
            Arc::new(InMemoryCredentialStore::default()),
            Some(Arc::new(Mm3aController::new(None, None))),
            None,
            std::env::temp_dir().join("mm3a-test-vu-poller-disc"),
            false,
            false,
        );
        let sample = StereoVuTelemetry {
            left_peak: 10_000,
            right_peak: 12_000,
            average_peak: 11_000,
            sample_rate_hz: Some(48_000),
            clipping: false,
            bt_state: None,
            bt_codec: None,
            bt_latency_ms: None,
            bt_game_mode: None,
            bt_link_count: None,
            max_peq_bands: None,
            ext_cap_bits: None,
        };
        assert!(!state.update_vu_telemetry_if_connected(sample));
        assert!(state.snapshot().unwrap().vu.is_none());
    }
}
