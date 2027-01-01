//! `mm3a-transport` 独立黑盒集成测试：两级 Fail-Closed 物理身份门控与 `ActivationFence` 代际围栏。

use mm3a_protocol::constants::{
    GAIA_SERVICE_UUID, OTA_SERVICE_UUID, STOCK_GAIA_PLACEHOLDER_SN, STOCK_PLACEHOLDER_SKU,
    STOCK_PLACEHOLDER_SN, USB_PID, USB_VID,
};
use mm3a_transport::{
    ActivationFence, BleDeviceIdentity, DeactivateOutcome, FenceState, IdentityRejection,
    PhysicalDeviceIdentity, is_placeholder_serial,
};

fn valid_usb_identity() -> PhysicalDeviceIdentity {
    PhysicalDeviceIdentity {
        usb_vid: Some(USB_VID),
        usb_pid: Some(USB_PID),
        hid_usb_ancestor_path: Some("IOService:/usb/hub1/port1".to_owned()),
        audio_usb_ancestor_path: Some("IOService:/usb/hub1/port1".to_owned()),
        hid_has_report_4b: true,
        usb_serial: Some("REAL-UNIT-0042".to_owned()),
        ble_address: Some("11:22:33:44:55:66".to_owned()),
        advertised_name: Some("MOONDROP MM3A".to_owned()),
    }
}

fn valid_ble_identity(service_uuid: &str) -> BleDeviceIdentity {
    BleDeviceIdentity {
        peripheral_id: Some("11:22:33:44:55:66".to_owned()),
        service_uuids: vec![service_uuid.to_owned()],
        advertised_name: Some("MOONDROP MM3A".to_owned()),
        reported_serial: Some("REAL-UNIT-0042".to_owned()),
    }
}

#[test]
fn usb_level1_and_level2_gates_reject_missing_or_spoofed_fields() {
    let name_only = PhysicalDeviceIdentity {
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
        name_only.verify_usb_device_fail_closed(),
        Err(IdentityRejection::MissingUsbVidPid)
    );

    let wrong_vid_pid = PhysicalDeviceIdentity {
        usb_vid: Some(0x1234),
        usb_pid: Some(0x5678),
        ..valid_usb_identity()
    };
    assert_eq!(
        wrong_vid_pid.verify_usb_device_fail_closed(),
        Err(IdentityRejection::UsbVidPidMismatch {
            actual_vid: 0x1234,
            actual_pid: 0x5678,
        })
    );

    let missing_report_4b = PhysicalDeviceIdentity {
        hid_has_report_4b: false,
        ..valid_usb_identity()
    };
    assert_eq!(
        missing_report_4b.verify_usb_device_fail_closed(),
        Err(IdentityRejection::MissingReport4b)
    );

    let blank_ancestor = PhysicalDeviceIdentity {
        hid_usb_ancestor_path: Some("   ".to_owned()),
        ..valid_usb_identity()
    };
    assert_eq!(
        blank_ancestor.verify_usb_device_fail_closed(),
        Err(IdentityRejection::MissingPhysicalAncestorPath)
    );

    // 音频输出在另一 USB 端口时：第一级（设备 I/O）放行，第二级（系统音量键接管）硬拒绝。
    let different_audio = PhysicalDeviceIdentity {
        audio_usb_ancestor_path: Some("IOService:/usb/hub1/port9".to_owned()),
        ..valid_usb_identity()
    };
    assert_eq!(different_audio.verify_usb_device_fail_closed(), Ok(()));
    assert!(matches!(
        different_audio.verify_audio_output_ancestor_match(),
        Err(IdentityRejection::AncestorMismatch { .. })
    ));

    let missing_audio_ancestor = PhysicalDeviceIdentity {
        audio_usb_ancestor_path: None,
        ..valid_usb_identity()
    };
    assert_eq!(
        missing_audio_ancestor.verify_audio_output_ancestor_match(),
        Err(IdentityRejection::MissingAudioAncestorPath)
    );

    let matched = valid_usb_identity();
    assert_eq!(matched.verify_audio_output_ancestor_match(), Ok(()));
}

#[test]
fn placeholder_serials_are_excluded_from_unique_unit_keys() {
    for placeholder in [
        STOCK_PLACEHOLDER_SN,
        STOCK_PLACEHOLDER_SKU,
        STOCK_GAIA_PLACEHOLDER_SN,
    ] {
        assert!(is_placeholder_serial(placeholder));
        assert!(PhysicalDeviceIdentity::is_placeholder_serial(placeholder));

        let id = PhysicalDeviceIdentity {
            usb_serial: Some(placeholder.to_owned()),
            ..valid_usb_identity()
        };
        assert_eq!(
            id.unique_unit_key(),
            Ok("usb-path:IOService:/usb/hub1/port1".to_owned())
        );

        let no_path = PhysicalDeviceIdentity {
            usb_serial: Some(placeholder.to_owned()),
            hid_usb_ancestor_path: None,
            ble_address: None,
            ..valid_usb_identity()
        };
        assert!(matches!(
            no_path.unique_unit_key(),
            Err(IdentityRejection::PlaceholderSerial { .. })
        ));
    }
    assert_eq!(
        valid_usb_identity().unique_unit_key(),
        Ok("usb-sn:REAL-UNIT-0042".to_owned())
    );
}

#[test]
fn ble_identity_gate_enforces_peripheral_id_and_gatt_service_uuid() {
    let missing_id = BleDeviceIdentity {
        peripheral_id: Some("  ".to_owned()),
        ..valid_ble_identity(GAIA_SERVICE_UUID)
    };
    assert_eq!(
        missing_id.verify_ble_fail_closed(),
        Err(IdentityRejection::MissingBlePeripheralId)
    );

    let placeholder_id = BleDeviceIdentity {
        peripheral_id: Some(STOCK_PLACEHOLDER_SN.to_owned()),
        ..valid_ble_identity(GAIA_SERVICE_UUID)
    };
    assert!(matches!(
        placeholder_id.verify_ble_fail_closed(),
        Err(IdentityRejection::PlaceholderSerial { .. })
    ));

    let spoofed_name_only = BleDeviceIdentity {
        service_uuids: vec!["00001800-0000-1000-8000-00805f9b34fb".to_owned()],
        ..valid_ble_identity(GAIA_SERVICE_UUID)
    };
    assert_eq!(
        spoofed_name_only.verify_ble_fail_closed(),
        Err(IdentityRejection::MissingTargetGattService)
    );

    let gaia_upper = valid_ble_identity(&GAIA_SERVICE_UUID.to_ascii_uppercase());
    assert_eq!(gaia_upper.verify_ble_fail_closed(), Ok(()));
    assert_eq!(
        gaia_upper.unique_unit_key(),
        Ok("ble:11:22:33:44:55:66".to_owned())
    );

    let ota_only = valid_ble_identity(OTA_SERVICE_UUID);
    assert_eq!(ota_only.verify_ble_fail_closed(), Ok(()));
}

#[test]
fn activation_fence_invalidates_stale_generations_and_is_idempotent_on_deactivate() {
    let fence = ActivationFence::new();
    assert_eq!(
        fence.state(),
        FenceState {
            generation: 0,
            active: false
        }
    );
    assert!(!fence.is_live(0));

    let g1 = fence.activate();
    assert_eq!(g1, 1);
    assert!(fence.is_live(g1));

    // 陈旧代际失活请求不能关闭当前代际 g1。
    assert_eq!(
        fence.deactivate(g1.wrapping_add(9)),
        DeactivateOutcome::StaleGeneration {
            expected: 10,
            current_generation: g1,
        }
    );
    assert!(fence.is_live(g1));

    // 系统休眠强制推进代际并失活；随后的旧回调 deactivate(g1) 必须幂等返回 AlreadyInactive。
    let g_sleep = fence.invalidate_for_sleep();
    assert_eq!(g_sleep, 2);
    assert!(!fence.is_live(g1));
    assert!(!fence.is_live(g_sleep));
    assert_eq!(
        fence.deactivate(g1),
        DeactivateOutcome::AlreadyInactive {
            current_generation: g_sleep
        }
    );

    // 重新唤醒激活后获得新代际 g3，旧代际 g1/g2 保持永久失效。
    let g3 = fence.activate();
    assert_eq!(g3, 3);
    assert!(fence.is_live(g3));
    assert!(!fence.is_live(g1));
    assert!(!fence.is_live(g_sleep));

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

#[test]
fn unique_unit_key_rejects_placeholder_ble_address_and_handles_blank_usb_serial() {
    let placeholder_ble = PhysicalDeviceIdentity {
        usb_serial: None,
        hid_usb_ancestor_path: None,
        ble_address: Some(STOCK_GAIA_PLACEHOLDER_SN.to_owned()),
        ..valid_usb_identity()
    };
    assert_eq!(
        placeholder_ble.unique_unit_key(),
        Err(IdentityRejection::PlaceholderSerial {
            serial: STOCK_GAIA_PLACEHOLDER_SN.to_owned(),
        })
    );

    let blank_serial = PhysicalDeviceIdentity {
        usb_serial: Some("   ".to_owned()),
        hid_usb_ancestor_path: None,
        ble_address: None,
        ..valid_usb_identity()
    };
    assert_eq!(
        blank_serial.unique_unit_key(),
        Err(IdentityRejection::MissingPhysicalAncestorPath)
    );
}
