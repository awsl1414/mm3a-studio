//! 传输层、核心层、CLI 与界面共享的核心领域枚举和状态结构。

use serde::{Deserialize, Serialize};

use crate::constants::{
    INTERNAL_MODE_AUX, INTERNAL_MODE_BT, INTERNAL_MODE_COAX, INTERNAL_MODE_OPTICAL,
    INTERNAL_MODE_USB, INTERNAL_MODE_USB_WAIT_ENUM, LED_BRIGHTNESS_MAX, SYS52_RATE_44K1,
    SYS52_RATE_48K, SYS52_RATE_88K2, SYS52_RATE_96K, V2_NVRAM_DEFAULT_CUSTOM_RGB,
};
use crate::error::ProtocolError;
use crate::nvram::{V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_USB_KEEPALIVE};

/// `XCOD+0x97AFC` 固件滤波器编码查表：协议枚举 `0..=5` → 固件内部字节。
pub const FILTER_TYPE_TO_INTERNAL_LUT: [u8; 6] = [0xFF, 0x03, 0x00, 0x04, 0x01, 0x02];

/// 显式危险硬件操作确认凭证（用于防误触触发 `HID 0x05` 清配对并关机，勘误 E-11）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DangerousActionConfirm {
    Confirmed,
}

/// 硬件音频输入源（`*(u8*)0x4E557`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[repr(u8)]
pub enum InputSource {
    Bluetooth = 0,
    Usb = 1,
    Aux = 2,
    Optical = 3,
    Coax = 4,
}

impl InputSource {
    /// 返回该输入源对应的固件内部 `MODE`（`*(u8*)0x4E4C0`）。
    ///
    /// USB 在激活态为 `6`，等待枚举期间为 `19`。
    pub const fn internal_mode(self) -> u8 {
        match self {
            Self::Bluetooth => INTERNAL_MODE_BT,
            Self::Usb => INTERNAL_MODE_USB,
            Self::Aux => INTERNAL_MODE_AUX,
            Self::Optical => INTERNAL_MODE_OPTICAL,
            Self::Coax => INTERNAL_MODE_COAX,
        }
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_internal_mode(mode: u8) -> Option<Self> {
        match mode {
            INTERNAL_MODE_BT => Some(Self::Bluetooth),
            INTERNAL_MODE_USB | INTERNAL_MODE_USB_WAIT_ENUM => Some(Self::Usb),
            INTERNAL_MODE_AUX => Some(Self::Aux),
            INTERNAL_MODE_COAX => Some(Self::Coax),
            INTERNAL_MODE_OPTICAL => Some(Self::Optical),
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

/// `HiFi4` DSP 均衡器预设槽位（`*(u8*)0x4E4F4`，NVRAM 键 `0xF3`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[repr(u8)]
pub enum EqPreset {
    Monitor = 0,
    Music = 1,
    Cinema = 2,
    Game = 3,
    /// 原厂未公开的平直槽位（`eq_classic.eq`）。
    HiddenFlat4 = 4,
    /// 原厂未公开的平直槽位（`eq_country.eq`）。
    HiddenFlat5 = 5,
    /// 自定义 8 段参数均衡器（`0x3F`）。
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

/// `USB HID 0x09` 线协议中的参数均衡器 Biquad 滤波器类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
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

    /// 查表 `XCOD+0x97AFC`：将协议枚举编码为 `RAM 0x24FF0` / `GAIA F5` 内部滤波器字节。
    pub const fn to_internal_byte(self) -> u8 {
        FILTER_TYPE_TO_INTERNAL_LUT[self as usize]
    }

    /// 反向查表 `XCOD+0x97AF4`：将固件内部滤波器字节解码为协议枚举。
    pub fn from_internal_byte(byte: u8) -> Result<Self, ProtocolError> {
        match byte {
            0xFF => Ok(Self::Off),
            0x03 => Ok(Self::LowShelf),
            0x00 => Ok(Self::Peaking),
            0x04 => Ok(Self::HighShelf),
            0x01 => Ok(Self::LowPass),
            0x02 => Ok(Self::HighPass),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "InternalFilterType",
                value: byte,
            }),
        }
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

/// 单个参数均衡器频段（`0..=7`）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PeqBand {
    pub index: u8,
    pub freq_hz: u16,
    pub q: f32,
    pub gain_db: f32,
    pub filter_type: FilterType,
}

impl PeqBand {
    /// 创建指定索引与中心频率的 0 dB 平直（旁路）`PEQ` 频段。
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

/// 探测到的固件能力轨道（ADR-001）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum FirmwareTrack {
    /// 官方原厂 `1.2.5`（及更早的 `1.2.3`/`1.2.4`）固件。
    Stock125,
    /// 统一自定义固件 `v2-lite`（UAC1 FU2 + Flash 磨损修复 + HID `0x30`/`0x2D` + OTA 保护）。
    V2Lite,
    /// 统一自定义固件 `v2-full`（动态自动休眠、LED RGB、原子快照、BLE F31）。
    V2Full,
    /// 统一自定义固件 `v2-debug`（`v2_profile_id == 3`，仅只读诊断扩展，永久禁用 `HID 0x3A`）。
    V2Debug,
}

/// 根据已连接 MM3A 设备探测结果派生的能力矩阵。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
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
    /// 在原厂 `1.2.5` 上为 `true`：每次数值变化的 `HID 0x23` 写入都会触发内部 SPI NOR Flash 擦写。
    pub has_stock_pre_gain_flash_wear_bug: bool,
    /// 在原厂 `1.2.5` 上为 `true`：禁用 `HID 0x2E` 时错误返回 `(1, 0x44)`（勘误 E-08）。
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
            FirmwareTrack::V2Full | FirmwareTrack::V2Debug => Self {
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

/// 实时立体声硬件峰值 VU 遥测（`0x14366`/`0x1436A`/`0x14368`、`SYS+0x52` 与蓝牙状态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StereoVuTelemetry {
    pub left_peak: u16,
    pub right_peak: u16,
    pub average_peak: u16,
    pub sample_rate_hz: Option<u32>,
    pub clipping: bool,
    #[serde(default)]
    pub bt_state: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bt_codec: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bt_latency_ms: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bt_game_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bt_link_count: Option<u8>,
}

/// 开机默认输入源与持久化标志位配置（`HID 0x29` / `BLE GAIA F31 op 0x08/0x09`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct BootConfig {
    /// 开机默认输入源；`None` 表示 `0xFF`（沿用关机前输入源）。
    pub boot_default_source: Option<InputSource>,
    /// `v2_cfg_ram.flags` 原始位图。
    pub v2_flags: u8,
    /// 开机提示音静音状态（`SYS+0x60` / `v2_flags bit 3`）。
    pub prompt_tone_muted: bool,
}

impl BootConfig {
    pub const fn boot_source_override_enabled(&self) -> bool {
        (self.v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0
    }

    pub const fn usb_keepalive_enabled(&self) -> bool {
        (self.v2_flags & V2_FLAG_USB_KEEPALIVE) != 0
    }
}

/// WS2812B 24-bit RGB LED 配置（`HID 0x25` / BLE GAIA F31 `op 0x05/0x06`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct LedConfig {
    /// `false` 为原厂按输入源映射颜色；`true` 为自定义 `(r, g, b)`。
    pub custom_rgb_enabled: bool,
    /// 全局亮度缩放（`0` 为全输入源完全熄灯，`255` 为 100%）。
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
            brightness: LED_BRIGHTNESS_MAX,
            r: V2_NVRAM_DEFAULT_CUSTOM_RGB[0],
            g: V2_NVRAM_DEFAULT_CUSTOM_RGB[1],
            b: V2_NVRAM_DEFAULT_CUSTOM_RGB[2],
            persist: true,
        }
    }
}

/// 自动休眠与定时关机倒计时配置（`HID 0x39`/`0x2A`/`0x2E`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct SleepConfig {
    pub auto_sleep_enabled: bool,
    /// 无信号待机超时秒数（`0` 表示原厂默认 `1,139` s，自定义范围为 `60..=65534`）。
    pub timeout_sec: u16,
    pub off_timer_enabled: bool,
    pub off_timer_minutes: u8,
}

/// 统一的 MM3A 设备状态原子快照（来自 `HID 0x26`、BLE F31 `op 0x07` 或原厂组合读取）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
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
    /// `HID 0x26 page=0` 上报的固件实时灯态 `SYS+0x5B`（`0..=6`）。
    #[serde(default)]
    pub led_state: Option<u8>,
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

/// 面向工程诊断控制台的底层调试命令。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DebugCommand {
    /// 发送原始 `HID 0x4B` 帧（`op`、`cmd`、`payload`）；硬拒绝 `0x3A` 与 `0x05` 旁路。
    RawHid { op: u8, cmd: u8, payload: Vec<u8> },
    /// 发送原始 BLE GAIA PDU（入站 BLE RX 强制限制 `<= 20 B`）。
    RawGaia { pdu: Vec<u8> },
    /// 查询固件版本（`HID 0x0C` 或 GAIA `00 1D 00 05`）。
    ReadFirmwareVersion,
    /// 查询 `HID 0x26` 原子快照（`page = 0` 核心状态，`page = 1` VU 遥测）。
    ReadSnapshot { page: u8 },
    /// 查询 `HID 0x2E` 定时关机原始状态（用于验证勘误 E-08）。
    ReadOffTimer,
    /// 原厂 `HID 0x05`：清空蓝牙配对表并立即关机（`MODE = 12`）。
    /// 勘误 E-11：此命令不是 EQ 重置。
    ClearBtPairAndPowerOff { confirmed: bool },
}

/// 将 MM3A `SYS+0x52`（`*(u8*)0x4E53E`）采样率编码字节映射为 Hz。
pub const fn sample_rate_from_sys52(code: u8) -> Option<u32> {
    match code {
        SYS52_RATE_48K => Some(48_000),
        SYS52_RATE_44K1 => Some(44_100),
        SYS52_RATE_96K => Some(96_000),
        SYS52_RATE_88K2 => Some(88_200),
        _ => None,
    }
}
