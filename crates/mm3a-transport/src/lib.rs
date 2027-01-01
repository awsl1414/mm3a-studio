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
    BLE_MIN_ATT_MTU, DiscoveredBlePeripheral, NativeBleTransport, disconnect_discovered_peripheral,
    effective_ble_mtu, filter_mm3a_ble_services, has_cached_mm3a_gatt_table,
    is_mm3a_ble_probe_candidate, list_ble_adapters, scan_mm3a_ble_peripherals,
    should_keep_probe_connection,
};
#[cfg(feature = "native-hid")]
pub use native_hid::{
    DiscoveredHidDevice, EnumeratedHidDevice, NativeHidTransport, audio_ancestors_match,
    discover_mm3a_hid_devices, enumerate_mm3a_hid_devices, normalize_linux_sysfs_usb_ancestor,
    normalize_macos_audio_iokit_usb_ancestor, normalize_macos_iokit_usb_ancestor,
    normalize_windows_audio_setupapi_usb_ancestor, normalize_windows_setupapi_usb_ancestor,
    probe_linux_audio_usb_ancestor_in_root, report_descriptor_has_report_4b,
    resolve_hid_usb_ancestor_path, resolve_linux_audio_usb_ancestor,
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
    #[allow(clippy::too_many_lines)]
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
        // 线协议第 3 载荷字节为 ldac_en（0=关，1=开），解码后返回 (multipoint_en=true, ldac_forced_off=true)。
        assert_eq!(mp_rsp[6], 0);
        assert_eq!(
            hid::decode_bt_multipoint_labs_response(&mp_rsp).unwrap(),
            (true, true)
        );

        // 验证 F16_SET_LDAC 更新模拟 ldac_enabled 并同步反映在 HID 0x26 与 GAIA F31 快照中。
        GaiaTransport::write_gaia(&mock, &gaia::f16_set_ldac(false))
            .await
            .unwrap();
        let _ = GaiaTransport::read_gaia_notification(&mock, 100)
            .await
            .unwrap();
        mock.write_report(&hid::encode_status_snapshot_read(0).unwrap())
            .await
            .unwrap();
        let hid_snap_off = hid::decode_status_snapshot_response(
            &mock.read_report(100).await.unwrap().unwrap(),
            "v2",
        )
        .unwrap();
        assert!(!hid_snap_off.ldac_hires);
        GaiaTransport::write_gaia(&mock, &gaia::f31_get_compact_snapshot())
            .await
            .unwrap();
        let ble_snap_off = gaia::decode_f31_compact_snapshot_response(
            &GaiaTransport::read_gaia_notification(&mock, 100)
                .await
                .unwrap()
                .unwrap(),
            "v2",
        )
        .unwrap();
        assert!(!ble_snap_off.ldac_hires);

        GaiaTransport::write_gaia(&mock, &gaia::f16_set_ldac(true))
            .await
            .unwrap();
        let _ = GaiaTransport::read_gaia_notification(&mock, 100)
            .await
            .unwrap();
        mock.write_report(&hid::encode_status_snapshot_read(0).unwrap())
            .await
            .unwrap();
        let hid_snap_on = hid::decode_status_snapshot_response(
            &mock.read_report(100).await.unwrap().unwrap(),
            "v2",
        )
        .unwrap();
        assert!(hid_snap_on.ldac_hires);
        // 恢复 LDAC 关闭以便下方 VU 遥测断言保持 AAC(2)。
        GaiaTransport::write_gaia(&mock, &gaia::f16_set_ldac(false))
            .await
            .unwrap();
        let _ = GaiaTransport::read_gaia_notification(&mock, 100)
            .await
            .unwrap();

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
    #[allow(clippy::too_many_lines)]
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

        // macOS / Windows 音频与 HID 物理 USB 祖先匹配测试。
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

        // Linux /sys/class/sound/card*/device 符号链接祖先探测测试。
        #[cfg(unix)]
        {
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
    }

    #[cfg(feature = "mock")]
    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn mock_transport_simulates_volume_commands_nvram_persistence_and_0x3e_arming() {
        use mm3a_protocol::{FirmwareTrack, MuteAction, PersistenceMode, VolumeCommand, hid};

        // 1. 0x24 相对步进、静音翻转、临时/持久语义与断电重启恢复
        let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);
        assert_eq!(mock.nvram_write_count(), 0);

        // 相对步进 +3，零 NVRAM 写入
        mock.write_report(
            &hid::encode_master_vol_command(VolumeCommand::RelativeStep {
                delta: 3,
                unmute_on_up: true,
            })
            .unwrap(),
        )
        .await
        .unwrap();
        mock.write_report(
            &hid::encode_hid_read(mm3a_protocol::HidCommand::MasterVol, &[]).unwrap(),
        )
        .await
        .unwrap();
        let (vol, muted, _) =
            hid::decode_master_vol_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
        assert_eq!((vol, muted), (13, false));
        assert_eq!(mock.nvram_write_count(), 0);

        // 仅静音翻转 -> muted=true -> 再步进 +1 (unmute_on_up=true) 自动取消静音
        mock.write_report(
            &hid::encode_master_vol_command(VolumeCommand::MuteOnly(MuteAction::Toggle)).unwrap(),
        )
        .await
        .unwrap();
        mock.write_report(
            &hid::encode_hid_read(mm3a_protocol::HidCommand::MasterVol, &[]).unwrap(),
        )
        .await
        .unwrap();
        let (vol, muted, _) =
            hid::decode_master_vol_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
        assert_eq!((vol, muted), (13, true));

        mock.write_report(
            &hid::encode_master_vol_command(VolumeCommand::RelativeStep {
                delta: 1,
                unmute_on_up: true,
            })
            .unwrap(),
        )
        .await
        .unwrap();
        mock.write_report(
            &hid::encode_hid_read(mm3a_protocol::HidCommand::MasterVol, &[]).unwrap(),
        )
        .await
        .unwrap();
        let (vol, muted, _) =
            hid::decode_master_vol_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
        assert_eq!((vol, muted), (14, false));

        // 临时设置 LR 反转（persist=0）-> 不增加 NVRAM 写入，模拟重启后恢复 false
        mock.write_report(
            &hid::encode_lr_reverse_write_with_persistence(true, PersistenceMode::Temporary)
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(mock.nvram_write_count(), 0);
        // 持久设置主音量=7 且静音（persist=1）-> 写入原厂 Page 0 0x04（nvram_master_vol），静音态绝不持久化
        mock.write_report(
            &hid::encode_master_vol_command(VolumeCommand::Absolute {
                level: 7,
                mute: MuteAction::Mute,
                persistence: PersistenceMode::Persistent,
            })
            .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(mock.nvram_write_count(), 1);
        assert_eq!(mock.nvram_master_vol(), Some(7));

        mock.simulate_reboot();
        mock.write_report(
            &hid::encode_hid_read(mm3a_protocol::HidCommand::LrReverse, &[]).unwrap(),
        )
        .await
        .unwrap();
        assert!(
            !hid::decode_lr_reverse_v2_response(&mock.read_report(50).await.unwrap().unwrap())
                .unwrap()
        );
        mock.write_report(
            &hid::encode_hid_read(mm3a_protocol::HidCommand::MasterVol, &[]).unwrap(),
        )
        .await
        .unwrap();
        let (vol_after, muted_after, _) =
            hid::decode_master_vol_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
        assert_eq!(vol_after, 7);
        assert!(!muted_after, "重启后静音态必须恒为 false（D-01/D-15）");

        // 2. HID 0x3E 在 V2Debug 上开机默认休眠：未武装时 ring/peek 均静默拦截，武装后放行
        let dbg_mock = InMemoryMockTransport::new(FirmwareTrack::V2Debug);
        assert!(!dbg_mock.debug_agent_armed());
        dbg_mock
            .write_report(&hid::encode_debug_agent_ram_peek(0x0002_BBE0, 16).unwrap())
            .await
            .unwrap();
        assert_eq!(dbg_mock.read_report(50).await.unwrap(), None);

        dbg_mock
            .write_report(&hid::encode_debug_agent_arm_write(true).unwrap())
            .await
            .unwrap();
        assert!(dbg_mock.debug_agent_armed());
        dbg_mock
            .write_report(&hid::encode_debug_agent_ring_log_push(0x5A).unwrap())
            .await
            .unwrap();
        dbg_mock
            .write_report(&hid::encode_debug_agent_ring_log_read().unwrap())
            .await
            .unwrap();
        let ring = hid::decode_debug_agent_ring_log_response(
            &dbg_mock.read_report(50).await.unwrap().unwrap(),
        )
        .unwrap();
        // arm(true) 自动推入 0xE1，随后手动推入 0x5A
        assert_eq!(ring.head, 2);
        assert_eq!(ring.entries[0], mm3a_protocol::constants::V2_DBG_EVT_ARM);
        assert_eq!(ring.entries[1], 0x5A);

        dbg_mock
            .write_report(&hid::encode_debug_agent_ram_peek(0x0002_BBF0, 16).unwrap())
            .await
            .unwrap();
        let peek = hid::decode_debug_agent_ram_peek_response(
            &dbg_mock.read_report(50).await.unwrap().unwrap(),
            16,
        )
        .unwrap();
        assert_eq!(peek[4], 1); // 0x2BBF4 == v2_debug_armed == 1
        // RAM peek 自动推入 0xE2
        let (head_after_peek, entries_after_peek) = dbg_mock.debug_ring_log();
        assert_eq!(head_after_peek, 3);
        assert_eq!(
            entries_after_peek[2],
            mm3a_protocol::constants::V2_DBG_EVT_PEEK
        );
    }

    #[cfg(feature = "mock")]
    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn mock_d15_six_fidelity_alignments_with_w2_firmware() {
        use mm3a_protocol::constants::{
            HID_DEBUG_SUBOP_ACM_I2C_READ, HID_DEBUG_SUBOP_ACM_I2C_WRITE, V2_DBG_EVT_I2C_BLOCK,
            V2_DBG_EVT_I2C_READ, V2_DBG_EVT_I2C_WRITE,
        };
        use mm3a_protocol::{
            FirmwareTrack, HidCommand, InputSource, PersistenceMode, V2_EXT_FLAG_BT_GAME_MODE,
            V2_EXT_FLAG_MULTIPOINT_LABS, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LR_REVERSE,
            V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE, gaia, hid,
        };

        let mock = InMemoryMockTransport::new(FirmwareTrack::V2Debug);

        // ② r1_block[17] (0x2BBF1) 映射 v2_ext_flags，而非 muted
        mock.write_report(
            &hid::encode_bt_game_mode_write_with_persistence(true, PersistenceMode::Persistent)
                .unwrap(),
        )
        .await
        .unwrap();
        mock.write_report(
            &hid::encode_bt_multipoint_labs_write_with_persistence(
                true,
                true,
                PersistenceMode::Persistent,
            )
            .unwrap(),
        )
        .await
        .unwrap();
        mock.write_report(&hid::encode_debug_agent_arm_write(true).unwrap())
            .await
            .unwrap();
        mock.write_report(&hid::encode_debug_agent_ram_peek(0x0002_BBF1, 1).unwrap())
            .await
            .unwrap();
        let ext_flags_byte = hid::decode_debug_agent_ram_peek_response(
            &mock.read_report(50).await.unwrap().unwrap(),
            1,
        )
        .unwrap();
        assert_eq!(
            ext_flags_byte,
            vec![V2_EXT_FLAG_MULTIPOINT_LABS | V2_EXT_FLAG_BT_GAME_MODE]
        );

        // ③ F31 op 0x02 支持 6 B [en, persist] 短格式（persist=0 不增加 NVRAM 写入）
        let nv_before = mock.nvram_write_count();
        BleTransport::write_gaia(&mock, &[0x00, 0x1D, 0x3E, 0x02, 0x01, 0x00])
            .await
            .unwrap();
        let rsp6 = BleTransport::read_gaia_notification(&mock, 50)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            gaia::decode_f31_auto_sleep_response(&rsp6).unwrap(),
            (true, 0)
        );
        assert_eq!(mock.nvram_write_count(), nv_before);

        // ④ HID 0x3D sub 1 (LEN=5) 与 F31 op 0x0F sub 1 (9 B) 省略 persist 默认 0
        let hid_bal_5b =
            hid::encode_hid_write(HidCommand::AcousticCalib, &[0x01, 20, 0, 10, 0]).unwrap();
        mock.write_report(&hid_bal_5b).await.unwrap();
        assert_eq!(mock.nvram_write_count(), nv_before);
        mock.write_report(&hid::encode_lr_balance_read().unwrap())
            .await
            .unwrap();
        let (l_db, r_db) =
            hid::decode_lr_balance_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
        assert!((l_db - (-1.0)).abs() < 1e-4);
        assert!((r_db - (-0.5)).abs() < 1e-4);

        BleTransport::write_gaia(&mock, &[0x00, 0x1D, 0x3E, 0x0F, 0x01, 40, 0, 0, 0])
            .await
            .unwrap();
        let bal9_rsp = BleTransport::read_gaia_notification(&mock, 50)
            .await
            .unwrap()
            .unwrap();
        let (l2, r2) = gaia::decode_f31_lr_balance_response(&bal9_rsp).unwrap();
        assert!((l2 - (-2.0)).abs() < 1e-4);
        assert!((r2 - 0.0).abs() < 1e-4);
        assert_eq!(mock.nvram_write_count(), nv_before);

        // ⑤ C10 固件护栏：reg==0x00 页切换、Page 0x05..=0x09 与 DRC/平衡违例全拦截并推 0xDF
        for (page, reg, data) in [
            (0x00_u8, 0x00_u8, &[0x05_u8, 0xAA, 0xBB][..]),
            (0x04, 0x00, &[0x06]),
            (0x05, 0x00, &[0x12]),
            (0x04, 0x8C, &[0x01]),
            (0x0A, 0x00, &[0x01]),
            (0x0C, 0xD4, &[0x01]),
            (0x0D, 0x10, &[0x01]),
            (0x0E, 0x27, &[0x01]),
            (0x04, 0x7C, &[0x00, 0x80, 0x00, 0x00]), // 局部 4 B 平衡写
            (
                0x04,
                0x7C,
                &[0x00, 0x90, 0x00, 0x00, 0x00, 0x90, 0x00, 0x00], // >0 dB 正增益
            ),
            (
                0x04,
                0x7C,
                &[0x00, 0x80, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00], // Ch1 != Ch2 非等幅
            ),
        ] {
            let mut payload = vec![
                HID_DEBUG_SUBOP_ACM_I2C_WRITE,
                0x58,
                page,
                reg,
                u8::try_from(data.len()).unwrap(),
            ];
            payload.extend_from_slice(data);
            let bad = hid::encode_hid_write(HidCommand::AcousticCalib, &payload).unwrap();
            mock.write_report(&bad).await.unwrap();
            let (h, log) = mock.debug_ring_log();
            assert_eq!(
                log[(usize::from(h) + 4) % 5],
                V2_DBG_EVT_I2C_BLOCK,
                "C10 Mock 护栏必须拦截 Page 0x{page:02X}:0x{reg:02X}"
            );
        }
        // 合法原子 8 B 等幅 <= 0 dB 平衡写必须放行并推 0xD1
        let ok_bal = hid::encode_hid_write(
            HidCommand::AcousticCalib,
            &[
                HID_DEBUG_SUBOP_ACM_I2C_WRITE,
                0x58,
                0x04,
                0x7C,
                8,
                0x00,
                0x80,
                0x00,
                0x00,
                0x00,
                0x80,
                0x00,
                0x00,
            ],
        )
        .unwrap();
        mock.write_report(&ok_bal).await.unwrap();
        let (h_bal, log_bal) = mock.debug_ring_log();
        assert_eq!(log_bal[(usize::from(h_bal) + 4) % 5], V2_DBG_EVT_I2C_WRITE);

        let ok_p00 = hid::encode_hid_write(
            HidCommand::AcousticCalib,
            &[HID_DEBUG_SUBOP_ACM_I2C_WRITE, 0x58, 0x00, 0x0F, 1, 0xCF],
        )
        .unwrap();
        mock.write_report(&ok_p00).await.unwrap();
        let (h2, log2) = mock.debug_ring_log();
        assert_eq!(log2[(usize::from(h2) + 4) % 5], V2_DBG_EVT_I2C_WRITE);

        let rd_p00 = hid::encode_hid_read(
            HidCommand::AcousticCalib,
            &[HID_DEBUG_SUBOP_ACM_I2C_READ, 0x58, 0x00, 0x0F, 1],
        )
        .unwrap();
        mock.write_report(&rd_p00).await.unwrap();
        let _ = mock.read_report(50).await.unwrap().unwrap();
        let (h3, log3) = mock.debug_ring_log();
        assert_eq!(log3[(usize::from(h3) + 4) % 5], V2_DBG_EVT_I2C_READ);

        // ⑥ HID 0x2E 纯 RAM 写/读 + HID 0x29 全 6 位 0x3F 掩码与 BOOT_OVR 自动联动
        let nv_before_off = mock.nvram_write_count();
        mock.write_report(&hid::encode_off_timer_write(true, 45).unwrap())
            .await
            .unwrap();
        assert_eq!(mock.nvram_write_count(), nv_before_off);
        mock.write_report(&hid::encode_hid_read(HidCommand::OffTimer, &[]).unwrap())
            .await
            .unwrap();
        assert_eq!(
            hid::decode_off_timer_response(
                &mock.read_report(50).await.unwrap().unwrap(),
                FirmwareTrack::V2Debug
            )
            .unwrap(),
            (true, 45)
        );

        // HID 0x29 仅传 boot_src=Optical 时自动置位 V2_FLAG_BOOT_SOURCE_OVERRIDE，并支持全 6 位 0x3F 掩码
        let boot_1b =
            hid::encode_hid_write(HidCommand::BootConfig, &[InputSource::Optical.as_u8()]).unwrap();
        mock.write_report(&boot_1b).await.unwrap();
        mock.write_report(&hid::encode_boot_config_read().unwrap())
            .await
            .unwrap();
        let b1 = hid::decode_boot_config_response(&mock.read_report(50).await.unwrap().unwrap())
            .unwrap();
        assert_eq!(b1.boot_default_source, Some(InputSource::Optical));
        assert_ne!(b1.v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE, 0);

        let boot_all_flags = hid::encode_boot_config_write_with_persistence(
            None,
            V2_FLAG_LR_REVERSE | V2_FLAG_PROMPT_TONE_MUTED | V2_FLAG_USB_KEEPALIVE,
            V2_FLAG_LR_REVERSE | V2_FLAG_PROMPT_TONE_MUTED | V2_FLAG_USB_KEEPALIVE,
            PersistenceMode::Temporary,
        )
        .unwrap();
        mock.write_report(&boot_all_flags).await.unwrap();
        mock.write_report(&hid::encode_boot_config_read().unwrap())
            .await
            .unwrap();
        let b2 = hid::decode_boot_config_response(&mock.read_report(50).await.unwrap().unwrap())
            .unwrap();
        assert_eq!(b2.boot_default_source, None);
        assert_eq!(b2.v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE, 0);
        assert_ne!(b2.v2_flags & V2_FLAG_LR_REVERSE, 0);
        assert!(b2.prompt_tone_muted);
        assert!(b2.usb_keepalive_enabled());

        // HID 0x29 与 GAIA F31 op 0x09 置位保留 bit7 (0x80) 必须零副作用拒收
        let nvram_before = mock.nvram_write_count();
        for (mask, val) in [(0x80_u8, 0x80_u8), (0xFF, 0x80), (0x80, 0x00)] {
            let raw_hid = hid::encode_hid_write(
                HidCommand::BootConfig,
                &[InputSource::Optical.as_u8(), mask, val, 1],
            )
            .unwrap();
            mock.write_report(&raw_hid).await.unwrap();

            let raw_gaia = [
                0x00,
                0x1D,
                0x3E,
                0x09,
                InputSource::Optical.as_u8(),
                mask,
                val,
                1,
            ];
            BleTransport::write_gaia(&mock, &raw_gaia).await.unwrap();
            let rsp = BleTransport::read_gaia_notification(&mock, 50)
                .await
                .unwrap()
                .expect("F31 op 0x09 bit7 应返回错误帧");
            assert_eq!(rsp, vec![0x00, 0x1D, 0x3F, 0x89, 0x05]);
        }
        assert_eq!(mock.nvram_write_count(), nvram_before);
        mock.write_report(&hid::encode_boot_config_read().unwrap())
            .await
            .unwrap();
        let b3 = hid::decode_boot_config_response(&mock.read_report(50).await.unwrap().unwrap())
            .unwrap();
        assert_eq!(b3.boot_default_source, None);
        assert_eq!(b3.v2_flags, b2.v2_flags);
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
}
