//! Verified hardware, USB HID `0x4B`, BLE GAIA, and BLE `FF15` OTA constants
//! for MOONDROP MM3A (`MD-SP-007`, Bluetrum `BT8961B` + dual `ACM8625S`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// USB Vendor ID (`0x35D8`, MOONDROP / Bluetrum MM3A).
pub const USB_VID: u16 = 0x35D8;
/// USB Product ID (`0x012E`, MM3A).
pub const USB_PID: u16 = 0x012E;
/// Vendor-specific HID usage page exposing report `0x4B`.
pub const HID_USAGE_PAGE: u16 = 0x008C;
/// Sole accepted USB HID Report ID (`0x54` is dropped at `0x1000C06A`).
pub const HID_REPORT_ID: u8 = 0x4B;
/// Fixed 64-byte USB interrupt HID report length (including leading `0x4B`).
pub const HID_REPORT_LEN: usize = 64;

/// HID operation code: host-to-device write.
pub const HID_OP_WRITE: u8 = 0x01;
/// HID operation code: host-to-device read / device-to-host read response.
pub const HID_OP_READ: u8 = 0x80;
/// Maximum non-blocking reads performed to drain stale HIDAPI queue entries (ADR-007).
pub const HID_STALE_DRAIN_LIMIT: usize = 64;

/// BLE GAIA GATT service UUID (`00001100-...`).
pub const GAIA_SERVICE_UUID: &str = "00001100-d102-11e1-9b23-00025b00a5a5";
/// BLE GAIA RX characteristic UUID (host writes commands here).
pub const GAIA_RX_CHAR_UUID: &str = "00001101-d102-11e1-9b23-00025b00a5a5";
/// BLE GAIA TX characteristic UUID (speaker sends notifications here).
pub const GAIA_TX_CHAR_UUID: &str = "00001102-d102-11e1-9b23-00025b00a5a5";
/// Bluetrum / MOONDROP GAIA vendor prefix (`0x001D`).
pub const GAIA_VENDOR_ID: u16 = 0x001D;
/// Hard firmware BLE GAIA RX truncation limit enforced at `0x10021682` (`min(len, 0x14)`).
pub const BLE_GAIA_MAX_RX_LEN: usize = 20;

/// BLE FOTA GATT service UUID (`0000FF12-...`).
pub const OTA_SERVICE_UUID: &str = "0000FF12-0000-1000-8000-00805F9B34FB";
/// BLE FOTA TX notification characteristic UUID (`FF14`).
pub const OTA_TX_CHAR_UUID: &str = "0000FF14-0000-1000-8000-00805F9B34FB";
/// BLE FOTA RX write-without-response characteristic UUID (`FF15`).
pub const OTA_RX_CHAR_UUID: &str = "0000FF15-0000-1000-8000-00805F9B34FB";
/// Fixed 7-byte BLE `FF15` / Classic SPP FOTA authentication prelude.
pub const OTA_AUTH_HANDSHAKE: [u8; 7] = [0xCC, 0xAA, 0x55, 0xEE, 0x12, 0x19, 0xE4];
/// Final block commit ACK emitted by firmware after all 1,674 blocks pass readback CRC.
pub const OTA_FINAL_COMMIT_ACK: [u8; 3] = [0x90, 0x8B, 0xFF];
/// Default fresh-session FOTA token (avoids cross-client MD5/SHA256 resume mismatch, Errata E-13).
pub const OTA_DEFAULT_TOKEN: u32 = 0xFFFF_FFFF;
/// Minimum host BLE connection hold duration after `90 8B FF` to prevent stock 1.2.5 blue-LED hang.
pub const OTA_MIN_POST_COMMIT_HOLD_MS: u64 = 5_000;

/// Number of hardware master volume steps (`0..=16`, `-45.0..=0.0 dB`).
pub const MASTER_VOL_MAX: u8 = 16;
/// Number of stock/v2.0 user PEQ bands (`0..=7`).
pub const PEQ_BAND_COUNT: usize = 8;

/// Minimum `PRE_GAIN` value in dB (digital mute floor = `i16::MIN` = `-32768`).
pub const PRE_GAIN_MIN_DB: f32 = -128.0;
/// Maximum safe `PRE_GAIN` value in dB (strictly `<= 0.0 dB` to prevent digital clipping, Errata E-07).
pub const PRE_GAIN_MAX_DB: f32 = 0.0;
/// Raw Q8.8 mute floor (`-128.0 dB`).
pub const PRE_GAIN_MUTE_Q88: i16 = i16::MIN;

/// Stock `1.2.5` `HID 0x2E` (`OFF_TIMER`) buggy GET payload when timer is disabled (`0xFFFFFFFF / 60`).
/// See Errata E-08.
pub const STOCK_OFF_TIMER_DISABLED_BUG: (u8, u8) = (0x01, 0x44);
/// Hardcoded placeholder serial number returned by stock `HID 0x2C` (Errata E-09).
pub const STOCK_PLACEHOLDER_SN: &str = "SN1234567890";
/// Hardcoded placeholder SKU returned by stock `HID 0x2C` when `in[4] == 1` (Errata E-09).
pub const STOCK_PLACEHOLDER_SKU: &str = "SKU001";

/// Official MOONDROP product catalog UUID for MM3A.
pub const MM3A_PRODUCT_UUID: &str = "7898e618-1559-4bf4-8edc-79924a796906";
/// Verified `.fot` firmware container size (`1,674 * 512` bytes).
pub const FOT_CONTAINER_SIZE: usize = 857_088;
/// Verified Bluetrum ROM Product ID for MM3A.
pub const FOT_ROM_PRODUCT_ID: u32 = 0xC6A3_A868;

/// Machine-readable protocol metadata exported by `mm3a-cli protocol info`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProtocolInfo {
    pub model: String,
    pub product_uuid: String,
    pub usb_vid: u16,
    pub usb_pid: u16,
    pub hid_usage_page: u16,
    pub hid_report_id: u8,
    pub hid_report_len: usize,
    pub gaia_service_uuid: String,
    pub gaia_rx_char_uuid: String,
    pub gaia_tx_char_uuid: String,
    pub ble_gaia_max_rx_len: usize,
    pub ota_service_uuid: String,
    pub ota_rx_char_uuid: String,
    pub ota_tx_char_uuid: String,
    pub ota_auth_handshake_hex: String,
    pub ota_min_post_commit_hold_ms: u64,
    pub fot_container_size: usize,
    pub fot_rom_product_id: u32,
    pub pre_gain_min_db: f32,
    pub pre_gain_max_db: f32,
    pub master_vol_max: u8,
    pub peq_band_count: usize,
    pub audio_usb_class: String,
    pub bluetooth_hi_res_codec: String,
}

impl Default for ProtocolInfo {
    fn default() -> Self {
        Self {
            model: "MOONDROP MM3A (MD-SP-007)".to_owned(),
            product_uuid: MM3A_PRODUCT_UUID.to_owned(),
            usb_vid: USB_VID,
            usb_pid: USB_PID,
            hid_usage_page: HID_USAGE_PAGE,
            hid_report_id: HID_REPORT_ID,
            hid_report_len: HID_REPORT_LEN,
            gaia_service_uuid: GAIA_SERVICE_UUID.to_owned(),
            gaia_rx_char_uuid: GAIA_RX_CHAR_UUID.to_owned(),
            gaia_tx_char_uuid: GAIA_TX_CHAR_UUID.to_owned(),
            ble_gaia_max_rx_len: BLE_GAIA_MAX_RX_LEN,
            ota_service_uuid: OTA_SERVICE_UUID.to_owned(),
            ota_rx_char_uuid: OTA_RX_CHAR_UUID.to_owned(),
            ota_tx_char_uuid: OTA_TX_CHAR_UUID.to_owned(),
            ota_auth_handshake_hex: "ccaa55ee1219e4".to_owned(),
            ota_min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            fot_container_size: FOT_CONTAINER_SIZE,
            fot_rom_product_id: FOT_ROM_PRODUCT_ID,
            pre_gain_min_db: PRE_GAIN_MIN_DB,
            pre_gain_max_db: PRE_GAIN_MAX_DB,
            master_vol_max: MASTER_VOL_MAX,
            peq_band_count: PEQ_BAND_COUNT,
            audio_usb_class: "UAC 1.0 (16/24-bit, 44.1/48/88.2/96 kHz)".to_owned(),
            bluetooth_hi_res_codec: "Sony LDAC (0x012D:0x00AA, up to 96 kHz / 990 kbps)".to_owned(),
        }
    }
}
