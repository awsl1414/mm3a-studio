//! 统一自定义固件 `v2` NVRAM Page 0 `0xC0..0xCF`（16 字节 `v2_cfg_t`）编解码与 CRC-8/SMBUS 校验。

use serde::{Deserialize, Serialize};

use crate::constants::{
    BOOT_SOURCE_FOLLOW_LAST, CRC8_SMBUS_POLY, GAIA_F5_INTERNAL_BAND_LEN, LED_BRIGHTNESS_MAX,
    LR_BALANCE_MAX_STEPS, LR_BALANCE_STEP_DB, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX,
    PEQ_BAND_EXT_COUNT, SLEEP_TIMEOUT_MAX_SEC, SLEEP_TIMEOUT_MIN_SEC, V2_NVRAM_DEFAULT_CUSTOM_RGB,
    V2_NVRAM_EXT_MAGIC, V2_NVRAM_EXT_SCHEMA_VER, V2_NVRAM_EXT_SIZE, V2_NVRAM_MAGIC,
    V2_NVRAM_PEQ_EXT_MAGIC, V2_NVRAM_PEQ_EXT_SCHEMA_VER, V2_NVRAM_PEQ_EXT_SIZE,
    V2_NVRAM_SCHEMA_VER, V2_NVRAM_SIZE,
};
use crate::error::ProtocolError;
use crate::gaia::{decode_internal_peq_band_7b, encode_internal_peq_band_7b};
use crate::hid::validate_peq_band_with_limit;
use crate::types::{FilterType, InputSource, LedMode, PeqBand};

/// `v2_cfg_t` 末尾 CRC-8/SMBUS 校验字节偏移（索引 `15`）。
pub const V2_NVRAM_CRC_OFFSET: usize = V2_NVRAM_SIZE - 1;
/// `v2_cfg_ext` 末尾 CRC-8/SMBUS 校验字节偏移（索引 `15`）。
pub const V2_NVRAM_EXT_CRC_OFFSET: usize = V2_NVRAM_EXT_SIZE - 1;
/// `v2_peq_ext_t` 末尾 CRC-8/SMBUS 校验字节偏移（索引 `75`）。
pub const V2_NVRAM_PEQ_EXT_CRC_OFFSET: usize = V2_NVRAM_PEQ_EXT_SIZE - 1;

/// 原厂 `0x10093088` 10 段平直占位表的精确中心频率（Hz），冷启损坏/空闪存回退时与固件逐字节一致。
pub const STOCK_PEQ_EXT_DEFAULT_FREQS_HZ: [u16; PEQ_BAND_EXT_COUNT] = [
    3_050, 2_050, 3_720, 5_250, 7_300, 8_200, 280, 20, 80, 16_000,
];

/// `v2_cfg_t.flags` 位定义（对齐 `firmware/baselines/manifest.json` 与 `v2_common.inc`）。
pub const V2_FLAG_LR_REVERSE: u8 = 1 << 0;
pub const V2_FLAG_AUTO_SLEEP: u8 = 1 << 1;
pub const V2_FLAG_LED_CUSTOM_RGB: u8 = 1 << 2;
pub const V2_FLAG_PROMPT_TONE_MUTED: u8 = 1 << 3;
pub const V2_FLAG_BOOT_SOURCE_OVERRIDE: u8 = 1 << 4;
pub const V2_FLAG_USB_KEEPALIVE: u8 = 1 << 5;
pub const V2_FLAG_LED_VU_RHYTHM: u8 = 1 << 6;
/// `v2_cfg_t.flags` LED 模式互斥位掩码（`bit2` 自定义 RGB 与 `bit6` 音乐 VU 律动不可同时置位）。
pub const V2_FLAG_LED_MODE_MASK: u8 = V2_FLAG_LED_CUSTOM_RGB | V2_FLAG_LED_VU_RHYTHM;
/// `v2_cfg_t.flags` 合法位掩码（`bit0..=bit6`，`bit7` 保留必须为 `0`）。
pub const V2_FLAG_VALID_MASK: u8 = 0x7F;

/// 严格校验 `v2_cfg_t.flags` 合法位掩码与 LED 模式互斥不变式。
pub fn validate_v2_flags(flags: u8) -> Result<(), ProtocolError> {
    if (flags & !V2_FLAG_VALID_MASK) != 0 {
        return Err(ProtocolError::InvalidParameter {
            field: "v2_cfg_t.flags",
            reason: format!("保留位 bit7 必须为 0，实际为 0x{flags:02X}"),
        });
    }
    if (flags & V2_FLAG_LED_MODE_MASK) == V2_FLAG_LED_MODE_MASK {
        return Err(ProtocolError::InvalidParameter {
            field: "v2_cfg_t.flags",
            reason: format!(
                "违反互斥不变式：V2_FLAG_LED_CUSTOM_RGB (0x04) 与 V2_FLAG_LED_VU_RHYTHM (0x40) 不可同时置位（0x{flags:02X}）"
            ),
        });
    }
    Ok(())
}

/// `v2_cfg_ext.ext_flags` 位定义（NVRAM Page 0 `0xD0..0xDF`，严格对齐 `module_nvram_ext.S` 与 `manifest.json`）。
pub const V2_EXT_FLAG_MULTIPOINT_LABS: u8 = 1 << 0;
pub const V2_EXT_FLAG_BT_GAME_MODE: u8 = 1 << 1;
/// `v2_cfg_ext.ext_flags` 合法位掩码（仅 `bit0..=bit1`，任何未定义高位在冷启与编解码阶段一律拒收）。
pub const V2_EXT_FLAG_VALID_MASK: u8 = V2_EXT_FLAG_MULTIPOINT_LABS | V2_EXT_FLAG_BT_GAME_MODE;

/// 计算 `CRC-8/SMBUS`（多项式 `0x07`，初值 `0x00`，不反转）。
pub fn crc8_smbus(data: &[u8]) -> u8 {
    let mut crc = 0_u8;
    for &byte in data {
        crc ^= byte;
        for _ in 0..8 {
            if (crc & 0x80) != 0 {
                crc = (crc << 1) ^ CRC8_SMBUS_POLY;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// 映射固件 NVRAM Page 0 `0xC0..0xCF`（与 RAM 镜像 `0x0002BBE0..0x0002BBEF`）的 16 字节 `v2_cfg_t`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct V2NvramConfig {
    pub schema_ver: u8,
    pub flags: u8,
    /// 无信号待机超时秒数（`0` 表示原厂 1,139 s，自定义 `60..=65534`）。
    pub sleep_timeout_sec: u16,
    pub led_brightness: u8,
    pub custom_rgb: [u8; 3],
    /// 开机默认输入源；`None` 对应 `0xFF`（沿用上次源）。
    pub boot_default_source: Option<InputSource>,
    pub reserved: [u8; 4],
}

impl Default for V2NvramConfig {
    fn default() -> Self {
        Self {
            schema_ver: V2_NVRAM_SCHEMA_VER,
            flags: 0x00,
            sleep_timeout_sec: 0,
            led_brightness: LED_BRIGHTNESS_MAX,
            custom_rgb: V2_NVRAM_DEFAULT_CUSTOM_RGB,
            boot_default_source: None,
            reserved: [0; 4],
        }
    }
}

impl V2NvramConfig {
    pub const fn lr_reverse(&self) -> bool {
        (self.flags & V2_FLAG_LR_REVERSE) != 0
    }

    pub const fn auto_sleep_enabled(&self) -> bool {
        (self.flags & V2_FLAG_AUTO_SLEEP) != 0
    }

    pub const fn led_custom_rgb_enabled(&self) -> bool {
        (self.flags & V2_FLAG_LED_CUSTOM_RGB) != 0
    }

    pub const fn led_vu_rhythm_enabled(&self) -> bool {
        (self.flags & V2_FLAG_LED_VU_RHYTHM) != 0
    }

    pub fn led_mode(&self) -> Result<LedMode, ProtocolError> {
        LedMode::from_v2_flags(self.flags)
    }

    pub const fn prompt_tone_muted(&self) -> bool {
        (self.flags & V2_FLAG_PROMPT_TONE_MUTED) != 0
    }

    pub const fn boot_source_override(&self) -> bool {
        (self.flags & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0
    }

    pub const fn usb_keepalive_enabled(&self) -> bool {
        (self.flags & V2_FLAG_USB_KEEPALIVE) != 0
    }

    /// 编码为 16 字节 `v2_cfg_t`（含魔数 `0x3256` 与末尾 CRC-8/SMBUS）。
    pub fn encode(&self) -> Result<[u8; V2_NVRAM_SIZE], ProtocolError> {
        if self.schema_ver != V2_NVRAM_SCHEMA_VER {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_t.schema_ver",
                reason: format!("期望 {V2_NVRAM_SCHEMA_VER}，实际为 {}", self.schema_ver),
            });
        }
        validate_v2_flags(self.flags)?;
        if self.sleep_timeout_sec != 0
            && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&self.sleep_timeout_sec)
        {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_t.sleep_timeout_sec",
                reason: format!(
                    "期望 0 或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {}",
                    self.sleep_timeout_sec
                ),
            });
        }

        let mut buf = [0_u8; V2_NVRAM_SIZE];
        buf[0..2].copy_from_slice(&V2_NVRAM_MAGIC.to_le_bytes());
        buf[2] = self.schema_ver;
        buf[3] = self.flags;
        buf[4..6].copy_from_slice(&self.sleep_timeout_sec.to_le_bytes());
        buf[6] = self.led_brightness;
        buf[7..10].copy_from_slice(&self.custom_rgb);
        buf[10] = self
            .boot_default_source
            .map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8);
        buf[11..V2_NVRAM_CRC_OFFSET].copy_from_slice(&self.reserved);
        buf[V2_NVRAM_CRC_OFFSET] = crc8_smbus(&buf[..V2_NVRAM_CRC_OFFSET]);
        Ok(buf)
    }

    /// 解码并校验 16 字节 `v2_cfg_t`，魔数、版本号或 CRC-8 任一异常即 fail-closed 拒绝。
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() != V2_NVRAM_SIZE {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_t",
                reason: format!("期望 {V2_NVRAM_SIZE} 字节，实际为 {} 字节", bytes.len()),
            });
        }
        let magic = u16::from_le_bytes([bytes[0], bytes[1]]);
        if magic != V2_NVRAM_MAGIC {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_t.magic",
                reason: format!("期望 0x{V2_NVRAM_MAGIC:04X}，实际为 0x{magic:04X}"),
            });
        }
        let schema_ver = bytes[2];
        if schema_ver != V2_NVRAM_SCHEMA_VER {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_t.schema_ver",
                reason: format!("期望 {V2_NVRAM_SCHEMA_VER}，实际为 {schema_ver}"),
            });
        }
        let expected_crc = crc8_smbus(&bytes[..V2_NVRAM_CRC_OFFSET]);
        let actual_crc = bytes[V2_NVRAM_CRC_OFFSET];
        if actual_crc != expected_crc {
            return Err(ProtocolError::InvalidChecksum {
                kind: "v2_cfg_t CRC-8/SMBUS",
                expected: expected_crc,
                actual: actual_crc,
            });
        }
        validate_v2_flags(bytes[3])?;

        let sleep_timeout_sec = u16::from_le_bytes([bytes[4], bytes[5]]);
        if sleep_timeout_sec != 0
            && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&sleep_timeout_sec)
        {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_t.sleep_timeout_sec",
                reason: format!(
                    "期望 0 或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {sleep_timeout_sec}"
                ),
            });
        }

        let boot_default_source = if bytes[10] == BOOT_SOURCE_FOLLOW_LAST {
            None
        } else {
            Some(InputSource::try_from(bytes[10])?)
        };

        Ok(Self {
            schema_ver,
            flags: bytes[3],
            sleep_timeout_sec,
            led_brightness: bytes[6],
            custom_rgb: [bytes[7], bytes[8], bytes[9]],
            boot_default_source,
            reserved: [bytes[11], bytes[12], bytes[13], bytes[14]],
        })
    }
}

/// 映射固件扩展 NVRAM Page 0 `0xD0..0xDF` 的 16 字节 `v2_cfg_ext`（`magic = 0x4532`, `schema_ver = 1`, CRC-8/SMBUS）。
///
/// 逐字节对齐 `module_nvram_ext.S`、`manifest.json#nvramLayoutExt` 与 `mm3a_fot_tool.py`：
/// - `[0..2]` `magic: u16 LE = 0x4532`（ASCII `"2E"`）
/// - `[2]` `schema_ver: u8 = 1`
/// - `[3]` `ext_flags: u8`（`bit0 = multipoint_labs_en`, `bit1 = bt_game_mode_en`, `bit2..7` 必须恒为 `0`）
/// - `[4..6]` `left_trim_steps: u16 LE`（`0..=480`，每步 `0.05 dB` 纯衰减）
/// - `[6..8]` `right_trim_steps: u16 LE`（`0..=480`，每步 `0.05 dB` 纯衰减）
/// - `[8..15]` `reserved: [u8; 7]`（恒 `0`；主音量持久化存入原厂 Page 0 `0x04`，静音与单声道绝不持久化）
/// - `[15]` `crc8: u8`（前 15 字节的 `CRC-8/SMBUS`, `poly 0x07`, `init 0x00`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct V2NvramExtConfig {
    pub schema_ver: u8,
    pub ext_flags: u8,
    pub left_trim_steps: u16,
    pub right_trim_steps: u16,
    pub reserved: [u8; 7],
}

impl Default for V2NvramExtConfig {
    fn default() -> Self {
        Self {
            schema_ver: V2_NVRAM_EXT_SCHEMA_VER,
            ext_flags: 0,
            left_trim_steps: 0,
            right_trim_steps: 0,
            reserved: [0; 7],
        }
    }
}

impl V2NvramExtConfig {
    pub const fn multipoint_labs(&self) -> bool {
        (self.ext_flags & V2_EXT_FLAG_MULTIPOINT_LABS) != 0
    }

    pub const fn bt_game_mode(&self) -> bool {
        (self.ext_flags & V2_EXT_FLAG_BT_GAME_MODE) != 0
    }

    pub fn left_attenuation_db(&self) -> f32 {
        if self.left_trim_steps == 0 {
            0.0
        } else {
            -(f32::from(self.left_trim_steps) * LR_BALANCE_STEP_DB)
        }
    }

    pub fn right_attenuation_db(&self) -> f32 {
        if self.right_trim_steps == 0 {
            0.0
        } else {
            -(f32::from(self.right_trim_steps) * LR_BALANCE_STEP_DB)
        }
    }

    /// 编码为 16 字节 `v2_cfg_ext`（含魔数 `0x4532` 与末尾 CRC-8/SMBUS）。
    pub fn encode(&self) -> Result<[u8; V2_NVRAM_EXT_SIZE], ProtocolError> {
        if self.schema_ver != V2_NVRAM_EXT_SCHEMA_VER {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.schema_ver",
                reason: format!("期望 {V2_NVRAM_EXT_SCHEMA_VER}，实际为 {}", self.schema_ver),
            });
        }
        if (self.ext_flags & !V2_EXT_FLAG_VALID_MASK) != 0 {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.ext_flags",
                reason: format!(
                    "ext_flags 包含未定义位 0x{:02X}（仅允许掩码 0x{V2_EXT_FLAG_VALID_MASK:02X}）",
                    self.ext_flags
                ),
            });
        }
        if self.left_trim_steps > LR_BALANCE_MAX_STEPS {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.left_trim_steps",
                reason: format!(
                    "期望范围 0..={LR_BALANCE_MAX_STEPS}，实际为 {}",
                    self.left_trim_steps
                ),
            });
        }
        if self.right_trim_steps > LR_BALANCE_MAX_STEPS {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.right_trim_steps",
                reason: format!(
                    "期望范围 0..={LR_BALANCE_MAX_STEPS}，实际为 {}",
                    self.right_trim_steps
                ),
            });
        }
        if self.reserved != [0; 7] {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.reserved",
                reason: "保留字节 [8..15] 必须恒为全零（主音量持久写入原厂 Page 0 0x04）"
                    .to_owned(),
            });
        }

        let mut buf = [0_u8; V2_NVRAM_EXT_SIZE];
        buf[0..2].copy_from_slice(&V2_NVRAM_EXT_MAGIC.to_le_bytes());
        buf[2] = self.schema_ver;
        buf[3] = self.ext_flags;
        buf[4..6].copy_from_slice(&self.left_trim_steps.to_le_bytes());
        buf[6..8].copy_from_slice(&self.right_trim_steps.to_le_bytes());
        buf[8..V2_NVRAM_EXT_CRC_OFFSET].copy_from_slice(&self.reserved);
        buf[V2_NVRAM_EXT_CRC_OFFSET] = crc8_smbus(&buf[..V2_NVRAM_EXT_CRC_OFFSET]);
        Ok(buf)
    }

    /// 解码并校验 16 字节 `v2_cfg_ext`，魔数、版本号、未定义标志位、平衡边界或 CRC-8 任一异常即 fail-closed 拒绝。
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() != V2_NVRAM_EXT_SIZE {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext",
                reason: format!("期望 {V2_NVRAM_EXT_SIZE} 字节，实际为 {} 字节", bytes.len()),
            });
        }
        let magic = u16::from_le_bytes([bytes[0], bytes[1]]);
        if magic != V2_NVRAM_EXT_MAGIC {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.magic",
                reason: format!("期望 0x{V2_NVRAM_EXT_MAGIC:04X}，实际为 0x{magic:04X}"),
            });
        }
        let schema_ver = bytes[2];
        if schema_ver != V2_NVRAM_EXT_SCHEMA_VER {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.schema_ver",
                reason: format!("期望 {V2_NVRAM_EXT_SCHEMA_VER}，实际为 {schema_ver}"),
            });
        }
        let expected_crc = crc8_smbus(&bytes[..V2_NVRAM_EXT_CRC_OFFSET]);
        let actual_crc = bytes[V2_NVRAM_EXT_CRC_OFFSET];
        if actual_crc != expected_crc {
            return Err(ProtocolError::InvalidChecksum {
                kind: "v2_cfg_ext CRC-8/SMBUS",
                expected: expected_crc,
                actual: actual_crc,
            });
        }

        let ext_flags = bytes[3];
        if (ext_flags & !V2_EXT_FLAG_VALID_MASK) != 0 {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.ext_flags",
                reason: format!(
                    "ext_flags 包含未定义位 0x{ext_flags:02X}（仅允许掩码 0x{V2_EXT_FLAG_VALID_MASK:02X}）"
                ),
            });
        }
        let left_trim_steps = u16::from_le_bytes([bytes[4], bytes[5]]);
        if left_trim_steps > LR_BALANCE_MAX_STEPS {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.left_trim_steps",
                reason: format!("期望范围 0..={LR_BALANCE_MAX_STEPS}，实际为 {left_trim_steps}"),
            });
        }
        let right_trim_steps = u16::from_le_bytes([bytes[6], bytes[7]]);
        if right_trim_steps > LR_BALANCE_MAX_STEPS {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.right_trim_steps",
                reason: format!("期望范围 0..={LR_BALANCE_MAX_STEPS}，实际为 {right_trim_steps}"),
            });
        }

        let reserved = [
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14],
        ];
        if reserved != [0_u8; 7] {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.reserved",
                reason: format!("reserved 必须全为 0，实际为 {reserved:02X?}"),
            });
        }

        Ok(Self {
            schema_ver,
            ext_flags,
            left_trim_steps,
            right_trim_steps,
            reserved,
        })
    }
}

/// 映射固件 NVRAM Page 8 `0x840..0x88B`（与 `R2` `0x00017FB4..0x00017FFF` 1:1 镜像）的 76 字节 `v2_peq_ext_t`。
///
/// 布局严格对齐 `module_peq_18band.S` 与 `manifest.json#nvramLayoutPeqExt`：
/// - `[0..2]` `magic: u16 LE = 0x4550`（ASCII `"PE"`）
/// - `[2]` `schema_ver: u8 = 1`
/// - `[3]` `flags: u8 = 0`（保留位，非 0 视为损坏）
/// - `[4..74]` `bands_ext[10]`（逻辑段 `8..=17`，每段 7 B：`[freq_be16, q_q12_be16, type_internal, gain_60th_be16]`）
/// - `[74]` `reserved: u8 = 0`（非 0 视为损坏）
/// - `[75]` `crc8: u8`（前 75 字节的 `CRC-8/SMBUS`, `poly 0x07`, `init 0x00`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct V2PeqExtNvram {
    pub schema_ver: u8,
    pub flags: u8,
    pub bands_ext: [PeqBand; PEQ_BAND_EXT_COUNT],
    pub reserved: u8,
}

impl Default for V2PeqExtNvram {
    #[allow(clippy::cast_possible_truncation)]
    fn default() -> Self {
        let bands_ext = std::array::from_fn(|i| PeqBand {
            index: (PEQ_BAND_COUNT + i) as u8,
            freq_hz: STOCK_PEQ_EXT_DEFAULT_FREQS_HZ[i],
            q: 0.75,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        });
        Self {
            schema_ver: V2_NVRAM_PEQ_EXT_SCHEMA_VER,
            flags: 0,
            bands_ext,
            reserved: 0,
        }
    }
}

impl V2PeqExtNvram {
    /// 编码为 76 字节 `v2_peq_ext_t`（含魔数 `0x4550`、参数边界校验与末尾 `CRC-8/SMBUS`）。
    #[allow(clippy::cast_possible_truncation)]
    pub fn encode(&self) -> Result<[u8; V2_NVRAM_PEQ_EXT_SIZE], ProtocolError> {
        if self.schema_ver != V2_NVRAM_PEQ_EXT_SCHEMA_VER {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_peq_ext_t.schema_ver",
                reason: format!(
                    "期望 {V2_NVRAM_PEQ_EXT_SCHEMA_VER}，实际为 {}",
                    self.schema_ver
                ),
            });
        }
        if self.flags != 0 {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_peq_ext_t.flags",
                reason: format!("保留标志字节必须为 0，实际为 0x{:02X}", self.flags),
            });
        }
        if self.reserved != 0 {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_peq_ext_t.reserved",
                reason: format!("保留字节必须为 0，实际为 0x{:02X}", self.reserved),
            });
        }

        let mut buf = [0_u8; V2_NVRAM_PEQ_EXT_SIZE];
        buf[0..2].copy_from_slice(&V2_NVRAM_PEQ_EXT_MAGIC.to_le_bytes());
        buf[2] = self.schema_ver;
        buf[3] = self.flags;

        for (i, band) in self.bands_ext.iter().enumerate() {
            let expected_idx = (PEQ_BAND_COUNT + i) as u8;
            if band.index != expected_idx {
                return Err(ProtocolError::InvalidParameter {
                    field: "v2_peq_ext_t.bands_ext",
                    reason: format!(
                        "扩展槽位 {i} 期望频段索引 {expected_idx}，实际为 {}",
                        band.index
                    ),
                });
            }
            validate_peq_band_with_limit(band, PEQ_BAND_COUNT_MAX as u8)?;
            let encoded = encode_internal_peq_band_7b(band)?;
            let offset = 4 + i * GAIA_F5_INTERNAL_BAND_LEN;
            buf[offset..offset + GAIA_F5_INTERNAL_BAND_LEN].copy_from_slice(&encoded);
        }

        buf[74] = self.reserved;
        buf[V2_NVRAM_PEQ_EXT_CRC_OFFSET] = crc8_smbus(&buf[..V2_NVRAM_PEQ_EXT_CRC_OFFSET]);
        Ok(buf)
    }

    /// 解码并严格校验 76 字节 `v2_peq_ext_t`，头字段、非 `Off` 段频率/Q/类型或 `CRC-8` 任一异常即 fail-closed 拒绝。
    #[allow(clippy::cast_possible_truncation)]
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() != V2_NVRAM_PEQ_EXT_SIZE {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_peq_ext_t",
                reason: format!(
                    "期望 {V2_NVRAM_PEQ_EXT_SIZE} 字节，实际为 {} 字节",
                    bytes.len()
                ),
            });
        }
        let magic = u16::from_le_bytes([bytes[0], bytes[1]]);
        if magic != V2_NVRAM_PEQ_EXT_MAGIC {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_peq_ext_t.magic",
                reason: format!("期望 0x{V2_NVRAM_PEQ_EXT_MAGIC:04X}，实际为 0x{magic:04X}"),
            });
        }
        let schema_ver = bytes[2];
        if schema_ver != V2_NVRAM_PEQ_EXT_SCHEMA_VER {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_peq_ext_t.schema_ver",
                reason: format!("期望 {V2_NVRAM_PEQ_EXT_SCHEMA_VER}，实际为 {schema_ver}"),
            });
        }
        let flags = bytes[3];
        if flags != 0 {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_peq_ext_t.flags",
                reason: format!("保留标志字节必须为 0，实际为 0x{flags:02X}"),
            });
        }
        let reserved = bytes[74];
        if reserved != 0 {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_peq_ext_t.reserved",
                reason: format!("保留字节必须为 0，实际为 0x{reserved:02X}"),
            });
        }
        let expected_crc = crc8_smbus(&bytes[..V2_NVRAM_PEQ_EXT_CRC_OFFSET]);
        let actual_crc = bytes[V2_NVRAM_PEQ_EXT_CRC_OFFSET];
        if actual_crc != expected_crc {
            return Err(ProtocolError::InvalidChecksum {
                kind: "v2_peq_ext_t CRC-8/SMBUS",
                expected: expected_crc,
                actual: actual_crc,
            });
        }

        let mut bands_ext = [PeqBand::off(PEQ_BAND_COUNT as u8); PEQ_BAND_EXT_COUNT];
        for (i, slot) in bands_ext.iter_mut().enumerate() {
            let offset = 4 + i * GAIA_F5_INTERNAL_BAND_LEN;
            let slice = &bytes[offset..offset + GAIA_F5_INTERNAL_BAND_LEN];
            let band = decode_internal_peq_band_7b((PEQ_BAND_COUNT + i) as u8, slice)?;
            if band.filter_type != FilterType::Off {
                if band.freq_hz == 0 {
                    return Err(ProtocolError::InvalidParameter {
                        field: "v2_peq_ext_t.bands_ext.freq_hz",
                        reason: format!("启用段 {} 中心频率不能为 0 Hz", band.index),
                    });
                }
                if !band.q.is_finite() || band.q <= 0.0 {
                    return Err(ProtocolError::InvalidParameter {
                        field: "v2_peq_ext_t.bands_ext.q",
                        reason: format!(
                            "启用段 {} 的 Q 值必须大于 0，实际为 {}",
                            band.index, band.q
                        ),
                    });
                }
            }
            *slot = band;
        }

        Ok(Self {
            schema_ver,
            flags,
            bands_ext,
            reserved,
        })
    }
}
