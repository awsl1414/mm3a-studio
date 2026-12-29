//! Fail-closed physical USB/BLE device identity verification (ADR-007).
//!
//! Never trusts device display names alone (e.g. `"MM3A"` substring matching); requires
//! matching USB `VID:PID`, presence of HID report `0x4B`, and a single shared physical USB
//! ancestor path between the active OS audio output endpoint and the HID interface.

use mm3a_protocol::constants::{STOCK_PLACEHOLDER_SKU, STOCK_PLACEHOLDER_SN, USB_PID, USB_VID};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Observed hardware identity attributes gathered from OS audio & HID/BLE subsystems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PhysicalDeviceIdentity {
    pub usb_vid: Option<u16>,
    pub usb_pid: Option<u16>,
    /// Platform-specific physical USB device ancestor path
    /// (`IOUSBHostDevice` registry path on macOS, `SetupAPI` `ContainerID` on Windows, `udev` syspath on Linux).
    pub hid_usb_ancestor_path: Option<String>,
    /// Physical USB ancestor path resolved from the currently active OS default audio output device.
    pub audio_usb_ancestor_path: Option<String>,
    /// Whether the HID Report Descriptor explicitly contains Report ID `0x4B` (`[0x85, 0x4B]`).
    pub hid_has_report_4b: bool,
    /// Optional USB string descriptor serial number (not stock `HID 0x2C` placeholder).
    pub usb_serial: Option<String>,
    /// Optional BLE MAC / peripheral identifier.
    pub ble_address: Option<String>,
    /// Display / advertised name (informational only; NEVER sufficient for authorization).
    pub advertised_name: Option<String>,
}

/// Reasons a physical identity fails fail-closed verification.
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum IdentityRejection {
    #[error("missing USB VID/PID (name-only matching is strictly forbidden)")]
    MissingUsbVidPid,

    #[error(
        "USB VID:PID mismatch: got 0x{actual_vid:04X}:0x{actual_pid:04X}, expected 0x{USB_VID:04X}:0x{USB_PID:04X}"
    )]
    UsbVidPidMismatch { actual_vid: u16, actual_pid: u16 },

    #[error("HID descriptor does not expose MM3A report ID 0x4B")]
    MissingReport4b,

    #[error("missing physical USB ancestor path on HID or audio endpoint (fail-closed)")]
    MissingPhysicalAncestorPath,

    #[error("HID ancestor `{hid_path}` does not match active audio output ancestor `{audio_path}`")]
    AncestorMismatch {
        hid_path: String,
        audio_path: String,
    },

    #[error("placeholder serial `{serial}` cannot uniquely identify a unit (Errata E-09)")]
    PlaceholderSerial { serial: String },
}

impl PhysicalDeviceIdentity {
    /// Fail-closed USB identity gate for desktop HID control and volume key interception.
    pub fn verify_usb_fail_closed(&self) -> Result<(), IdentityRejection> {
        let (Some(vid), Some(pid)) = (self.usb_vid, self.usb_pid) else {
            return Err(IdentityRejection::MissingUsbVidPid);
        };
        if vid != USB_VID || pid != USB_PID {
            return Err(IdentityRejection::UsbVidPidMismatch {
                actual_vid: vid,
                actual_pid: pid,
            });
        }
        if !self.hid_has_report_4b {
            return Err(IdentityRejection::MissingReport4b);
        }
        let hid_path = self
            .hid_usb_ancestor_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(IdentityRejection::MissingPhysicalAncestorPath)?;
        let audio_path = self
            .audio_usb_ancestor_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(IdentityRejection::MissingPhysicalAncestorPath)?;
        if hid_path != audio_path {
            return Err(IdentityRejection::AncestorMismatch {
                hid_path: hid_path.to_owned(),
                audio_path: audio_path.to_owned(),
            });
        }
        Ok(())
    }

    /// Returns true if `serial` is one of stock `1.2.5`'s hardcoded placeholders (Errata E-09).
    pub fn is_placeholder_serial(serial: &str) -> bool {
        let trimmed = serial.trim();
        trimmed.eq_ignore_ascii_case(STOCK_PLACEHOLDER_SN)
            || trimmed.eq_ignore_ascii_case(STOCK_PLACEHOLDER_SKU)
            || trimmed.eq_ignore_ascii_case("ABCDEF0123456789")
    }

    /// Validates that a multi-unit discriminator is not a stock placeholder string.
    pub fn unique_unit_key(&self) -> Result<String, IdentityRejection> {
        if let Some(serial) = self
            .usb_serial
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            && !Self::is_placeholder_serial(serial)
        {
            return Ok(format!("usb-sn:{serial}"));
        }
        if let Some(path) = self
            .hid_usb_ancestor_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Ok(format!("usb-path:{path}"));
        }
        if let Some(ble) = self
            .ble_address
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Ok(format!("ble:{ble}"));
        }
        if let Some(serial) = &self.usb_serial {
            return Err(IdentityRejection::PlaceholderSerial {
                serial: serial.clone(),
            });
        }
        Err(IdentityRejection::MissingPhysicalAncestorPath)
    }
}
