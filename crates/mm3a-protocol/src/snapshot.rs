//! MM3A 设备状态原子快照、VU 实时遥测、LED、休眠与开机配置数据结构。

use serde::{Deserialize, Serialize};

use crate::capabilities::FirmwareTrack;
use crate::constants::{
    HID_CAP_FINE_VOL_100, LED_BRIGHTNESS_MAX, MASTER_VOL_MAX_FINE, MASTER_VOL_MAX_LEGACY,
    SYS52_RATE_44K1, SYS52_RATE_48K, SYS52_RATE_88K2, SYS52_RATE_96K, V2_NVRAM_DEFAULT_CUSTOM_RGB,
};
use crate::error::ProtocolError;
use crate::nvram::{
    V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LED_MODE_MASK,
    V2_FLAG_LED_VU_RHYTHM, V2_FLAG_USB_KEEPALIVE,
};
use crate::types::{EqPreset, InputSource};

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
    /// `HID 0x26 page=1` `p[11]` 上报的硬件 PEQ 频段上限（旧固件全零时为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_peq_bands: Option<u8>,
    /// `HID 0x26 page=1` `p[12..14]` 上报的扩展能力位图（`p[12]`：`bit0 = HID_CAP_PEQ_18BAND`，`bit1 = HID_CAP_FINE_VOL_100`；`p[13]`：精确主音量上限）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ext_cap_bits: Option<u16>,
}

impl StereoVuTelemetry {
    /// 判断 `HID 0x26 page=1` 扩展能力字节 `p[12]` 是否置位 `HID_CAP_FINE_VOL_100`（`0x02`）。
    pub const fn supports_fine_vol_100(&self) -> bool {
        match self.ext_cap_bits {
            Some(bits) => (bits.to_le_bytes()[0] & HID_CAP_FINE_VOL_100) != 0,
            None => false,
        }
    }

    /// 从 `HID 0x26 page=1` `p[12..14]` 解析固件实报的精细主音量档位上限。
    ///
    /// 仅当 `p[12] & HID_CAP_FINE_VOL_100 != 0` 时返回 `Some(max_vol)`（优先取 `p[13] ∈ 1..=100`，若 `p[13] == 0` 回退 `100`）；
    /// 未置位时返回 `None`，避免对旧版 `v2.0`/`v2.1` 固件伪造 100 档能力。
    pub const fn reported_master_vol_max(&self) -> Option<u8> {
        let Some(bits) = self.ext_cap_bits else {
            return None;
        };
        let [cap_lo, reported] = bits.to_le_bytes();
        if (cap_lo & HID_CAP_FINE_VOL_100) == 0 {
            return None;
        }
        if reported >= 1 && reported <= MASTER_VOL_MAX_FINE {
            Some(reported)
        } else {
            Some(MASTER_VOL_MAX_FINE)
        }
    }
}

const fn default_snapshot_master_volume_max() -> u8 {
    MASTER_VOL_MAX_LEGACY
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

/// WS2812B 24-bit RGB 指示灯工作模式（`HID 0x25` / `BLE GAIA F31 op 0x05/0x06`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum LedMode {
    /// 原厂按输入源映射状态色 × 亮度（`mode = 0`，`bit2=0, bit6=0`）。
    #[default]
    Stock = 0,
    /// 自定义 24-bit RGB × 亮度（`mode = 1`，`bit2=1, bit6=0`）。
    CustomRgb = 1,
    /// `HiFi4` 音乐 VU 实时律动 × 亮度（`mode = 2`，`bit2=0, bit6=1`）。
    VuRhythm = 2,
}

impl LedMode {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// 按固件 `v2_cfg_t.flags` 确定性解码 LED 模式，遇互斥双置位 `(flags & 0x44) == 0x44` 强制拒绝。
    pub fn from_v2_flags(flags: u8) -> Result<Self, ProtocolError> {
        if (flags & V2_FLAG_LED_MODE_MASK) == V2_FLAG_LED_MODE_MASK {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_flags",
                reason: format!(
                    "LED 模式标志位违反互斥不变式（CUSTOM_RGB 与 VU_RHYTHM 同时置位）：0x{flags:02X}"
                ),
            });
        }
        if (flags & V2_FLAG_LED_VU_RHYTHM) != 0 {
            Ok(Self::VuRhythm)
        } else if (flags & V2_FLAG_LED_CUSTOM_RGB) != 0 {
            Ok(Self::CustomRgb)
        } else {
            Ok(Self::Stock)
        }
    }

    /// 将当前 LED 模式写入目标 `flags`（先清除互斥掩码 `0x44` 再置位对应位）。
    pub const fn apply_to_v2_flags(self, flags: u8) -> u8 {
        let cleared = flags & !V2_FLAG_LED_MODE_MASK;
        match self {
            Self::Stock => cleared,
            Self::CustomRgb => cleared | V2_FLAG_LED_CUSTOM_RGB,
            Self::VuRhythm => cleared | V2_FLAG_LED_VU_RHYTHM,
        }
    }
}

impl TryFrom<u8> for LedMode {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Stock),
            1 => Ok(Self::CustomRgb),
            2 => Ok(Self::VuRhythm),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "LedMode",
                value,
            }),
        }
    }
}

/// WS2812B 24-bit RGB LED 配置（`HID 0x25` / BLE GAIA F31 `op 0x05/0x06`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct LedConfig {
    /// WS2812B 工作模式（`stock` / `custom_rgb` / `vu_rhythm`）。
    #[serde(default)]
    pub mode: LedMode,
    /// 向后兼容镜像：`mode == LedMode::CustomRgb`（当外部旧 JSON 省略 `mode` 且传入 `custom_rgb_enabled: true` 时自动折算为 `LedMode::CustomRgb`）。
    #[serde(default)]
    pub custom_rgb_enabled: bool,
    /// 全局亮度缩放（`0` 为全输入源完全熄灯，`255` 为 100%）。
    pub brightness: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub persist: bool,
}

impl LedConfig {
    /// 以强类型 `LedMode` 构造内部字段完全一致的 `LedConfig`。
    pub const fn from_mode(mode: LedMode, brightness: u8, rgb: [u8; 3], persist: bool) -> Self {
        Self {
            mode,
            custom_rgb_enabled: matches!(mode, LedMode::CustomRgb),
            brightness,
            r: rgb[0],
            g: rgb[1],
            b: rgb[2],
            persist,
        }
    }

    /// 归一化有效模式：优先显式非默认 `mode`，兼容仅设 `custom_rgb_enabled: true` 的旧构造。
    pub const fn effective_mode(&self) -> LedMode {
        match self.mode {
            LedMode::VuRhythm => LedMode::VuRhythm,
            LedMode::CustomRgb => LedMode::CustomRgb,
            LedMode::Stock => {
                if self.custom_rgb_enabled {
                    LedMode::CustomRgb
                } else {
                    LedMode::Stock
                }
            }
        }
    }

    /// 返回 `mode` 与 `custom_rgb_enabled` 严格同步后的归一化副本。
    #[must_use]
    pub const fn normalized(self) -> Self {
        let mode = self.effective_mode();
        Self {
            mode,
            custom_rgb_enabled: matches!(mode, LedMode::CustomRgb),
            ..self
        }
    }
}

impl Default for LedConfig {
    fn default() -> Self {
        Self::from_mode(
            LedMode::Stock,
            LED_BRIGHTNESS_MAX,
            V2_NVRAM_DEFAULT_CUSTOM_RGB,
            true,
        )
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
    /// 硬件主音量上限（原厂 `1.2.5` / 旧版 `v2.0`/`v2.1` 为 `16`，`v2.2+` 精细主音量固件为 `100`）。
    #[serde(default = "default_snapshot_master_volume_max")]
    pub master_volume_max: u8,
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
    /// 固件在原子快照中显式上报的硬件 PEQ 频段上限（如 BLE `F31 op 0x07` `bit4` 或 USB `HID 0x26 page=1`）。
    #[serde(default)]
    pub max_peq_bands: Option<u8>,
    pub vu: Option<StereoVuTelemetry>,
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
