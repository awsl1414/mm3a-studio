//! 固件能力轨道与设备能力矩阵定义（ADR-001）。

use serde::{Deserialize, Serialize};

use crate::constants::{
    MASTER_VOL_MAX_LEGACY, V2_COMPAT_FLAG_DEBUG_AGENT, V2_COMPAT_FLAG_FINE_VOL_100,
    V2_COMPAT_FLAG_PEQ_18BAND,
};

const fn default_master_vol_max() -> u8 {
    MASTER_VOL_MAX_LEGACY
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

/// 自定义固件 `v2` 在线自报的构建修订与能力摘要（来自 USB `HID 0x26 page=1 p[14..17]` 或 BLE/SPP `GAIA F23 op 0x03`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct FirmwareBuildInfo {
    pub track: FirmwareTrack,
    /// 单调递增的自定义固件构建修订号（`manifest.json` `v2FirmwareRelease.buildRevision`；旧版未上报固件由探测层归一化为 `0`）。
    pub build_revision: u16,
    /// 固件自报兼容能力位图（`bit0 = 18 段 PEQ`，`bit1 = 0..100 精细主音量`，`bit2 = v2-debug 诊断代理`）。
    pub compat_flags: u8,
}

impl FirmwareBuildInfo {
    pub const fn supports_peq_18band(&self) -> bool {
        (self.compat_flags & V2_COMPAT_FLAG_PEQ_18BAND) != 0
    }

    pub const fn supports_fine_vol_100(&self) -> bool {
        (self.compat_flags & V2_COMPAT_FLAG_FINE_VOL_100) != 0
    }

    pub const fn supports_debug_agent(&self) -> bool {
        (self.compat_flags & V2_COMPAT_FLAG_DEBUG_AGENT) != 0
    }
}

/// 根据已连接 MM3A 设备探测结果派生的能力矩阵。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct DeviceCapabilities {
    pub track: FirmwareTrack,
    /// 设备当前固件实际支持的硬件 PEQ 频段上限（原厂/`v2-lite` 为 `8`，`v2-full`/`v2-debug` 为 `18`）。
    pub max_peq_bands: u8,
    /// 设备当前固件实测支持的主音量档位上限（原厂 `1.2.5` 与旧版 `v2.0`/`v2.1` 为 `16`，经在线探测确认 `v2.2+` 精细主音量后升级为 `100`）。
    #[serde(default = "default_master_vol_max")]
    pub master_vol_max: u8,
    /// 自定义固件 `v2` 在线自报的单调构建修订号（`None` = 原厂 `1.2.5` 或未探测，`Some(0)` = 未支持自报的早期 `v2`，`Some(n)` = `v2-r{n}`）。
    #[serde(default)]
    pub firmware_build_rev: Option<u16>,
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
                max_peq_bands: 8,
                master_vol_max: MASTER_VOL_MAX_LEGACY,
                firmware_build_rev: None,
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
                max_peq_bands: 8,
                master_vol_max: MASTER_VOL_MAX_LEGACY,
                firmware_build_rev: None,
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
                max_peq_bands: 18,
                // 默认保守为 16 档，避免对旧版 v2.0/v2.1 固件伪造 100 档能力；经 live probe 核验后升级为 100。
                master_vol_max: MASTER_VOL_MAX_LEGACY,
                firmware_build_rev: None,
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
