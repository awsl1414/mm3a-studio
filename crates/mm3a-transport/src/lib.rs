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
    BLE_ADAPTER_READY_TIMEOUT, BLE_MIN_ATT_MTU, BLE_SCAN_EARLY_EXIT_COALESCE, BleAdapterDiagnostic,
    BleAdapterReadiness, BleScanMode, BleScanOptions, DEFAULT_NEGATIVE_PROBE_MAX_ENTRIES,
    DEFAULT_NEGATIVE_PROBE_TTL, DiscoveredBlePeripheral, NativeBleTransport, NegativeProbeCache,
    TRANSIENT_MM3A_NAME_NEGATIVE_PROBE_TTL, clear_last_known_mm3a_ble_ids,
    clear_stage2_probe_negative_cache, disconnect_discovered_peripheral,
    discover_cached_mm3a_ble_peripherals, effective_ble_mtu, filter_mm3a_ble_services,
    has_cached_mm3a_gatt_table, invalidate_cached_ble_adapters, is_mm3a_ble_probe_candidate,
    is_stage2_probe_negatively_cached, last_ble_adapter_diagnostic, last_known_mm3a_ble_ids,
    list_ble_adapters, remember_verified_mm3a_ble_id, scan_mm3a_ble_peripherals,
    scan_mm3a_ble_peripherals_with_mode, scan_mm3a_ble_peripherals_with_options,
    set_last_known_mm3a_ble_ids, should_keep_probe_connection,
};
#[cfg(feature = "native-hid")]
pub use native_hid::{
    DiscoveredHidDevice, EnumeratedHidDevice, HID_USAGE_PAGE_CONSUMER_CONTROL, HID_WRITE_TIMEOUT,
    HID_WRITE_TIMEOUT_MS, NativeHidTransport, OpenedHidDevice, audio_ancestors_match,
    discover_and_open_mm3a_hid_devices, discover_mm3a_hid_devices, enumerate_mm3a_hid_devices,
    normalize_linux_sysfs_usb_ancestor, normalize_macos_audio_iokit_usb_ancestor,
    normalize_macos_iokit_usb_ancestor, normalize_windows_audio_setupapi_usb_ancestor,
    normalize_windows_container_id, normalize_windows_setupapi_usb_ancestor,
    probe_linux_audio_usb_ancestor_in_root, report_descriptor_has_report_4b,
    resolve_hid_usb_ancestor_path, resolve_linux_audio_usb_ancestor,
    resolve_windows_audio_usb_ancestor, select_windows_usb_composite_parent,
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

    #[cfg(feature = "native-hid")]
    #[test]
    fn native_hid_report_descriptor_parser_rejects_coincidental_and_truncated() {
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
    }

    #[cfg(feature = "native-hid")]
    #[test]
    fn native_hid_usb_and_audio_ancestor_normalizers_match() {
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

        let mac_hid = normalize_macos_iokit_usb_ancestor(
            "IOService:/AppleACPIPlatformExpert/PCI0/XHC1/HS02/MOONDROP MM3A@14200000/IOUSBHostInterface@2/IOHIDInterface",
        )
        .unwrap();
        let mac_audio = normalize_macos_audio_iokit_usb_ancestor(
            "IOService:/AppleACPIPlatformExpert/PCI0/XHC1/HS02/MOONDROP MM3A@14200000/IOUSBHostInterface@1/AppleUSBAudioDevice/AppleUSBAudioEngine",
        )
        .unwrap();
        assert!(audio_ancestors_match(&mac_hid, &mac_audio));
        assert_eq!(
            normalize_macos_audio_iokit_usb_ancestor(
                "AppleUSBAudioEngine:MOONDROP:MM3A:14200000:1"
            )
            .as_deref(),
            Some("macos-usb-audio:14200000")
        );
        // P1-10: macOS IOKit 祖先路径与 CoreAudio UID 必须按 location ID 对称匹配/拒绝。
        let mac_audio_uid = normalize_macos_audio_iokit_usb_ancestor(
            "AppleUSBAudioEngine:MOONDROP:MM3A:14200000:1",
        )
        .unwrap();
        let mac_audio_other_port = normalize_macos_audio_iokit_usb_ancestor(
            "AppleUSBAudioEngine:MOONDROP:MM3A:14300000:1",
        )
        .unwrap();
        assert!(audio_ancestors_match(&mac_hid, &mac_audio_uid));
        assert!(!audio_ancestors_match(&mac_hid, &mac_audio_other_port));
        // P1-08: HID 短读与短写必须报错，严禁补零放行。
        assert!(native_hid::validate_hid_write_len(64).is_ok());
        for short in [0_usize, 1, 4, 63] {
            assert!(native_hid::validate_hid_write_len(short).is_err());
        }
        assert!(
            native_hid::validate_hid_read_len(0, [0; 64])
                .unwrap()
                .is_none()
        );
        assert!(
            native_hid::validate_hid_read_len(64, [7; 64])
                .unwrap()
                .is_some()
        );
        for short in [1_usize, 4, 63] {
            assert!(native_hid::validate_hid_read_len(short, [0; 64]).is_err());
        }

        let win_hid = normalize_windows_setupapi_usb_ancestor(
            r"\\?\hid#vid_35d8&pid_012e&mi_02#7&1234abcd&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}",
        )
        .unwrap();
        let win_audio = normalize_windows_audio_setupapi_usb_ancestor(
            r"\\?\usb#vid_35d8&pid_012e&mi_00#7&1234abcd&0&0000#{6994ad04-93ef-11d0-a3cc-00a0c9223196}",
        )
        .unwrap();
        assert!(audio_ancestors_match(&win_hid, &win_audio));
        // 非 USB 音频端点（如板载 HDAUDIO）必须被拒绝返回 None。
        assert_eq!(
            normalize_windows_audio_setupapi_usb_ancestor(
                r"\\?\hdaudio#func_01&ven_10ec&dev_0892#4&1234#{6994ad04-93ef-11d0-a3cc-00a0c9223196}"
            ),
            None
        );
    }

    #[cfg(all(feature = "native-hid", unix))]
    #[test]
    fn native_hid_linux_sysfs_audio_ancestor_probe() {
        use std::os::unix::fs::symlink;

        let tmp_root =
            std::env::temp_dir().join(format!("mm3a-sound-sysfs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_root);
        let usb_dev = tmp_root.join("devices/pci0000:00/usb1/1-2");
        let hid_iface = usb_dev.join("1-2:1.2");
        let audio_iface = usb_dev.join("1-2:1.0");
        let other_usb_iface = tmp_root.join("devices/pci0000:00/usb1/1-3/1-3:1.0");
        let sound_class = tmp_root.join("sound");
        std::fs::create_dir_all(&hid_iface).unwrap();
        std::fs::create_dir_all(&audio_iface).unwrap();
        std::fs::create_dir_all(&other_usb_iface).unwrap();
        std::fs::create_dir_all(sound_class.join("card0")).unwrap();
        std::fs::create_dir_all(sound_class.join("card1")).unwrap();
        symlink(&other_usb_iface, sound_class.join("card0/device")).unwrap();
        symlink(&audio_iface, sound_class.join("card1/device")).unwrap();

        let hid_canon = std::fs::canonicalize(&hid_iface).unwrap();
        let hid_anc = normalize_linux_sysfs_usb_ancestor(hid_canon.to_str().unwrap()).unwrap();
        let probed = probe_linux_audio_usb_ancestor_in_root(&sound_class, &hid_anc);
        assert_eq!(probed.as_deref(), Some(hid_anc.as_str()));

        let unmatched = probe_linux_audio_usb_ancestor_in_root(
            &sound_class,
            "/sys/devices/pci0000:00/usb1/1-9",
        );
        assert_eq!(unmatched, None);
        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[cfg(feature = "mock")]
    #[tokio::test]
    async fn mock_transport_enforces_non_bt_guard_f0_allowlist_and_f23_idempotent_mode() {
        use mm3a_protocol::constants::BLE_ATT_ERR_INSUFFICIENT_AUTH;
        use mm3a_protocol::{FirmwareTrack, InputSource, gaia};

        // 1. 三档 v2 在非蓝牙背景态放行严格 4 字节只读 F0 CORE (op ∈ {0x01, 0x04, 0x05})，
        //    严格拒绝其它 op (0x00/0x02/0x03/0x06/0x07/0x0F) 及 len != 4 的帧（ATT 0x08）。
        for track in [
            FirmwareTrack::V2Lite,
            FirmwareTrack::V2Full,
            FirmwareTrack::V2Debug,
        ] {
            let mock = InMemoryMockTransport::new(track);
            mock.set_input_source_for_test(InputSource::Aux);

            for allowed in [
                vec![0x00, 0x1D, 0x00, 0x01],
                gaia::f0_get_device_name(),
                gaia::f0_get_firmware_version(),
            ] {
                BleTransport::write_gaia(&mock, &allowed)
                    .await
                    .expect("非蓝牙背景态应放行 4 B 只读 F0 CORE");
                let rsp = BleTransport::read_gaia_notification(&mock, 50)
                    .await
                    .unwrap()
                    .expect("允许的 F0 CORE 应返回响应");
                assert_eq!(rsp[2], 0x01);
                assert_eq!(rsp[3], allowed[3]);
            }

            for denied in [
                vec![0x00, 0x1D, 0x00, 0x00],
                vec![0x00, 0x1D, 0x00, 0x02],
                vec![0x00, 0x1D, 0x00, 0x03],
                vec![0x00, 0x1D, 0x00, 0x06],
                vec![0x00, 0x1D, 0x00, 0x07],
                vec![0x00, 0x1D, 0x00, 0x0F],
                vec![0x00, 0x1D, 0x00, 0x01, 0x00],
                vec![0x00, 0x1D, 0x00, 0x04, 0x00],
                vec![0x00, 0x1D, 0x00, 0x05, 0x00],
            ] {
                let err = BleTransport::write_gaia(&mock, &denied)
                    .await
                    .expect_err("非蓝牙背景态必须拒绝非白名单 F0 op 或 len != 4");
                assert!(matches!(
                    err,
                    TransportError::BleAttRejected {
                        att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                        ..
                    }
                ));
            }

            // 切回蓝牙态后，F0 其它 op 不再触发 Guard ATT 0x08。
            mock.set_input_source_for_test(InputSource::Bluetooth);
            BleTransport::write_gaia(&mock, &[0x00, 0x1D, 0x00, 0x07])
                .await
                .expect("蓝牙态不应触发 Guard ATT 0x08");
        }

        // 2. F23 SET 同源幂等性：USB MODE 6 与 USB MODE 19 下重复发送 F23 SET USB 必须保持原 MODE 不重置。
        for usb_mode in [6_u8, 19_u8] {
            let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);
            mock.set_input_source_and_mode_for_test(InputSource::Usb, usb_mode);

            BleTransport::write_gaia(&mock, &gaia::f23_set_input_source(InputSource::Usb))
                .await
                .unwrap();
            let ack = BleTransport::read_gaia_notification(&mock, 50)
                .await
                .unwrap()
                .expect("F23 SET 应返回 4 B 空载荷 ACK");
            assert_eq!(ack, vec![0x00, 0x1D, 0x2F, 0x02]);
            assert_eq!(mock.internal_mode(), usb_mode);

            // F31 op 0x07 紧凑快照也必须回读出未改变的 MODE。
            BleTransport::write_gaia(&mock, &gaia::f31_get_compact_snapshot())
                .await
                .unwrap();
            let snap_rsp = BleTransport::read_gaia_notification(&mock, 50)
                .await
                .unwrap()
                .unwrap();
            let snap =
                gaia::decode_f31_compact_snapshot_response(&snap_rsp, "1.2.5-v2-full").unwrap();
            assert_eq!(snap.source, InputSource::Usb);
            assert_eq!(snap.internal_mode, usb_mode);
        }

        // 跨源切换（USB MODE 19 -> AUX MODE 7 -> USB MODE 6）按新输入源更新 MODE。
        let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);
        mock.set_input_source_and_mode_for_test(InputSource::Usb, 19);
        BleTransport::write_gaia(&mock, &gaia::f23_set_input_source(InputSource::Aux))
            .await
            .unwrap();
        let _ = BleTransport::read_gaia_notification(&mock, 50)
            .await
            .unwrap();
        assert_eq!(mock.internal_mode(), InputSource::Aux.internal_mode());
        BleTransport::write_gaia(&mock, &gaia::f23_set_input_source(InputSource::Usb))
            .await
            .unwrap();
        let _ = BleTransport::read_gaia_notification(&mock, 50)
            .await
            .unwrap();
        assert_eq!(mock.internal_mode(), InputSource::Usb.internal_mode());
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

    #[cfg(feature = "native-hid")]
    #[test]
    fn m08_windows_composite_usbccgp_and_container_id_ancestor_matching() {
        // 1. ContainerId 归一化：大小写/花括号不敏感，严格拒绝全零 Nil GUID 与非法格式。
        let cid_hid =
            normalize_windows_container_id("{A1B2C3D4-1111-2222-3333-445566778899}").unwrap();
        let cid_audio =
            normalize_windows_audio_setupapi_usb_ancestor("a1b2c3d4-1111-2222-3333-445566778899")
                .unwrap();
        assert_eq!(
            cid_hid,
            "win-container:a1b2c3d4-1111-2222-3333-445566778899"
        );
        assert!(audio_ancestors_match(&cid_hid, &cid_audio));
        assert_eq!(
            normalize_windows_container_id("{00000000-0000-0000-0000-000000000000}"),
            None
        );
        assert_eq!(normalize_windows_container_id("not-a-guid"), None);

        // 2. 真实 Windows usbccgp 复合设备：HID (&MI_02) 与 Audio (&MI_00) 子接口 instance_id 不同，
        //    但沿 CM_Get_Parent 上溯到同一复合父节点 USB\VID_35D8&PID_012E\6&port1&0&2 后严格一致。
        let hid_chain = [
            r"HID\VID_35D8&PID_012E&MI_02\8&hidhash&0&0000",
            r"USB\VID_35D8&PID_012E&MI_02\7&midhash&0&0002",
            r"USB\VID_35D8&PID_012E\6&port1&0&2",
            r"USB\ROOT_HUB30\4&root&0",
        ];
        let audio_chain = [
            r"USB\VID_35D8&PID_012E&MI_00\7&audhash&0&0000",
            r"USB\VID_35D8&PID_012E\6&port1&0&2",
            r"USB\ROOT_HUB30\4&root&0",
        ];
        let other_unit_audio_chain = [
            r"USB\VID_35D8&PID_012E&MI_00\7&other&0&0000",
            r"USB\VID_35D8&PID_012E\6&port2&0&3",
        ];
        let hid_parent = select_windows_usb_composite_parent(&hid_chain).unwrap();
        let audio_parent = select_windows_usb_composite_parent(&audio_chain).unwrap();
        let other_parent = select_windows_usb_composite_parent(&other_unit_audio_chain).unwrap();
        assert_eq!(hid_parent, "win-usb:vid_35d8&pid_012e#6&port1&0&2");
        assert!(audio_ancestors_match(&hid_parent, &audio_parent));
        assert!(!audio_ancestors_match(&hid_parent, &other_parent));

        // 3. 被动 HID 枚举产出 audio_usb_ancestor_path = None：过 Level-1、拒 Level-2 音量键接管。
        let passive_identity = PhysicalDeviceIdentity {
            usb_vid: Some(mm3a_protocol::constants::USB_VID),
            usb_pid: Some(mm3a_protocol::constants::USB_PID),
            hid_usb_ancestor_path: Some(hid_parent),
            audio_usb_ancestor_path: None,
            hid_has_report_4b: true,
            usb_serial: None,
            ble_address: None,
            advertised_name: Some("MOONDROP MM3A".to_owned()),
        };
        assert_eq!(passive_identity.verify_usb_device_fail_closed(), Ok(()));
        assert_eq!(
            passive_identity.verify_audio_output_ancestor_match(),
            Err(IdentityRejection::MissingAudioAncestorPath)
        );
    }
}
