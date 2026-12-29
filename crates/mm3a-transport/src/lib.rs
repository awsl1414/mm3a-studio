//! Cross-platform transport traits, fail-closed physical identity matching,
//! sleep/wake `ActivationFence`, and deterministic `InMemoryMockTransport`.

pub mod fence;
pub mod identity;
pub mod mock;
#[cfg(feature = "native-ble")]
pub mod native_ble;
#[cfg(feature = "native-hid")]
pub mod native_hid;
pub mod traits;

pub use fence::{ActivationFence, DeactivateOutcome, FenceState};
pub use identity::{IdentityRejection, PhysicalDeviceIdentity};
pub use mock::InMemoryMockTransport;
pub use traits::{BleTransport, HidTransport, TransportError};

#[cfg(test)]
mod tests {
    use mm3a_protocol::FirmwareTrack;
    use mm3a_protocol::constants::{HID_REPORT_LEN, USB_PID, USB_VID};

    use super::*;

    #[test]
    fn identity_gate_is_strictly_fail_closed_against_name_spoofing() {
        // Spoofed device named "MOONDROP MM3A" with missing VID/PID or mismatched USB ancestor.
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
            spoofed_name_only.verify_usb_fail_closed(),
            Err(IdentityRejection::MissingUsbVidPid)
        );

        let mismatched_ancestor = PhysicalDeviceIdentity {
            usb_vid: Some(USB_VID),
            usb_pid: Some(USB_PID),
            hid_usb_ancestor_path: Some("IOService:/usb/hub1/port1".to_owned()),
            audio_usb_ancestor_path: Some("IOService:/usb/hub1/port2".to_owned()),
            hid_has_report_4b: true,
            usb_serial: Some("SN1234567890".to_owned()),
            ble_address: None,
            advertised_name: Some("MOONDROP MM3A".to_owned()),
        };
        assert!(matches!(
            mismatched_ancestor.verify_usb_fail_closed(),
            Err(IdentityRejection::AncestorMismatch { .. })
        ));

        let valid = PhysicalDeviceIdentity {
            audio_usb_ancestor_path: Some("IOService:/usb/hub1/port1".to_owned()),
            ..mismatched_ancestor
        };
        assert_eq!(valid.verify_usb_fail_closed(), Ok(()));
        // Placeholder SN1234567890 must NOT be selected as unique key; falls back to USB path.
        assert_eq!(
            valid.unique_unit_key().unwrap(),
            "usb-path:IOService:/usb/hub1/port1"
        );
    }

    #[test]
    fn activation_fence_deactivate_is_idempotent_on_inactive_state() {
        let fence = ActivationFence::new();
        // Calling deactivate before any activate must be a harmless no-op.
        assert_eq!(
            fence.deactivate(0),
            DeactivateOutcome::AlreadyInactive {
                current_generation: 0
            }
        );

        let g1 = fence.activate();
        assert_eq!(g1, 1);
        assert!(fence.is_live(g1));

        // Simulate macOS sleep invalidation followed by delayed deactivate(g1) callback.
        let sleep_gen = fence.invalidate_for_sleep();
        assert_eq!(sleep_gen, 2);
        assert!(!fence.is_live(g1));
        assert_eq!(
            fence.deactivate(g1),
            DeactivateOutcome::AlreadyInactive {
                current_generation: 2
            }
        );

        // Subsequent wake re-activation MUST succeed cleanly without wedging!
        let g3 = fence.activate();
        assert_eq!(g3, 3);
        assert!(fence.is_live(g3));

        // Stale deactivate(g1) while g3 is active must be ignored.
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
        // Repeated deactivate on already-inactive state remains idempotent.
        assert_eq!(
            fence.deactivate(g3),
            DeactivateOutcome::AlreadyInactive {
                current_generation: g3
            }
        );
    }

    #[tokio::test]
    async fn mock_transport_drains_stale_reports() {
        let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);
        for _ in 0..5 {
            mock.push_stale_hid_report([0x4B; HID_REPORT_LEN]);
        }
        let drained = mock.drain_stale_reports(64).await.unwrap();
        assert_eq!(drained, 5);
        assert_eq!(mock.read_report(0).await.unwrap(), None);
    }
}
