use mm3a_protocol::FirmwareTrack;
use mm3a_transport::InMemoryMockTransport;

use super::*;

#[test]
fn combine_pairs_single_hid_and_ble_into_dual_bundle() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let bundles = combine_discovered_transports(
        vec![OpenedNativeHid {
            unit_key: "usb-path:/sys/devices/usb1/1-2".to_owned(),
            advertised_name: Some("MOONDROP MM3A".to_owned()),
            transport: mock.clone(),
        }],
        vec![OpenedNativeBle {
            unit_key: "ble-id:aa:bb:cc:dd:ee:ff".to_owned(),
            advertised_name: Some("MOONDROP MM3A".to_owned()),
            transport: mock,
        }],
    );
    assert_eq!(bundles.len(), 1);
    assert_eq!(bundles[0].info.transport_kind, DiscoveryTransportKind::Dual);
    assert!(bundles[0].hid.is_some());
    assert!(bundles[0].ble.is_some());
}

#[test]
fn combine_preserves_single_transport_and_empty_fail_closed() {
    assert_eq!(
        combine_discovered_transports(Vec::new(), Vec::new()).len(),
        0
    );

    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ble_only = combine_discovered_transports(
        Vec::new(),
        vec![OpenedNativeBle {
            unit_key: "ble-id:11:22:33:44:55:66".to_owned(),
            advertised_name: Some("MOONDROP MM3A".to_owned()),
            transport: mock,
        }],
    );
    assert_eq!(ble_only.len(), 1);
    assert_eq!(ble_only[0].info.transport_kind, DiscoveryTransportKind::Ble);
    assert!(ble_only[0].hid.is_none());
    assert!(ble_only[0].ble.is_some());
}

#[tokio::test]
async fn hotplug_reconnect_immediately_refreshes_upgraded_firmware_track() {
    use std::sync::Mutex as StdMutex;

    use mm3a_core::ControllerTiming;

    struct DynamicTrackSource {
        next_ble: StdMutex<Option<Arc<InMemoryMockTransport>>>,
    }

    impl DeviceDiscoverySource for DynamicTrackSource {
        fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
            let maybe = self
                .next_ble
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            Box::pin(async move {
                let Some(ble) = maybe else {
                    return Ok(Vec::new());
                };
                Ok(vec![DiscoveredTransports {
                    info: DiscoveredDeviceInfo {
                        unit_key: "ble-id:mock-mm3a".to_owned(),
                        transport_kind: DiscoveryTransportKind::Ble,
                        advertised_name: Some("MOONDROP MM3A".to_owned()),
                        hid_available: false,
                        ble_available: true,
                    },
                    hid: None,
                    ble: Some(ble),
                }])
            })
        }
    }

    // 1. 初始连接 Stock125 纯 BLE 设备。
    let stock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(stock.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::Stock125
    );

    // 2. 模拟 OTA 重启：旧 Stock125 断开，重启后设备上线为 V2Lite。
    BleTransport::disconnect(&*stock).await.unwrap();
    let lite = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    let source = Arc::new(DynamicTrackSource {
        next_ble: StdMutex::new(Some(lite.clone())),
    });
    assert!(refresh_transports_with_source(&ctrl, source.clone()).await);
    assert_eq!(ctrl.track(), FirmwareTrack::V2Lite);
    assert!(!ctrl.needs_capability_probe());

    // 3. 模拟再次重启至 V2Full，且首次探针瞬时超时：挂载后标记 capabilities_stale，
    //    下一轮热插拔刷新立即补探并升级至 V2Full（18 段 PEQ）。
    BleTransport::disconnect(&*lite).await.unwrap();
    let full = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    full.set_ble_gaia_timeout(true);
    *source
        .next_ble
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(full.clone());

    let _ = refresh_transports_with_source(&ctrl, source.clone()).await;
    assert!(ctrl.needs_capability_probe());

    full.set_ble_gaia_timeout(false);
    assert!(refresh_transports_with_source(&ctrl, source).await);
    assert_eq!(ctrl.track(), FirmwareTrack::V2Full);
    assert_eq!(ctrl.capabilities().max_peq_bands, 18);
    assert!(!ctrl.needs_capability_probe());
}

#[tokio::test]
async fn refresh_transports_probes_usb_hid_only_once_on_cold_start() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mm3a_core::ControllerTiming;
    use mm3a_protocol::HidCommand;
    use mm3a_protocol::constants::HID_REPORT_LEN;
    use mm3a_transport::{PhysicalDeviceIdentity, TransportError};

    struct CountingUsbHid {
        inner: InMemoryMockTransport,
        fw_reads: AtomicUsize,
    }

    impl CountingUsbHid {
        fn new(track: FirmwareTrack) -> Self {
            Self {
                inner: InMemoryMockTransport::new(track),
                fw_reads: AtomicUsize::new(0),
            }
        }
    }

    impl HidTransport for CountingUsbHid {
        fn write_report<'a>(
            &'a self,
            frame: &'a [u8; HID_REPORT_LEN],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            if frame[0] == 0x4B && frame[2] == HidCommand::FirmwareVersion as u8 {
                self.fw_reads.fetch_add(1, Ordering::AcqRel);
            }
            self.inner.write_report(frame)
        }

        fn read_report(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
            self.inner.read_report(timeout_ms)
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            HidTransport::identity(&self.inner)
        }
    }

    struct FixedUsbSource {
        hid: Arc<CountingUsbHid>,
    }

    impl DeviceDiscoverySource for FixedUsbSource {
        fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
            let hid = Arc::clone(&self.hid);
            Box::pin(async move {
                Ok(vec![DiscoveredTransports {
                    info: DiscoveredDeviceInfo {
                        unit_key: "usb-path:/mock/usb/mm3a/coldstart".to_owned(),
                        transport_kind: DiscoveryTransportKind::UsbHid,
                        advertised_name: Some("MOONDROP MM3A".to_owned()),
                        hid_available: true,
                        ble_available: false,
                    },
                    hid: Some(hid),
                    ble: None,
                }])
            })
        }
    }

    let hid = Arc::new(CountingUsbHid::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let source = Arc::new(FixedUsbSource {
        hid: Arc::clone(&hid),
    });

    // 冷启动首次挂载：只允许执行 1 次 USB HID 固件轨道探测（消除此前 transport_changed 引发的二次重探）。
    assert!(refresh_transports_with_source(&ctrl, source.clone()).await);
    assert_eq!(ctrl.track(), FirmwareTrack::V2Full);
    assert_eq!(
        hid.fw_reads.load(Ordering::Acquire),
        1,
        "冷启动首次挂载必须仅执行 1 次 USB 探测"
    );

    // 稳态重复刷新与补挂 BLE：均不得再次触发 USB 探测。
    assert!(!refresh_transports_with_source(&ctrl, source.clone()).await);
    ctrl.attach_ble(Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full)))
        .await;
    assert!(!refresh_transports_with_source(&ctrl, source).await);
    assert_eq!(
        hid.fw_reads.load(Ordering::Acquire),
        1,
        "稳态刷新与 BLE 补链后累计 USB 探测次数仍须为 1"
    );
}

#[test]
fn usb_attach_settle_gate_defers_until_window_elapses_and_resets_on_unplug() {
    let t0 = Instant::now();
    let mut gate = UsbAttachSettleGate::default_window();
    assert_eq!(gate.settle_window(), Duration::from_millis(800));

    // 首次发现新 USB 候选：延迟并记录起始时刻。
    assert_eq!(
        gate.evaluate(t0, Some("/dev/hidraw0"), false, false),
        UsbAttachSettleDecision::Settling {
            remaining: Duration::from_millis(800)
        }
    );
    assert_eq!(gate.remaining_at(t0), Some(Duration::from_millis(800)));

    // 过 350 ms 仍在避让窗口内，返回精确剩余时长 450 ms。
    assert_eq!(
        gate.evaluate(
            t0 + Duration::from_millis(350),
            Some("/dev/hidraw0"),
            false,
            false
        ),
        UsbAttachSettleDecision::Settling {
            remaining: Duration::from_millis(450)
        }
    );

    // 达到 800 ms 边界：允许立即挂载探测。
    assert_eq!(
        gate.evaluate(
            t0 + Duration::from_millis(800),
            Some("/dev/hidraw0"),
            false,
            false
        ),
        UsbAttachSettleDecision::Ready
    );
    assert_eq!(gate.remaining_at(t0 + Duration::from_millis(800)), None);

    // 拔线（候选消失）立即清零；随后重新插入必须重新等待完整 800 ms。
    let mut unplug_gate = UsbAttachSettleGate::default_window();
    assert!(matches!(
        unplug_gate.evaluate(t0, Some("/dev/hidraw0"), false, false),
        UsbAttachSettleDecision::Settling { .. }
    ));
    assert_eq!(
        unplug_gate.evaluate(t0 + Duration::from_millis(500), None, false, false),
        UsbAttachSettleDecision::Absent
    );
    assert_eq!(
        unplug_gate.evaluate(
            t0 + Duration::from_millis(600),
            Some("/dev/hidraw0"),
            false,
            false
        ),
        UsbAttachSettleDecision::Settling {
            remaining: Duration::from_millis(800)
        }
    );

    // 切换至不同 USB 路径时同样重置避让计时。
    assert_eq!(
        unplug_gate.evaluate(
            t0 + Duration::from_millis(1_000),
            Some("/dev/hidraw1"),
            false,
            false
        ),
        UsbAttachSettleDecision::Settling {
            remaining: Duration::from_millis(800)
        }
    );
}

#[test]
fn usb_attach_settle_gate_bypasses_when_attached_or_manual() {
    let t0 = Instant::now();
    let mut gate = UsbAttachSettleGate::default_window();

    // 已连接 USB 时零延迟并清零残留状态。
    assert!(matches!(
        gate.evaluate(t0, Some("/dev/hidraw0"), false, false),
        UsbAttachSettleDecision::Settling { .. }
    ));
    assert_eq!(
        gate.evaluate(t0 + Duration::from_millis(10), None, true, false),
        UsbAttachSettleDecision::Ready
    );
    assert_eq!(gate.remaining_at(t0 + Duration::from_millis(10)), None);

    // 用户手动点击重连（bypass_settle=true）立即放行。
    assert!(matches!(
        gate.evaluate(
            t0 + Duration::from_millis(20),
            Some("/dev/hidraw0"),
            false,
            false
        ),
        UsbAttachSettleDecision::Settling { .. }
    ));
    assert_eq!(
        gate.evaluate(
            t0 + Duration::from_millis(25),
            Some("/dev/hidraw0"),
            false,
            true
        ),
        UsbAttachSettleDecision::Ready
    );
    assert_eq!(gate.remaining_at(t0 + Duration::from_millis(25)), None);
}

#[test]
fn compute_next_discovery_poll_interval_shortens_during_settle() {
    let default = Duration::from_millis(3_000);
    assert_eq!(compute_next_discovery_poll_interval(default, None), default);
    assert_eq!(
        compute_next_discovery_poll_interval(default, Some(Duration::from_millis(800))),
        Duration::from_millis(810)
    );
    assert_eq!(
        compute_next_discovery_poll_interval(default, Some(Duration::from_millis(150))),
        Duration::from_millis(160)
    );
    assert_eq!(
        compute_next_discovery_poll_interval(default, Some(Duration::from_millis(5_000))),
        default
    );
}
