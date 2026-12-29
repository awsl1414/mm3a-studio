//! Native USB HID enumeration helper backed by `hidapi` (enabled via `native-hid` feature).

use hidapi::HidApi;
use mm3a_protocol::constants::{HID_USAGE_PAGE, USB_PID, USB_VID};

use crate::traits::TransportError;

/// Summary of an enumerated physical MM3A HID interface from `hidapi`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumeratedHidDevice {
    pub path: String,
    pub serial_number: Option<String>,
    pub product_string: Option<String>,
    pub usage_page: u16,
    pub interface_number: i32,
}

/// Enumerates connected USB HID interfaces matching MM3A's `VID:PID` (`0x35D8:0x012E`).
pub fn enumerate_mm3a_hid_devices() -> Result<Vec<EnumeratedHidDevice>, TransportError> {
    let api = HidApi::new().map_err(|err| TransportError::Io {
        message: format!("hidapi initialization failed: {err}"),
    })?;

    let mut out = Vec::new();
    for info in api.device_list() {
        if info.vendor_id() == USB_VID
            && info.product_id() == USB_PID
            && (info.usage_page() == HID_USAGE_PAGE || info.usage_page() == 0)
        {
            out.push(EnumeratedHidDevice {
                path: info.path().to_string_lossy().into_owned(),
                serial_number: info.serial_number().map(str::to_owned),
                product_string: info.product_string().map(str::to_owned),
                usage_page: info.usage_page(),
                interface_number: info.interface_number(),
            });
        }
    }
    Ok(out)
}
