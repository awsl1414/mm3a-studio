//! 能力探测、身份门控、代际围栏与冷启动去重测试。

use std::sync::Arc;
use std::sync::atomic::Ordering;

use mm3a_protocol::constants::HID_REPORT_LEN;
use mm3a_protocol::{FirmwareTrack, HidCommand};
use mm3a_transport::{IdentityRejection, InMemoryMockTransport, TransportError};

use crate::*;

#[tokio::test]
async fn probes_all_four_tracks_over_usb_and_pure_ble() {
    for expected in [
        FirmwareTrack::Stock125,
        FirmwareTrack::V2Lite,
        FirmwareTrack::V2Full,
        FirmwareTrack::V2Debug,
    ] {
        // USB + BLE 拓扑
        let usb_mock = Arc::new(InMemoryMockTransport::new(expected));
        let usb_ctrl = Mm3aController::with_timing(
            Some(usb_mock.clone()),
            Some(usb_mock),
            ControllerTiming::fast_for_tests(),
        );
        let usb_caps = usb_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(usb_caps.track, expected);

        // 纯 BLE 拓扑（iOS / 无线模式，无 USB HID）
        let ble_mock = Arc::new(InMemoryMockTransport::new(expected));
        let ble_ctrl =
            Mm3aController::with_timing(None, Some(ble_mock), ControllerTiming::fast_for_tests());
        let ble_caps = ble_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(ble_caps.track, expected);
    }
}

#[tokio::test]
async fn identity_none_is_strictly_rejected_fail_closed() {
    let no_hid_id =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_hid_identity(None));
    let hid_ctrl =
        Mm3aController::with_timing(Some(no_hid_id), None, ControllerTiming::fast_for_tests());
    assert!(matches!(
        hid_ctrl.probe_capabilities().await,
        Err(CoreError::Transport(TransportError::IdentityRejected(
            IdentityRejection::MissingIdentity
        )))
    ));

    let no_ble_id =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_ble_identity(None));
    let ble_ctrl =
        Mm3aController::with_timing(None, Some(no_ble_id), ControllerTiming::fast_for_tests());
    assert!(matches!(
        ble_ctrl.probe_capabilities().await,
        Err(CoreError::Transport(TransportError::IdentityRejected(
            IdentityRejection::MissingIdentity
        )))
    ));
}

#[tokio::test]
async fn activation_fence_blocks_stale_generation_after_sleep_and_reactivate() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        ControllerTiming::fast_for_tests(),
    );
    let gen1 = ctrl.session_generation();
    ctrl.probe_capabilities().await.unwrap();

    // 模拟休眠：围栏失活并推进代际。
    ctrl.invalidate_for_sleep();
    assert!(matches!(
        ctrl.set_pre_gain_db(-2.0, PreGainWritePurpose::InteractiveVolume)
            .await,
        Err(CoreError::StaleGeneration { .. })
    ));

    // 唤醒后重新激活：新代际恢复正常，但旧代际 gen1 仍被拒绝。
    let gen3 = ctrl.reactivate();
    assert_ne!(gen1, gen3);
    ctrl.set_pre_gain_db(-2.0, PreGainWritePurpose::InteractiveVolume)
        .await
        .unwrap();
    assert!(matches!(
        ctrl.set_pre_gain_db_with_generation(gen1, -3.0, PreGainWritePurpose::InteractiveVolume)
            .await,
        Err(CoreError::StaleGeneration { .. })
    ));
}

#[tokio::test]
async fn webhid_command_collision_returns_explicit_error_instead_of_silent_downgrade() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let mut wrong_reply = [0_u8; HID_REPORT_LEN];
    wrong_reply[..6].copy_from_slice(&[0x4B, 0x80, 0x23, 0x02, 0x00, 0xFF]);
    // 在查询 0x26 快照时注入浏览器 WebHID 串包（返回 0x23 响应）。
    mock.inject_hid_collision(HidCommand::StatusSnapshot.as_u8(), wrong_reply);

    let ctrl = Mm3aController::with_timing(Some(mock), None, ControllerTiming::fast_for_tests());
    assert!(matches!(
        ctrl.probe_capabilities().await,
        Err(CoreError::HidCommandCollision {
            expected: 0x26,
            actual: 0x23
        })
    ));
}

#[tokio::test]
async fn cold_start_usb_probe_dedups_concurrent_and_ble_supplement_but_reprobes_after_hotplug() {
    use std::sync::atomic::AtomicUsize;

    use mm3a_transport::{BoxFuture, HidTransport, PhysicalDeviceIdentity};

    struct CountingHidTransport {
        inner: InMemoryMockTransport,
        fw_version_reads: AtomicUsize,
    }

    impl CountingHidTransport {
        fn new(track: FirmwareTrack) -> Self {
            Self {
                inner: InMemoryMockTransport::new(track),
                fw_version_reads: AtomicUsize::new(0),
            }
        }

        fn probe_count(&self) -> usize {
            self.fw_version_reads.load(Ordering::Acquire)
        }
    }

    impl HidTransport for CountingHidTransport {
        fn write_report<'a>(
            &'a self,
            frame: &'a [u8; HID_REPORT_LEN],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            if frame[0] == 0x4B && frame[2] == HidCommand::FirmwareVersion as u8 {
                self.fw_version_reads.fetch_add(1, Ordering::AcqRel);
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

    let hid1 = Arc::new(CountingHidTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(hid1.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    ));

    // 1. 冷启动并发调用 probe_capabilities_if_needed：锁内双重检查仅执行 1 次 USB 探测。
    let (c1, c2) = tokio::join!(
        ctrl.probe_capabilities_if_needed(),
        ctrl.probe_capabilities_if_needed()
    );
    assert_eq!(c1.unwrap().track, FirmwareTrack::V2Full);
    assert_eq!(c2.unwrap().track, FirmwareTrack::V2Full);
    assert_eq!(hid1.probe_count(), 1, "并发冷启探测必须严格去重为 1 次");
    assert!(!ctrl.needs_capability_probe());

    // 2. 双链路补挂 BLE 与后续卸载 BLE：USB 句柄未变，严禁重复打断重探 USB 轨道。
    let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    ctrl.attach_ble(ble).await;
    assert!(
        !ctrl.needs_capability_probe(),
        "已有已探测 USB 句柄时补挂 BLE 不得标记能力失效"
    );
    let after_ble = ctrl.probe_capabilities_if_needed().await.unwrap();
    assert_eq!(after_ble.track, FirmwareTrack::V2Full);
    assert_eq!(hid1.probe_count(), 1, "BLE 补链后不得重复执行 USB 探测");

    ctrl.detach_ble().await;
    assert!(!ctrl.needs_capability_probe());
    let _ = ctrl.probe_capabilities_if_needed().await.unwrap();
    assert_eq!(hid1.probe_count(), 1);

    // 3. 系统休眠唤醒后必须重新探测，绝不盲信休眠前缓存。
    ctrl.invalidate_for_sleep();
    assert!(ctrl.needs_capability_probe());
    let _ = ctrl.reactivate();
    let _ = ctrl.probe_capabilities_if_needed().await.unwrap();
    assert_eq!(hid1.probe_count(), 2, "休眠唤醒后必须重新执行 1 次探测");

    // 4. 物理热插拔 / 重启升级固件轨道后（detach_hid -> attach_hid）必须重探新句柄，绝不读脏缓存。
    ctrl.detach_hid().await;
    assert!(ctrl.needs_capability_probe());
    let hid2 = Arc::new(CountingHidTransport::new(FirmwareTrack::V2Debug));
    ctrl.attach_hid(hid2.clone()).await;
    assert!(ctrl.needs_capability_probe());
    let upgraded = ctrl.probe_capabilities_if_needed().await.unwrap();
    assert_eq!(upgraded.track, FirmwareTrack::V2Debug);
    assert_eq!(hid2.probe_count(), 1);
}

struct DropAfterF31CompactBleTransport {
    inner: InMemoryMockTransport,
    connected: std::sync::atomic::AtomicBool,
    disconnect_calls: std::sync::atomic::AtomicUsize,
    arm_drop_on_next_read: std::sync::atomic::AtomicBool,
}

impl DropAfterF31CompactBleTransport {
    fn new() -> Self {
        let inner = InMemoryMockTransport::new(FirmwareTrack::V2Full);
        inner.set_input_source_for_test(mm3a_protocol::InputSource::Usb);
        Self {
            inner,
            connected: std::sync::atomic::AtomicBool::new(true),
            disconnect_calls: std::sync::atomic::AtomicUsize::new(0),
            arm_drop_on_next_read: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

impl mm3a_transport::BleTransport for DropAfterF31CompactBleTransport {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        if pdu.len() >= 4
            && pdu[2] == mm3a_protocol::GaiaFeature::UnifiedV2.request_byte()
            && pdu[3] == mm3a_protocol::gaia_ops::F31_GET_COMPACT_SNAPSHOT
        {
            self.arm_drop_on_next_read
                .store(true, std::sync::atomic::Ordering::Release);
        }
        mm3a_transport::BleTransport::write_gaia(&self.inner, pdu)
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        Box::pin(async move {
            let res =
                mm3a_transport::BleTransport::read_gaia_notification(&self.inner, timeout_ms).await;
            if matches!(res, Ok(Some(_)))
                && self
                    .arm_drop_on_next_read
                    .swap(false, std::sync::atomic::Ordering::AcqRel)
            {
                // 模拟最后一条响应刚返回后底层 BLE 句柄已断连，但上层操作仍返回 Ok。
                self.connected
                    .store(false, std::sync::atomic::Ordering::Release);
            }
            res
        })
    }

    fn write_ota<'a>(
        &'a self,
        data: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        self.inner.write_ota(data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        self.inner.read_ota_notification(timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
        mm3a_transport::BleTransport::identity(&self.inner)
    }

    fn negotiated_mtu(&self) -> usize {
        mm3a_transport::BleTransport::negotiated_mtu(&self.inner)
    }

    fn is_connected(&self) -> bool {
        self.connected.load(std::sync::atomic::Ordering::Acquire)
    }

    fn disconnect(
        &self,
    ) -> mm3a_transport::BoxFuture<'_, Result<(), mm3a_transport::TransportError>> {
        self.disconnect_calls
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        self.connected
            .store(false, std::sync::atomic::Ordering::Release);
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn finish_ble_op_evicts_dead_ble_handle_even_on_ok() {
    use std::sync::atomic::Ordering;

    let ble = Arc::new(DropAfterF31CompactBleTransport::new());
    let ctrl =
        Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::fast_for_tests());

    let caps = ctrl.probe_capabilities().await.unwrap();
    assert_eq!(caps.track, FirmwareTrack::V2Full);
    assert_eq!(
        ctrl.transport_status().await,
        (false, false),
        "finish_ble_op 即使在 Ok(_) 路径也必须驱逐已断开的 BLE 句柄"
    );
    assert_eq!(
        ble.disconnect_calls.load(Ordering::Acquire),
        1,
        "被驱逐的失效 BLE 句柄必须调用一次幂等 disconnect() 释放资源"
    );
    let next_err = ctrl.probe_capabilities().await.unwrap_err();
    assert!(
        matches!(next_err, CoreError::NoTransportConnected),
        "陈旧断连 BLE 句柄不得继续滞留于 st.ble，实际错误：{next_err:?}"
    );
}

#[tokio::test]
async fn probe_ble_build_rev_if_unverified_resolves_after_bt_switch_and_caches() {
    use mm3a_protocol::InputSource;

    // 1. 纯 BLE 在 USB 非蓝牙背景态初始化探测 -> firmware_build_rev 必须为 None。
    for (rev, expected_rev) in [(0u16, 0u16), (2u16, 2u16)] {
        let ble = Arc::new(
            InMemoryMockTransport::new(FirmwareTrack::V2Full).with_firmware_build_rev(rev),
        );
        ble.set_input_source_for_test(InputSource::Usb);
        let ctrl = Mm3aController::with_timing(
            None,
            Some(ble.clone()),
            ControllerTiming::fast_for_tests(),
        );
        let caps = ctrl.probe_capabilities().await.unwrap();
        assert_eq!(caps.track, FirmwareTrack::V2Full);
        assert_eq!(caps.firmware_build_rev, None);

        // 非蓝牙源下补探必须安全跳过，不发 F23 op 0x03，维持 None。
        assert_eq!(
            ctrl.probe_ble_build_rev_if_unverified(Some(InputSource::Usb))
                .await
                .unwrap(),
            None
        );
        assert_eq!(ctrl.capabilities().firmware_build_rev, None);

        // 切至蓝牙输入源后首次补探应精确解析并写回能力缓存。
        ble.set_input_source_for_test(InputSource::Bluetooth);
        assert_eq!(
            ctrl.probe_ble_build_rev_if_unverified(Some(InputSource::Bluetooth))
                .await
                .unwrap(),
            Some(expected_rev)
        );
        assert_eq!(ctrl.capabilities().firmware_build_rev, Some(expected_rev));

        // 已核验后再次调用直接命中缓存，即便传入非蓝牙源也返回已缓存修订号。
        assert_eq!(
            ctrl.probe_ble_build_rev_if_unverified(Some(InputSource::Usb))
                .await
                .unwrap(),
            Some(expected_rev)
        );
    }

    // 2. Stock125 恒返回 None，绝不伪造 v2 构建号。
    let stock_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl =
        Mm3aController::with_timing(None, Some(stock_ble), ControllerTiming::fast_for_tests());
    let _ = stock_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(
        stock_ctrl
            .probe_ble_build_rev_if_unverified(Some(InputSource::Bluetooth))
            .await
            .unwrap(),
        None
    );

    // 3. 纯 BLE 背景态后热插拔挂载健康 USB HID -> 即使仍在 USB 源也可通过 HID 0x26 page=1 核验修订号。
    let ble_usb =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_firmware_build_rev(2));
    ble_usb.set_input_source_for_test(InputSource::Usb);
    let dual_ctrl =
        Mm3aController::with_timing(None, Some(ble_usb), ControllerTiming::fast_for_tests());
    assert_eq!(
        dual_ctrl
            .probe_capabilities()
            .await
            .unwrap()
            .firmware_build_rev,
        None
    );
    let hid =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_firmware_build_rev(2));
    dual_ctrl.attach_hid(hid).await;
    assert_eq!(
        dual_ctrl
            .probe_ble_build_rev_if_unverified(Some(InputSource::Usb))
            .await
            .unwrap(),
        Some(2)
    );
    assert_eq!(dual_ctrl.capabilities().firmware_build_rev, Some(2));
}
