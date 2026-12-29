//! Core domain enums and state structs shared across transports, core, CLI, and UI.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::ProtocolError;

/// Hardware audio input source (`*(u8*)0x4E557`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[repr(u8)]
pub enum InputSource {
    Bluetooth = 0,
    Usb = 1,
    Aux = 2,
    Optical = 3,
    Coax = 4,
}

impl InputSource {
    /// Returns the firmware's internal `MODE` (`*(u8*)0x4E4C0`) corresponding to this source.
    ///
    /// USB uses `6` when active and `19` while waiting for enumeration.
    pub const fn internal_mode(self) -> u8 {
        match self {
            Self::Bluetooth => 4,
            Self::Usb => 6,
            Self::Aux => 7,
            Self::Optical => 9,
            Self::Coax => 8,
        }
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_internal_mode(mode: u8) -> Option<Self> {
        match mode {
            4 => Some(Self::Bluetooth),
            6 | 19 => Some(Self::Usb),
            7 => Some(Self::Aux),
            8 => Some(Self::Coax),
            9 => Some(Self::Optical),
            _ => None,
        }
    }
}

impl TryFrom<u8> for InputSource {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Bluetooth),
            1 => Ok(Self::Usb),
            2 => Ok(Self::Aux),
            3 => Ok(Self::Optical),
            4 => Ok(Self::Coax),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "InputSource",
                value,
            }),
        }
    }
}

/// `HiFi4` DSP equalizer preset slot (`*(u8*)0x4E4F4`, NVRAM key `0xF3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[repr(u8)]
pub enum EqPreset {
    Monitor = 0,
    Music = 1,
    Cinema = 2,
    Game = 3,
    /// Undocumented stock flat slot (`eq_classic.eq`).
    HiddenFlat4 = 4,
    /// Undocumented stock flat slot (`eq_country.eq`).
    HiddenFlat5 = 5,
    /// Custom 8-band parametric EQ (`0x3F`).
    CustomPeq = 63,
}

impl EqPreset {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

impl TryFrom<u8> for EqPreset {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Monitor),
            1 => Ok(Self::Music),
            2 => Ok(Self::Cinema),
            3 => Ok(Self::Game),
            4 => Ok(Self::HiddenFlat4),
            5 => Ok(Self::HiddenFlat5),
            63 => Ok(Self::CustomPeq),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "EqPreset",
                value,
            }),
        }
    }
}

/// Parametric EQ biquad filter type on the USB HID `0x09` wire protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[repr(u8)]
pub enum FilterType {
    Off = 0,
    LowShelf = 1,
    Peaking = 2,
    HighShelf = 3,
    LowPass = 4,
    HighPass = 5,
}

impl FilterType {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

impl TryFrom<u8> for FilterType {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Off),
            1 => Ok(Self::LowShelf),
            2 => Ok(Self::Peaking),
            3 => Ok(Self::HighShelf),
            4 => Ok(Self::LowPass),
            5 => Ok(Self::HighPass),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "FilterType",
                value,
            }),
        }
    }
}

/// Single parametric EQ band (`0..=7`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PeqBand {
    pub index: u8,
    pub freq_hz: u16,
    pub q: f32,
    pub gain_db: f32,
    pub filter_type: FilterType,
}

impl PeqBand {
    /// Creates a flat (bypassed) PEQ band at the given index and center frequency.
    pub const fn flat(index: u8, freq_hz: u16) -> Self {
        Self {
            index,
            freq_hz,
            q: 1.0,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        }
    }
}

/// Detected firmware capability track (ADR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum FirmwareTrack {
    /// Stock official `1.2.5` (or earlier `1.2.3`/`1.2.4`) firmware.
    Stock125,
    /// Unified custom firmware `v2-lite` (UAC1 FU2 + flash-wear fix + HID `0x30`/`0x2D` + OTA guard).
    V2Lite,
    /// Unified custom firmware `v2-full` (full dynamic auto-sleep, LED RGB, snapshot, BLE F31).
    V2Full,
}

/// Capability matrix derived from probing the connected MM3A unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeviceCapabilities {
    pub track: FirmwareTrack,
    pub supports_uac_master_vol: bool,
    pub supports_volatile_pre_gain: bool,
    pub supports_explicit_flash_save: bool,
    pub supports_hid_input_switch: bool,
    pub supports_hid_lr_reverse: bool,
    pub supports_hid_auto_sleep: bool,
    pub supports_hid_master_vol: bool,
    pub supports_hid_led_rgb: bool,
    pub supports_hid_snapshot: bool,
    pub supports_hid_boot_config: bool,
    pub supports_ble_gaia_f5: bool,
    pub supports_ble_gaia_f14: bool,
    pub supports_ble_gaia_f16: bool,
    pub supports_ble_gaia_f23: bool,
    pub supports_ble_gaia_f24: bool,
    pub supports_ble_gaia_f30: bool,
    pub supports_ble_gaia_f31: bool,
    pub supports_v2_ota_reboot_guard: bool,
    /// True on stock `1.2.5`: every changed `HID 0x23` write flushes internal SPI NOR Flash!
    pub has_stock_pre_gain_flash_wear_bug: bool,
    /// True on stock `1.2.5`: disabled `HID 0x2E` returns `(1, 0x44)` (Errata E-08).
    pub has_stock_off_timer_readback_bug: bool,
}

impl DeviceCapabilities {
    pub const fn for_track(track: FirmwareTrack) -> Self {
        match track {
            FirmwareTrack::Stock125 => Self {
                track,
                supports_uac_master_vol: false,
                supports_volatile_pre_gain: false,
                supports_explicit_flash_save: false,
                supports_hid_input_switch: false,
                supports_hid_lr_reverse: false,
                supports_hid_auto_sleep: false,
                supports_hid_master_vol: false,
                supports_hid_led_rgb: false,
                supports_hid_snapshot: false,
                supports_hid_boot_config: false,
                supports_ble_gaia_f5: true,
                supports_ble_gaia_f14: true,
                supports_ble_gaia_f16: true,
                supports_ble_gaia_f23: false,
                supports_ble_gaia_f24: true,
                supports_ble_gaia_f30: true,
                supports_ble_gaia_f31: false,
                supports_v2_ota_reboot_guard: false,
                has_stock_pre_gain_flash_wear_bug: true,
                has_stock_off_timer_readback_bug: true,
            },
            FirmwareTrack::V2Lite => Self {
                track,
                supports_uac_master_vol: true,
                supports_volatile_pre_gain: true,
                supports_explicit_flash_save: true,
                supports_hid_input_switch: true,
                supports_hid_lr_reverse: true,
                supports_hid_auto_sleep: false,
                supports_hid_master_vol: false,
                supports_hid_led_rgb: false,
                supports_hid_snapshot: false,
                supports_hid_boot_config: false,
                supports_ble_gaia_f5: true,
                supports_ble_gaia_f14: true,
                supports_ble_gaia_f16: true,
                supports_ble_gaia_f23: true,
                supports_ble_gaia_f24: true,
                supports_ble_gaia_f30: true,
                supports_ble_gaia_f31: false,
                supports_v2_ota_reboot_guard: true,
                has_stock_pre_gain_flash_wear_bug: false,
                has_stock_off_timer_readback_bug: true,
            },
            FirmwareTrack::V2Full => Self {
                track,
                supports_uac_master_vol: true,
                supports_volatile_pre_gain: true,
                supports_explicit_flash_save: true,
                supports_hid_input_switch: true,
                supports_hid_lr_reverse: true,
                supports_hid_auto_sleep: true,
                supports_hid_master_vol: true,
                supports_hid_led_rgb: true,
                supports_hid_snapshot: true,
                supports_hid_boot_config: true,
                supports_ble_gaia_f5: true,
                supports_ble_gaia_f14: true,
                supports_ble_gaia_f16: true,
                supports_ble_gaia_f23: true,
                supports_ble_gaia_f24: true,
                supports_ble_gaia_f30: true,
                supports_ble_gaia_f31: true,
                supports_v2_ota_reboot_guard: true,
                has_stock_pre_gain_flash_wear_bug: false,
                has_stock_off_timer_readback_bug: false,
            },
        }
    }
}

/// Real-time stereo hardware peak VU telemetry (`0x14366`/`0x1436A`/`0x14368` + `SYS+0x52`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StereoVuTelemetry {
    pub left_peak: u16,
    pub right_peak: u16,
    pub average_peak: u16,
    pub sample_rate_hz: Option<u32>,
    pub clipping: bool,
}

/// WS2812B 24-bit RGB LED configuration (`HID 0x25` / BLE GAIA F31 `op 0x05/0x06`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LedConfig {
    /// `false` = stock per-input color mapping; `true` = custom `(r, g, b)`.
    pub custom_rgb_enabled: bool,
    /// Global brightness scale (`0` = complete blackout across all inputs, `255` = 100%).
    pub brightness: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub persist: bool,
}

impl Default for LedConfig {
    fn default() -> Self {
        Self {
            custom_rgb_enabled: false,
            brightness: 255,
            r: 10,
            g: 10,
            b: 10,
            persist: true,
        }
    }
}

/// Auto-sleep and countdown power-off timer configuration (`HID 0x39`/`0x2A`/`0x2E`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SleepConfig {
    pub auto_sleep_enabled: bool,
    /// Custom no-signal standby threshold in seconds (`0` = stock `1,139` s, or `60..=65534`).
    pub timeout_sec: u16,
    pub off_timer_enabled: bool,
    pub off_timer_minutes: u8,
}

/// Unified atomic snapshot of MM3A device state (`HID 0x26` / BLE F31 `op 0x07` / composed stock reads).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DeviceSnapshot {
    pub track: FirmwareTrack,
    pub firmware_version: String,
    pub source: InputSource,
    pub internal_mode: u8,
    pub master_volume: u8,
    pub muted: bool,
    pub eq_preset: EqPreset,
    pub pre_gain_db: f32,
    pub lr_reverse: bool,
    pub led: LedConfig,
    pub sleep: SleepConfig,
    pub sample_rate_hz: Option<u32>,
    pub ldac_hires: bool,
    pub prompt_tone_muted: bool,
    pub boot_default_source: Option<InputSource>,
    pub usb_keepalive_enabled: bool,
    pub awake: bool,
    pub active_boot_slot: Option<u8>,
    pub vu: Option<StereoVuTelemetry>,
}

/// Low-level diagnostic and debug commands for engineering consoles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DebugCommand {
    /// Send a raw HID `0x4B` frame (`op`, `cmd`, `payload`).
    RawHid { op: u8, cmd: u8, payload: Vec<u8> },
    /// Send a raw BLE GAIA PDU (enforced `<= 20 B`).
    RawGaia { pdu: Vec<u8> },
    /// Query firmware version (`HID 0x0C` or GAIA `00 1D 00 05`).
    ReadFirmwareVersion,
    /// Query `HID 0x26` atomic snapshot (`page = 0` core, `page = 1` VU telemetry).
    ReadSnapshot { page: u8 },
    /// Query `HID 0x2E` off-timer raw state (useful for verifying Errata E-08).
    ReadOffTimer,
    /// Stock `HID 0x05`: clears Bluetooth link keys AND immediately powers off (`MODE = 12`).
    /// Errata E-11: NOT an EQ reset!
    ClearBtPairAndPowerOff { confirmed: bool },
}

/// Maps MM3A `SYS+0x52` (`*(u8*)0x4E53E`) sample-rate class byte to Hz.
pub const fn sample_rate_from_sys52(code: u8) -> Option<u32> {
    match code {
        0 => Some(48_000),
        1 => Some(44_100),
        10 => Some(96_000),
        11 => Some(88_200),
        _ => None,
    }
}
