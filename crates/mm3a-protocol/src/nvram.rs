//! 统一自定义固件 `v2` NVRAM Page 0 `0xC0..0xCF`（16 字节 `v2_cfg_t`）编解码与 CRC-8/SMBUS 校验。

use serde::{Deserialize, Serialize};

use crate::constants::{
    BOOT_SOURCE_FOLLOW_LAST, CRC8_SMBUS_POLY, LED_BRIGHTNESS_MAX, SLEEP_TIMEOUT_MAX_SEC,
    SLEEP_TIMEOUT_MIN_SEC, V2_NVRAM_DEFAULT_CUSTOM_RGB, V2_NVRAM_MAGIC, V2_NVRAM_SCHEMA_VER,
    V2_NVRAM_SIZE,
};
use crate::error::ProtocolError;
use crate::types::InputSource;

/// `v2_cfg_t` 末尾 CRC-8/SMBUS 校验字节偏移（索引 `15`）。
pub const V2_NVRAM_CRC_OFFSET: usize = V2_NVRAM_SIZE - 1;

/// `v2_cfg_t.flags` 位定义（对齐 `firmware/baselines/manifest.json`）。
pub const V2_FLAG_LR_REVERSE: u8 = 1 << 0;
pub const V2_FLAG_AUTO_SLEEP: u8 = 1 << 1;
pub const V2_FLAG_LED_CUSTOM_RGB: u8 = 1 << 2;
pub const V2_FLAG_PROMPT_TONE_MUTED: u8 = 1 << 3;
pub const V2_FLAG_BOOT_SOURCE_OVERRIDE: u8 = 1 << 4;
pub const V2_FLAG_USB_KEEPALIVE: u8 = 1 << 5;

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
