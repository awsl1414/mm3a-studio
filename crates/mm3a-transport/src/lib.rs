//! 跨平台对象安全传输抽象、两级 Fail-Closed 物理身份校验、休眠/唤醒 `ActivationFence` 与确定性 `mock` 仿真层。

pub mod fence;
pub mod identity;
#[cfg(feature = "mock")]
pub mod mock;
#[cfg(feature = "native-ble")]
pub mod native_ble;
#[cfg(feature = "native-hid")]
pub mod native_hid;
pub mod traits;

pub use fence::{ActivationFence, DeactivateOutcome, FenceState};
pub use identity::{
    BleDeviceIdentity, IdentityRejection, PhysicalDeviceIdentity, is_placeholder_serial,
};
#[cfg(feature = "mock")]
pub use mock::InMemoryMockTransport;
#[cfg(feature = "native-ble")]
pub use native_ble::{
    BLE_MIN_ATT_MTU, DiscoveredBlePeripheral, NativeBleTransport, effective_ble_mtu,
    filter_mm3a_ble_services, list_ble_adapters, scan_mm3a_ble_peripherals,
};
#[cfg(feature = "native-hid")]
pub use native_hid::{
    DiscoveredHidDevice, EnumeratedHidDevice, NativeHidTransport, discover_mm3a_hid_devices,
    enumerate_mm3a_hid_devices, normalize_linux_sysfs_usb_ancestor,
    normalize_macos_iokit_usb_ancestor, normalize_windows_setupapi_usb_ancestor,
    report_descriptor_has_report_4b, resolve_hid_usb_ancestor_path,
};
pub use traits::{BleTransport, BoxFuture, GaiaTransport, HidTransport, TransportError};

#[cfg(test)]
mod tests {
    use mm3a_protocol::constants::{GAIA_SERVICE_UUID, OTA_SERVICE_UUID, USB_PID, USB_VID};

    use super::*;

    #[test]
    fn two_level_usb_identity_gate_is_strictly_fail_closed() {
        // 伪造名称包含 "MOONDROP MM3A" 但缺少 VID/PID 时必须拒收。
        let spoofed_name_only = PhysicalDeviceIdentity {
            usb_vid: None,
            usb_pid: None,
            hid_usb_ancestor_path: None,
            audio_usb_ancestor_path: None,
            hid_has_report_4b: true,
            usb_serial: None,
            ble_address: None,
            advertised_name: Some("MOONDROP MM3A".to_owned()),
        };
        assert_eq!(
            spoofed_name_only.verify_usb_device_fail_closed(),
            Err(IdentityRejection::MissingUsbVidPid)
        );

        // 第一级门控允许当前默认音频输出为其他设备（例如耳机），仅校验设备级 HID 物理路径。
        let non_default_audio_output = PhysicalDeviceIdentity {
            usb_vid: Some(USB_VID),
            usb_pid: Some(USB_PID),
            hid_usb_ancestor_path: Some("IOService:/usb/hub1/port1".to_owned()),
            audio_usb_ancestor_path: Some("IOService:/usb/hub1/port2".to_owned()),
            hid_has_report_4b: true,
            usb_serial: Some("SN1234567890".to_owned()),
            ble_address: None,
            advertised_name: Some("MOONDROP MM3A".to_owned()),
        };
        assert_eq!(
            non_default_audio_output.verify_usb_device_fail_closed(),
            Ok(())
        );
        // 第二级门控（系统音量键拦截）拒绝音频输出与 HID 祖先不一致。
        assert!(matches!(
            non_default_audio_output.verify_audio_output_ancestor_match(),
            Err(IdentityRejection::AncestorMismatch { .. })
        ));

        let matched = PhysicalDeviceIdentity {
            audio_usb_ancestor_path: Some("IOService:/usb/hub1/port1".to_owned()),
            ..non_default_audio_output
        };
        assert_eq!(matched.verify_audio_output_ancestor_match(), Ok(()));
        // 占位序列号 SN1234567890 不能作为唯一标识，必须回退到物理 USB 路径。
        assert_eq!(
            matched.unique_unit_key().unwrap(),
            "usb-path:IOService:/usb/hub1/port1"
        );
    }

    #[test]
    fn ble_identity_gate_rejects_name_only_spoofing_and_placeholders() {
        let name_only = BleDeviceIdentity {
            peripheral_id: Some("AA:BB:CC:DD:EE:11".to_owned()),
            service_uuids: vec!["00001800-0000-1000-8000-00805f9b34fb".to_owned()],
            advertised_name: Some("MOONDROP MM3A".to_owned()),
            reported_serial: None,
        };
        assert_eq!(
            name_only.verify_ble_fail_closed(),
            Err(IdentityRejection::MissingTargetGattService)
        );

        let missing_id = BleDeviceIdentity {
            peripheral_id: None,
            service_uuids: vec![GAIA_SERVICE_UUID.to_owned()],
            advertised_name: Some("MOONDROP MM3A".to_owned()),
            reported_serial: None,
        };
        assert_eq!(
            missing_id.verify_ble_fail_closed(),
            Err(IdentityRejection::MissingBlePeripheralId)
        );

        let placeholder_id = BleDeviceIdentity {
            peripheral_id: Some("ABCDEF0123456789".to_owned()),
            service_uuids: vec![GAIA_SERVICE_UUID.to_owned()],
            advertised_name: Some("MOONDROP MM3A".to_owned()),
            reported_serial: None,
        };
        assert!(matches!(
            placeholder_id.verify_ble_fail_closed(),
            Err(IdentityRejection::PlaceholderSerial { .. })
        ));

        let valid = BleDeviceIdentity {
            peripheral_id: Some("AA:BB:CC:DD:EE:11".to_owned()),
            service_uuids: vec![OTA_SERVICE_UUID.to_owned()],
            advertised_name: None,
            reported_serial: Some("SN1234567890".to_owned()),
        };
        assert_eq!(valid.verify_ble_fail_closed(), Ok(()));
        assert_eq!(valid.unique_unit_key().unwrap(), "ble:AA:BB:CC:DD:EE:11");
    }

    #[test]
    fn activation_fence_deactivate_is_idempotent_on_inactive_state() {
        let fence = ActivationFence::new();
        assert_eq!(
            fence.deactivate(0),
            DeactivateOutcome::AlreadyInactive {
                current_generation: 0
            }
        );

        let g1 = fence.activate();
        assert_eq!(g1, 1);
        assert!(fence.is_live(g1));

        let sleep_gen = fence.invalidate_for_sleep();
        assert_eq!(sleep_gen, 2);
        assert!(!fence.is_live(g1));
        assert_eq!(
            fence.deactivate(g1),
            DeactivateOutcome::AlreadyInactive {
                current_generation: 2
            }
        );

        let g3 = fence.activate();
        assert_eq!(g3, 3);
        assert!(fence.is_live(g3));

        assert_eq!(
            fence.deactivate(g1),
            DeactivateOutcome::StaleGeneration {
                expected: g1,
                current_generation: g3
            }
        );
        assert!(fence.is_live(g3));

        assert_eq!(
            fence.deactivate(g3),
            DeactivateOutcome::Deactivated { generation: g3 }
        );
        assert_eq!(
            fence.deactivate(g3),
            DeactivateOutcome::AlreadyInactive {
                current_generation: g3
            }
        );
    }

    #[cfg(feature = "mock")]
    #[tokio::test]
    async fn object_safe_traits_and_mock_transport_drain_stale_reports() {
        use std::sync::Arc;

        use mm3a_protocol::FirmwareTrack;
        use mm3a_protocol::constants::HID_REPORT_LEN;

        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let hid: Arc<dyn HidTransport> = mock.clone();
        let ble: Arc<dyn BleTransport> = mock.clone();
        let gaia: Arc<dyn GaiaTransport> = mock.clone();

        for _ in 0..5 {
            mock.push_stale_hid_report([0x4B; HID_REPORT_LEN]);
        }
        let drained = hid.drain_stale_reports(64).await.unwrap();
        assert_eq!(drained, 5);
        assert_eq!(hid.read_report(0).await.unwrap(), None);
        assert_eq!(ble.negotiated_mtu(), 247);
        assert_eq!(gaia.max_rx_payload_len(), 20);
    }

    #[cfg(feature = "mock")]
    #[tokio::test]
    async fn mock_transport_simulates_v21_hid_0x3b_0x3c_0x3d_and_f31() {
        use mm3a_protocol::{FirmwareTrack, gaia, hid};

        let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);

        // HID 0x3C 游戏模式与一拖二（强制关闭 LDAC）
        mock.write_report(&hid::encode_bt_game_mode_write(true).unwrap())
            .await
            .unwrap();
        mock.write_report(&hid::encode_bt_game_mode_read().unwrap())
            .await
            .unwrap();
        let gm_rsp = mock.read_report(100).await.unwrap().unwrap();
        assert_eq!(
            hid::decode_bt_game_mode_response(&gm_rsp).unwrap(),
            (true, 60)
        );

        mock.write_report(&hid::encode_bt_enter_pairing().unwrap())
            .await
            .unwrap();
        mock.write_report(&hid::encode_bt_clear_pdl().unwrap())
            .await
            .unwrap();
        assert_eq!(mock.bt_pairing_trigger_count(), 1);
        assert_eq!(mock.bt_pdl_clear_count(), 1);

        mock.write_report(&hid::encode_bt_multipoint_labs_write(true, true).unwrap())
            .await
            .unwrap();
        mock.write_report(&hid::encode_bt_multipoint_labs_read().unwrap())
            .await
            .unwrap();
        let mp_rsp = mock.read_report(100).await.unwrap().unwrap();
        assert_eq!(
            hid::decode_bt_multipoint_labs_response(&mp_rsp).unwrap(),
            (true, true)
        );

        // HID 0x3B VU 遥测应反映游戏模式=true、link_count=2、LDAC 关闭
        mock.write_report(&hid::encode_vu_telemetry_v21_read().unwrap())
            .await
            .unwrap();
        let vu_rsp = mock.read_report(100).await.unwrap().unwrap();
        let vu = hid::decode_vu_telemetry_v21_response(&vu_rsp).unwrap();
        assert_eq!(vu.bt_game_mode, Some(true));
        assert_eq!(vu.bt_latency_ms, Some(60));
        assert_eq!(vu.bt_link_count, Some(2));
        assert_eq!(vu.bt_codec, Some(2)); // AAC

        // HID 0x3D 0.05 dB L/R 平衡与一键单声道
        mock.write_report(&hid::encode_lr_balance_write(-1.5, -0.25, true).unwrap())
            .await
            .unwrap();
        mock.write_report(&hid::encode_lr_balance_read().unwrap())
            .await
            .unwrap();
        let bal_rsp = mock.read_report(100).await.unwrap().unwrap();
        let (l_db, r_db) = hid::decode_lr_balance_response(&bal_rsp).unwrap();
        assert!((l_db - (-1.5)).abs() < 1e-4);
        assert!((r_db - (-0.25)).abs() < 1e-4);

        mock.write_report(&hid::encode_mono_downmix_write(true).unwrap())
            .await
            .unwrap();
        mock.write_report(&hid::encode_mono_downmix_read().unwrap())
            .await
            .unwrap();
        let mono_rsp = mock.read_report(100).await.unwrap().unwrap();
        assert!(hid::decode_mono_downmix_response(&mono_rsp).unwrap());

        // GAIA F31 op 0x0A..0x0F 往返
        GaiaTransport::write_gaia(&mock, &gaia::f31_get_vu_telemetry())
            .await
            .unwrap();
        let f31_vu = GaiaTransport::read_gaia_notification(&mock, 100)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(gaia::decode_f31_vu_telemetry_response(&f31_vu).unwrap(), vu);

        GaiaTransport::write_gaia(&mock, &gaia::f31_set_mono_downmix(false).unwrap())
            .await
            .unwrap();
        let f31_mono = GaiaTransport::read_gaia_notification(&mock, 100)
            .await
            .unwrap()
            .unwrap();
        assert!(!gaia::decode_f31_mono_downmix_response(&f31_mono).unwrap());
    }

    #[cfg(feature = "native-hid")]
    #[test]
    fn native_hid_report_descriptor_parser_and_usb_ancestor_normalizers() {
        // 合法 MM3A 风格报告描述符：Usage Page (0x008C), Usage (0x01), Collection, Report ID (0x4B), Input, End Collection
        let valid_desc = [
            0x06, 0x8C, 0x00, // Usage Page (0x008C)
            0x09, 0x01, // Usage (0x01)
            0xA1, 0x01, // Collection (Application)
            0x85, 0x4B, // Report ID (0x4B)
            0x15, 0x00, // Logical Minimum (0)
            0x26, 0xFF, 0x00, // Logical Maximum (255)
            0x75, 0x08, // Report Size (8)
            0x95, 0x3F, // Report Count (63)
            0x81, 0x02, // Input (Data,Var,Abs)
            0xC0, // End Collection
        ];
        assert!(report_descriptor_has_report_4b(&valid_desc));

        // 陷阱测试：Logical Maximum (4-byte 载荷) 中巧合包含 [0x85, 0x4B]，但不是 Global Report ID，必须返回 false！
        let coincidental_payload = [
            0x06, 0x8C, 0x00, // Usage Page (0x008C)
            0x27, 0x00, 0x85, 0x4B, 0x00, // Logical Maximum (4 B data containing 0x85 0x4B)
            0x85, 0x54, // Report ID (0x54 != 0x4B)
            0xC0,
        ];
        assert!(!report_descriptor_has_report_4b(&coincidental_payload));

        // 截断描述符必须 fail-closed 返回 false。
        assert!(!report_descriptor_has_report_4b(&[]));
        assert!(!report_descriptor_has_report_4b(&[0x85]));
        assert!(!report_descriptor_has_report_4b(&[0x85, 0x4B, 0x06, 0x8C]));

        // 平台物理 USB 祖先路径规范化测试。
        assert_eq!(
            normalize_linux_sysfs_usb_ancestor(
                "/sys/devices/pci0000:00/0000:00:14.0/usb1/1-2/1-2:1.2/0003:35D8:012E.0004"
            )
            .as_deref(),
            Some("/sys/devices/pci0000:00/0000:00:14.0/usb1/1-2")
        );
        assert_eq!(
            normalize_macos_iokit_usb_ancestor(
                "IOService:/AppleACPIPlatformExpert/PCI0/XHC1/HS02/MOONDROP MM3A@14200000/IOUSBHostInterface@2/IOHIDInterface"
            )
            .as_deref(),
            Some("IOService:/AppleACPIPlatformExpert/PCI0/XHC1/HS02/MOONDROP MM3A@14200000")
        );
        assert_eq!(
            normalize_windows_setupapi_usb_ancestor(
                r"\\?\hid#vid_35d8&pid_012e&mi_02#7&1234abcd&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
            )
            .as_deref(),
            Some("win-usb:vid_35d8&pid_012e#7&1234abcd&0&0000")
        );
        assert_eq!(normalize_linux_sysfs_usb_ancestor(""), None);
    }

    #[cfg(feature = "native-ble")]
    #[test]
    fn native_ble_service_filter_and_mtu_fallback() {
        assert_eq!(
            filter_mm3a_ble_services(&[
                "00001800-0000-1000-8000-00805f9b34fb",
                "00001100-D102-11E1-9B23-00025B00A5A5",
            ]),
            (true, false)
        );
        assert_eq!(
            filter_mm3a_ble_services(&[
                "0000ff12-0000-1000-8000-00805f9b34fb",
                "00001100-d102-11e1-9b23-00025b00a5a5",
            ]),
            (true, true)
        );
        // 仅含通用 GAP/GATT 服务（即使设备名含 MM3A）也不得通过。
        assert_eq!(
            filter_mm3a_ble_services(&["00001800-0000-1000-8000-00805f9b34fb"]),
            (false, false)
        );
        assert_eq!(effective_ble_mtu(0), BLE_MIN_ATT_MTU);
        assert_eq!(effective_ble_mtu(20), BLE_MIN_ATT_MTU);
        assert_eq!(effective_ble_mtu(23), 23);
        assert_eq!(effective_ble_mtu(247), 247);
    }
}
