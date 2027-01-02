//! W170-B 双链路容灾、非破坏性二次挂载、透明 HID→BLE 命令故障转移与探测快照一次性复用黑盒回归测试。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::time::Duration;

use mm3a_core::error::TransportChannel;
use mm3a_core::{
    ControllerTiming, CoreError, DeviceDiscoverySource, DiscoveredDeviceInfo, DiscoveredTransports,
    DiscoveryTransportKind, Mm3aController, PreGainWritePurpose, ReconnectCoordinator,
    ReconnectOutcome, ReconnectPolicy,
};
use mm3a_protocol::constants::{HID_REPORT_LEN, HID_SNAPSHOT_PAGE_STATUS};
use mm3a_protocol::{
    EqPreset, FilterType, FirmwareTrack, GaiaFeature, HidCommand, InputSource, LedConfig, LedMode,
    MuteAction, PeqBand, PersistenceMode, VolumeCommand, gaia_ops,
};
use mm3a_transport::{
    BleDeviceIdentity, BleTransport, BoxFuture, HidTransport, InMemoryMockTransport,
    PhysicalDeviceIdentity, TransportError,
};

const HID_MODE_HEALTHY: u8 = 0;
const HID_MODE_IO_E00002D6: u8 = 1;
const HID_MODE_TIMEOUT: u8 = 2;
const HID_MODE_DISCONNECTED: u8 = 3;

/// 可动态切换故障模式并统计 `0x26` 快照包次数的可控 HID 模拟传输层。
struct ControllableHid {
    inner: InMemoryMockTransport,
    mode: AtomicU8,
    strip_identity: AtomicBool,
    snapshot_page0_reads: AtomicUsize,
}

impl ControllableHid {
    fn new(track: FirmwareTrack, initial_mode: u8) -> Self {
        Self {
            inner: InMemoryMockTransport::new(track),
            mode: AtomicU8::new(initial_mode),
            strip_identity: AtomicBool::new(false),
            snapshot_page0_reads: AtomicUsize::new(0),
        }
    }

    fn set_mode(&self, mode: u8) {
        self.mode.store(mode, Ordering::Release);
    }

    fn snapshot_page0_read_count(&self) -> usize {
        self.snapshot_page0_reads.load(Ordering::Acquire)
    }
}

impl HidTransport for ControllableHid {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>> {
        let mode = self.mode.load(Ordering::Acquire);
        if mode == HID_MODE_HEALTHY
            && frame[0] == 0x4B
            && frame[1] == 0x80
            && frame[2] == HidCommand::StatusSnapshot.as_u8()
            && frame[4] == HID_SNAPSHOT_PAGE_STATUS
        {
            self.snapshot_page0_reads.fetch_add(1, Ordering::AcqRel);
        }
        Box::pin(async move {
            match mode {
                HID_MODE_IO_E00002D6 => Err(TransportError::Io {
                    message: "HID 写入失败：hidapi error: IOHIDDeviceSetReport failed: (0xE00002D6) (iokit/common) I/O Timeout".to_owned(),
                }),
                HID_MODE_TIMEOUT => Err(TransportError::Timeout { timeout_ms: 5_001 }),
                HID_MODE_DISCONNECTED => Err(TransportError::Disconnected),
                _ => self.inner.write_report(frame).await,
            }
        })
    }

    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
        let mode = self.mode.load(Ordering::Acquire);
        Box::pin(async move {
            match mode {
                HID_MODE_TIMEOUT => Ok(None),
                HID_MODE_DISCONNECTED => Err(TransportError::Disconnected),
                _ => self.inner.read_report(timeout_ms).await,
            }
        })
    }

    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        if self.strip_identity.load(Ordering::Acquire) {
            None
        } else {
            HidTransport::identity(&self.inner)
        }
    }
}

/// 统计 BLE `F31 op 0x07` 紧凑快照往返次数的包装传输层。
struct CountingBle {
    inner: InMemoryMockTransport,
    f31_snapshot_writes: AtomicUsize,
}

impl CountingBle {
    fn new(track: FirmwareTrack) -> Self {
        Self {
            inner: InMemoryMockTransport::new(track),
            f31_snapshot_writes: AtomicUsize::new(0),
        }
    }

    fn f31_snapshot_count(&self) -> usize {
        self.f31_snapshot_writes.load(Ordering::Acquire)
    }
}

impl BleTransport for CountingBle {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        if pdu.len() >= 4
            && pdu[2] == GaiaFeature::UnifiedV2.request_byte()
            && pdu[3] == gaia_ops::F31_GET_COMPACT_SNAPSHOT
        {
            self.f31_snapshot_writes.fetch_add(1, Ordering::AcqRel);
        }
        self.inner.write_gaia(pdu)
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.inner.read_gaia_notification(timeout_ms)
    }

    fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        self.inner.write_ota(data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.inner.read_ota_notification(timeout_ms)
    }

    fn identity(&self) -> Option<&BleDeviceIdentity> {
        BleTransport::identity(&self.inner)
    }

    fn negotiated_mtu(&self) -> usize {
        self.inner.negotiated_mtu()
    }

    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }

    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        self.inner.disconnect()
    }
}

struct DualBundleDiscoverySource {
    hid: Arc<dyn HidTransport>,
    ble: Arc<dyn BleTransport>,
}

impl DeviceDiscoverySource for DualBundleDiscoverySource {
    fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
        let hid = Arc::clone(&self.hid);
        let ble = Arc::clone(&self.ble);
        Box::pin(async move {
            Ok(vec![DiscoveredTransports {
                info: DiscoveredDeviceInfo {
                    unit_key: "dual:mm3a-wedged-hid".to_owned(),
                    transport_kind: DiscoveryTransportKind::Dual,
                    advertised_name: Some("MOONDROP MM3A".to_owned()),
                    hid_available: true,
                    ble_available: true,
                },
                hid: Some(hid),
                ble: Some(ble),
            }])
        })
    }
}

#[tokio::test]
async fn wedged_hid_with_healthy_v2full_ble_fails_over_in_reconnect_and_probe() {
    for wedged_mode in [
        HID_MODE_IO_E00002D6,
        HID_MODE_TIMEOUT,
        HID_MODE_DISCONNECTED,
    ] {
        // 1. ReconnectCoordinator::attach_and_probe 必须仅驱逐僵死 HID、保留健康 BLE 并以 V2Full 连机。
        let wedged_hid = Arc::new(ControllableHid::new(FirmwareTrack::V2Full, wedged_mode));
        let healthy_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Arc::new(Mm3aController::with_timing(
            None,
            None,
            ControllerTiming::fast_for_tests(),
        ));
        let source = Arc::new(DualBundleDiscoverySource {
            hid: wedged_hid.clone(),
            ble: healthy_ble.clone(),
        });
        let coord = ReconnectCoordinator::new(
            ctrl.clone(),
            source,
            ReconnectPolicy {
                wake_settle_ms: 0,
                initial_backoff_ms: 0,
                max_backoff_ms: 0,
                max_attempts: 1,
            },
        );

        let outcome = coord.scan_and_attach_once().await.unwrap().unwrap();
        match outcome {
            ReconnectOutcome::Connected {
                unit_key,
                capabilities,
                ..
            } => {
                assert_eq!(unit_key, "dual:mm3a-wedged-hid");
                assert_eq!(capabilities.track, FirmwareTrack::V2Full);
                assert_eq!(capabilities.max_peq_bands, 18);
                assert_eq!(capabilities.master_vol_max, 100);
            }
            other => panic!("僵死 HID + 健康 BLE 应回落 BLE 连机成功，实际为 {other:?}"),
        }
        assert_eq!(ctrl.transport_status().await, (false, true));
        assert!(healthy_ble.is_connected());
        assert_eq!(
            coord.active_unit_key().as_deref(),
            Some("dual:mm3a-wedged-hid")
        );

        // 2. Mm3aController::probe_capabilities 直接在单次调用内从僵死 HID 回落至健康 BLE。
        let direct_hid = Arc::new(ControllableHid::new(FirmwareTrack::V2Full, wedged_mode));
        let direct_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let direct_ctrl = Mm3aController::with_timing(
            Some(direct_hid),
            Some(direct_ble.clone()),
            ControllerTiming::fast_for_tests(),
        );
        let caps = direct_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(caps.track, FirmwareTrack::V2Full);
        assert_eq!(caps.max_peq_bands, 18);
        assert_eq!(caps.master_vol_max, 100);
        assert_eq!(direct_ctrl.transport_status().await, (false, true));
        assert!(direct_ble.is_connected());
        assert!(!direct_ctrl.needs_capability_probe());
    }
}

#[tokio::test]
async fn hid_identity_rejection_stays_fail_closed_and_never_silently_falls_back_to_ble() {
    let spoofed_hid = Arc::new(ControllableHid::new(
        FirmwareTrack::V2Full,
        HID_MODE_HEALTHY,
    ));
    spoofed_hid.strip_identity.store(true, Ordering::Release);
    let healthy_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(spoofed_hid),
        Some(healthy_ble.clone()),
        ControllerTiming::fast_for_tests(),
    );

    let err = ctrl.probe_capabilities().await.unwrap_err();
    assert!(
        err.is_identity_rejected(),
        "ADR-007 物理身份拒绝必须 Fail-Closed 透传，严禁静默回落 BLE：{err:?}"
    );
    assert!(healthy_ble.is_connected());
}

#[tokio::test]
async fn secondary_attach_hid_on_verified_ble_never_downgrades_capabilities_and_health_gate_works()
{
    let healthy_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        None,
        Some(healthy_ble.clone()),
        ControllerTiming::fast_for_tests(),
    );
    let probed = ctrl.probe_capabilities().await.unwrap();
    assert_eq!(probed.track, FirmwareTrack::V2Full);
    assert_eq!(probed.max_peq_bands, 18);
    assert!(!ctrl.needs_capability_probe());

    // 1. 直接二次挂载僵死 HID（0xE00002D6）：严禁瞬间将 V2Full 抹白回 Stock125。
    let wedged_hid = Arc::new(ControllableHid::new(
        FirmwareTrack::V2Full,
        HID_MODE_IO_E00002D6,
    ));
    ctrl.attach_hid(wedged_hid).await;
    assert_eq!(
        ctrl.track(),
        FirmwareTrack::V2Full,
        "已有已验证 BLE 时 attach_hid 不得将轨道降级闪烁至 Stock125"
    );
    assert_eq!(ctrl.capabilities().max_peq_bands, 18);
    assert!(!ctrl.needs_capability_probe());

    // 按需探测核验新 HID 失败后仅驱逐 HID，BLE 继续保持 V2Full 在线。
    let after_verify = ctrl.probe_capabilities_if_needed().await.unwrap();
    assert_eq!(after_verify.track, FirmwareTrack::V2Full);
    assert_eq!(ctrl.transport_status().await, (false, true));
    assert!(healthy_ble.is_connected());

    // 2. attach_hid_if_healthy 探活拦截僵死 HID：永不挂载进 st.hid、不惊动健康 BLE。
    let wedged_candidate = Arc::new(ControllableHid::new(
        FirmwareTrack::V2Full,
        HID_MODE_TIMEOUT,
    ));
    let promoted_wedged = ctrl.attach_hid_if_healthy(wedged_candidate).await.unwrap();
    assert!(!promoted_wedged);
    assert_eq!(ctrl.transport_status().await, (false, true));
    assert_eq!(ctrl.track(), FirmwareTrack::V2Full);

    // 3. attach_hid_if_healthy 对缺失物理身份的候选 HID 严格 Fail-Closed 报错。
    let spoofed_candidate = Arc::new(ControllableHid::new(
        FirmwareTrack::V2Full,
        HID_MODE_HEALTHY,
    ));
    spoofed_candidate
        .strip_identity
        .store(true, Ordering::Release);
    assert!(
        ctrl.attach_hid_if_healthy(spoofed_candidate)
            .await
            .unwrap_err()
            .is_identity_rejected()
    );
    assert_eq!(ctrl.transport_status().await, (false, true));

    // 4. 健康 HID 通过 attach_hid_if_healthy 正常晋升为双链路且零降级闪烁。
    let healthy_hid = Arc::new(ControllableHid::new(
        FirmwareTrack::V2Full,
        HID_MODE_HEALTHY,
    ));
    let promoted_healthy = ctrl.attach_hid_if_healthy(healthy_hid).await.unwrap();
    assert!(promoted_healthy);
    assert_eq!(ctrl.transport_status().await, (true, true));
    assert_eq!(ctrl.track(), FirmwareTrack::V2Full);
}

/// 构造“先完成双链路探测，随后 HID 在运行期陷入僵死”的控制器。
async fn setup_wedged_after_probe(
    track: FirmwareTrack,
    wedged_mode: u8,
) -> (
    Mm3aController,
    Arc<ControllableHid>,
    Arc<InMemoryMockTransport>,
) {
    let hid = Arc::new(ControllableHid::new(track, HID_MODE_HEALTHY));
    let ble = Arc::new(InMemoryMockTransport::new(track));
    ble.set_input_source_for_test(InputSource::Bluetooth);
    let ctrl = Mm3aController::with_timing(
        Some(hid.clone()),
        Some(ble.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl.probe_capabilities().await.unwrap();
    // 先消费一次性探测快照，确保后续测试的是真实命令执行路径。
    let _ = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    hid.set_mode(wedged_mode);
    (ctrl, hid, ble)
}

#[tokio::test]
async fn reconnect_coordinator_selectively_evicts_colliding_hid_and_connects_over_ble() {
    let colliding_hid = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let mut wrong_reply = [0_u8; HID_REPORT_LEN];
    wrong_reply[..6].copy_from_slice(&[0x4B, 0x80, 0x23, 0x02, 0x00, 0xFF]);
    colliding_hid.inject_hid_collision(HidCommand::StatusSnapshot.as_u8(), wrong_reply);
    let healthy_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));

    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let source = Arc::new(DualBundleDiscoverySource {
        hid: colliding_hid,
        ble: healthy_ble.clone(),
    });
    let coord = ReconnectCoordinator::new(
        ctrl.clone(),
        source,
        ReconnectPolicy {
            wake_settle_ms: 0,
            initial_backoff_ms: 0,
            max_backoff_ms: 0,
            max_attempts: 1,
        },
    );

    let outcome = coord.scan_and_attach_once().await.unwrap().unwrap();
    assert!(matches!(
        outcome,
        ReconnectOutcome::Connected {
            capabilities,
            ..
        } if capabilities.track == FirmwareTrack::V2Full
    ));
    assert_eq!(ctrl.transport_status().await, (false, true));
    assert!(healthy_ble.is_connected());
}

#[tokio::test]
async fn dual_link_commands_fail_over_transparently_from_wedged_hid_to_ble() {
    // 1. read_device_snapshot / apply_volume_command / read_vu_telemetry 透明回落 BLE。
    let (ctrl, _, ble) =
        setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    let snap = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    assert_eq!(snap.track, FirmwareTrack::V2Full);
    assert_eq!(ctrl.transport_status().await, (false, true));
    assert!(ble.is_connected());

    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    let (vol, muted) = ctrl
        .apply_volume_command(VolumeCommand::Absolute {
            level: 42,
            mute: MuteAction::Unmute,
            persistence: PersistenceMode::Temporary,
        })
        .await
        .unwrap();
    assert_eq!((vol, muted), (42, false));
    assert_eq!(ctrl.transport_status().await, (false, true));

    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_TIMEOUT).await;
    assert_eq!(
        ctrl.read_vu_telemetry().await.unwrap().sample_rate_hz,
        Some(96_000)
    );
    assert_eq!(ctrl.transport_status().await, (false, true));

    // 2. PEQ 读/写与 EQ 预设切换透明回落 BLE。
    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    assert_eq!(ctrl.read_all_peq_bands().await.unwrap().len(), 18);
    assert_eq!(ctrl.transport_status().await, (false, true));

    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    let test_bands = vec![PeqBand {
        index: 0,
        freq_hz: 120,
        q: 1.0,
        gain_db: 2.0,
        filter_type: FilterType::Peaking,
    }];
    assert!(
        ctrl.apply_peq_bands(&test_bands, 48_000.0, false)
            .await
            .unwrap()
            <= 0.0
    );
    assert_eq!(ctrl.transport_status().await, (false, true));

    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    ctrl.set_eq_preset(EqPreset::Music).await.unwrap();
    assert_eq!(ctrl.transport_status().await, (false, true));

    // 3. 设备配置（LED / AutoSleep / LR Balance / MonoDownmix / BT GameMode）透明回落 BLE。
    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    ctrl.set_led_config(&LedConfig::from_mode(
        LedMode::CustomRgb,
        128,
        [0x11, 0x22, 0x33],
        false,
    ))
    .await
    .unwrap();
    assert_eq!(ctrl.transport_status().await, (false, true));

    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    ctrl.set_auto_sleep(true).await.unwrap();
    assert_eq!(ctrl.transport_status().await, (false, true));

    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    let (l, r) = ctrl.set_lr_balance(-1.0, -0.5, false).await.unwrap();
    assert!((l - (-1.0)).abs() < 1e-4 && (r - (-0.5)).abs() < 1e-4);
    assert_eq!(ctrl.transport_status().await, (false, true));

    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    assert!(ctrl.set_mono_downmix(true).await.unwrap());
    assert_eq!(ctrl.transport_status().await, (false, true));

    let (ctrl, _, _) = setup_wedged_after_probe(FirmwareTrack::V2Full, HID_MODE_IO_E00002D6).await;
    assert!(ctrl.set_bt_game_mode(true).await.unwrap().0);
    assert_eq!(ctrl.transport_status().await, (false, true));
}

#[tokio::test]
async fn usb_only_commands_fail_closed_when_hid_wedged_and_preserve_healthy_ble() {
    let (ctrl, _, ble) =
        setup_wedged_after_probe(FirmwareTrack::V2Debug, HID_MODE_IO_E00002D6).await;

    let pg_err = ctrl
        .set_pre_gain_db(-3.0, PreGainWritePurpose::InteractiveVolume)
        .await
        .unwrap_err();
    assert_eq!(pg_err.transport_channel(), Some(TransportChannel::Hid));
    assert!(ble.is_connected());

    let off_err = ctrl.set_off_timer(true, 15).await.unwrap_err();
    assert_eq!(off_err.transport_channel(), Some(TransportChannel::Hid));
    assert!(ble.is_connected());

    let dbg_err = ctrl.debug_agent_status().await.unwrap_err();
    assert_eq!(dbg_err.transport_channel(), Some(TransportChannel::Hid));
    assert!(ble.is_connected());

    let lr_temp_err = ctrl
        .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
        .await
        .unwrap_err();
    assert_eq!(lr_temp_err.transport_channel(), Some(TransportChannel::Hid));
    assert!(ble.is_connected());
}

#[tokio::test(start_paused = true)]
async fn one_shot_probed_snapshot_reuse_avoids_duplicate_startup_io_and_invalidates_on_second_read_write_or_expiry()
 {
    // 1. USB V2Full 探测后紧接 read_device_snapshot：复用一次性快照，零重复 HID 0x26 page=0。
    let usb_hid = Arc::new(ControllableHid::new(
        FirmwareTrack::V2Full,
        HID_MODE_HEALTHY,
    ));
    let usb_ctrl = Mm3aController::with_timing(
        Some(usb_hid.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    usb_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(usb_hid.snapshot_page0_read_count(), 1);

    let first_snap = usb_ctrl
        .read_device_snapshot("1.2.5-v2-full")
        .await
        .unwrap();
    assert_eq!(first_snap.track, FirmwareTrack::V2Full);
    assert_eq!(
        usb_hid.snapshot_page0_read_count(),
        1,
        "首次 read_device_snapshot 必须消费一次性探测快照，禁止重复发送 HID 0x26 page=0"
    );

    // 第二次读取必须走实机查询（缓存已消费清空）。
    let _second_snap = usb_ctrl
        .read_device_snapshot("1.2.5-v2-full")
        .await
        .unwrap();
    assert_eq!(usb_hid.snapshot_page0_read_count(), 2);

    // 任意写命令必须立即失效一次性探测快照，确保读回反映最新硬件状态。
    usb_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(usb_hid.snapshot_page0_read_count(), 3);
    usb_ctrl.set_master_volume(55, Some(false)).await.unwrap();
    let after_write = usb_ctrl
        .read_device_snapshot("1.2.5-v2-full")
        .await
        .unwrap();
    assert_eq!(after_write.master_volume, 55);
    assert_eq!(
        usb_hid.snapshot_page0_read_count(),
        4,
        "写命令之后必须失效一次性探测快照并实查硬件"
    );

    // 超过 1,500 ms 保鲜窗口后必须自动过期并实查硬件。
    usb_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(usb_hid.snapshot_page0_read_count(), 5);
    tokio::time::advance(Duration::from_millis(1_600)).await;
    let _after_expiry = usb_ctrl
        .read_device_snapshot("1.2.5-v2-full")
        .await
        .unwrap();
    assert_eq!(
        usb_hid.snapshot_page0_read_count(),
        6,
        "超过 1,500 ms 后一次性探测快照必须过期并重新查询硬件"
    );

    // 2. 纯 BLE V2Full 探测后紧接 read_device_snapshot：跳过重复 F31 op 0x07 往返。
    let ble = Arc::new(CountingBle::new(FirmwareTrack::V2Full));
    let ble_ctrl =
        Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::fast_for_tests());
    ble_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(ble.f31_snapshot_count(), 1);

    let ble_first = ble_ctrl
        .read_device_snapshot("1.2.5-v2-full")
        .await
        .unwrap();
    assert_eq!(ble_first.track, FirmwareTrack::V2Full);
    assert_eq!(
        ble.f31_snapshot_count(),
        1,
        "纯 BLE 首次 read_device_snapshot 必须消费探测期 F31 op 0x07 快照，禁止重复往返"
    );

    let _ble_second = ble_ctrl
        .read_device_snapshot("1.2.5-v2-full")
        .await
        .unwrap();
    assert_eq!(ble.f31_snapshot_count(), 2);

    // 写命令同样使 BLE 一次性探测快照立即失效。
    ble_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(ble.f31_snapshot_count(), 3);
    let (vol, _) = ble_ctrl
        .apply_volume_command(VolumeCommand::Absolute {
            level: 66,
            mute: MuteAction::Unmute,
            persistence: PersistenceMode::Temporary,
        })
        .await
        .unwrap();
    assert_eq!(vol, 66);
    let ble_after_write = ble_ctrl
        .read_device_snapshot("1.2.5-v2-full")
        .await
        .unwrap();
    assert_eq!(ble_after_write.master_volume, 66);
    assert_eq!(ble.f31_snapshot_count(), 4);
}
