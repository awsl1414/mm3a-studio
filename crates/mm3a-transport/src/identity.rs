//! 两级 Fail-Closed 物理 USB 与 BLE 设备身份门控（ADR-007）。
//!
//! 1. `PhysicalDeviceIdentity::verify_usb_device_fail_closed`：所有 USB HID 读写前强制执行，
//!    校验 `35D8:012E`、`Report 0x4B`、非空物理 USB 祖先路径（不强求系统默认音频输出必须为 MM3A）；
//! 2. `PhysicalDeviceIdentity::verify_audio_output_ancestor_match`：仅桌面音量键拦截额外要求
//!    系统当前默认音频输出端与 HID 共享同一物理 USB 祖先路径；
//! 3. `BleDeviceIdentity::verify_ble_fail_closed`：校验有效 BLE 外设 ID 与目标 GATT 服务 UUID
//!    （`00001100-...` / `0000FF12-...`），禁止仅凭广播名含 `"MM3A"` 或原厂占位 SN/SKU 放行。

use mm3a_protocol::constants::{
    GAIA_SERVICE_UUID, OTA_SERVICE_UUID, STOCK_GAIA_PLACEHOLDER_SN, STOCK_PLACEHOLDER_SKU,
    STOCK_PLACEHOLDER_SN, USB_PID, USB_VID,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 从操作系统音频与 HID 子系统采集到的 USB 硬件身份属性。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PhysicalDeviceIdentity {
    pub usb_vid: Option<u16>,
    pub usb_pid: Option<u16>,
    /// 平台相关的物理 USB 设备祖先路径（macOS `IOUSBHostDevice`、Windows `SetupAPI` `ContainerID`、Linux `udev` syspath）。
    pub hid_usb_ancestor_path: Option<String>,
    /// 由当前活动系统默认音频输出设备解析出的物理 USB 祖先路径（仅桌面音量键拦截校验）。
    pub audio_usb_ancestor_path: Option<String>,
    /// HID 报告描述符是否显式声明 Report ID `0x4B`（`[0x85, 0x4B]`）。
    pub hid_has_report_4b: bool,
    /// 可选的 USB 字符串描述符序列号（非原厂 `HID 0x2C` 占位符）。
    pub usb_serial: Option<String>,
    /// 可选的 BLE MAC / 外设标识符。
    pub ble_address: Option<String>,
    /// 显示名或广播名（仅作展示，绝不能单独用于授权放行）。
    pub advertised_name: Option<String>,
}

/// 从操作系统 BLE GATT 子系统采集到的无线外设身份属性。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct BleDeviceIdentity {
    /// 平台外设唯一标识符（Linux/Windows/Android 为 MAC 地址，macOS/iOS 为 `CoreBluetooth` UUID）。
    pub peripheral_id: Option<String>,
    /// 已发现的 GATT Primary Service UUID 列表（至少包含 `1100` GAIA 或 `FF12` OTA 服务）。
    pub service_uuids: Vec<String>,
    /// 广播名（仅作展示，严禁单独用于授权放行）。
    pub advertised_name: Option<String>,
    /// 可选的读取到的序列号（须排除原厂占位符，勘误 E-09）。
    pub reported_serial: Option<String>,
}

/// 物理身份未通过 Fail-Closed 校验的原因。
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum IdentityRejection {
    #[error("传输实例未提供物理设备身份信息（Fail-Closed 拒绝）")]
    MissingIdentity,

    #[error("缺少 USB VID/PID（严禁仅凭设备名称匹配）")]
    MissingUsbVidPid,

    #[error(
        "USB VID:PID 不匹配：实际为 0x{actual_vid:04X}:0x{actual_pid:04X}，期望 0x{USB_VID:04X}:0x{USB_PID:04X}"
    )]
    UsbVidPidMismatch { actual_vid: u16, actual_pid: u16 },

    #[error("HID 报告描述符未暴露 MM3A Report ID 0x4B")]
    MissingReport4b,

    #[error("HID 接口缺少物理 USB 祖先路径（Fail-Closed 拒绝）")]
    MissingPhysicalAncestorPath,

    #[error("当前系统默认音频输出缺少物理 USB 祖先路径，拒绝接管音量键")]
    MissingAudioAncestorPath,

    #[error("HID 祖先路径 `{hid_path}` 与当前音频输出祖先路径 `{audio_path}` 不一致")]
    AncestorMismatch {
        hid_path: String,
        audio_path: String,
    },

    #[error("缺少 BLE 外设标识符（MAC / CoreBluetooth UUID）")]
    MissingBlePeripheralId,

    #[error("BLE 外设未暴露目标 MM3A GATT 服务（00001100 或 0000FF12），拒绝仅凭广播名放行")]
    MissingTargetGattService,

    #[error("占位序列号 `{serial}` 无法唯一区分设备（勘误 E-09）")]
    PlaceholderSerial { serial: String },
}

/// 从 macOS `IOKit` 路径或 `CoreAudio` UID 提取 USB `locationID` 十六进制归一化键。
fn extract_macos_usb_location_key(path: &str) -> Option<String> {
    let trimmed = path.trim();
    if let Some(rest) = trimmed.strip_prefix("macos-usb-audio:") {
        let loc = rest.trim().to_ascii_lowercase();
        if !loc.is_empty() && loc.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(loc);
        }
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("AppleUSBAudioEngine:") {
        let segments: Vec<&str> = rest.split(':').filter(|s| !s.is_empty()).collect();
        if segments.len() >= 3 {
            let loc = segments[segments.len().saturating_sub(2)].to_ascii_lowercase();
            if !loc.is_empty() && loc.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Some(loc);
            }
        }
        return None;
    }
    let node = trimmed.rsplit('/').next()?;
    let (_, loc_raw) = node.rsplit_once('@')?;
    let loc = loc_raw.trim().to_ascii_lowercase();
    if !loc.is_empty() && loc.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(loc)
    } else {
        None
    }
}

/// 比较归一化后的 HID 与音频输出物理 USB 祖先路径是否指向同一物理设备（Fail-Closed）。
pub fn audio_ancestors_match(hid_ancestor: &str, audio_ancestor: &str) -> bool {
    let hid = hid_ancestor.trim();
    let audio = audio_ancestor.trim();
    if hid.is_empty() || audio.is_empty() {
        return false;
    }
    if hid == audio {
        return true;
    }
    let hid_is_macos = hid.starts_with("IOService:/")
        || hid.starts_with("macos-usb-audio:")
        || hid.starts_with("AppleUSBAudioEngine:");
    let audio_is_macos = audio.starts_with("IOService:/")
        || audio.starts_with("macos-usb-audio:")
        || audio.starts_with("AppleUSBAudioEngine:");
    if hid_is_macos
        && audio_is_macos
        && let (Some(hid_loc), Some(audio_loc)) = (
            extract_macos_usb_location_key(hid),
            extract_macos_usb_location_key(audio),
        )
    {
        return hid_loc == audio_loc;
    }
    false
}

/// 判断 `serial` 是否为原厂 `1.2.5` 硬编码的占位符（勘误 E-09）。
pub fn is_placeholder_serial(serial: &str) -> bool {
    let trimmed = serial.trim();
    trimmed.eq_ignore_ascii_case(STOCK_PLACEHOLDER_SN)
        || trimmed.eq_ignore_ascii_case(STOCK_PLACEHOLDER_SKU)
        || trimmed.eq_ignore_ascii_case(STOCK_GAIA_PLACEHOLDER_SN)
}

impl PhysicalDeviceIdentity {
    /// 第一级门控（所有 USB HID 读写必过）：校验 `VID:PID`、`Report 0x4B` 与非空 `hid_usb_ancestor_path`。
    ///
    /// 不要求系统默认音频输出必须同祖先，允许用户在耳机播放或 Android USB OTG 下正常调参。
    pub fn verify_usb_device_fail_closed(&self) -> Result<(), IdentityRejection> {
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
            .filter(|s| !s.is_empty());
        if hid_path.is_none() {
            return Err(IdentityRejection::MissingPhysicalAncestorPath);
        }
        Ok(())
    }

    /// 第二级门控（仅桌面端系统音量键拦截入口调用）：在设备级校验基础上，
    /// 额外要求当前系统默认音频输出端与 HID 接口共享同一物理 USB 祖先路径。
    pub fn verify_audio_output_ancestor_match(&self) -> Result<(), IdentityRejection> {
        self.verify_usb_device_fail_closed()?;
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
            .ok_or(IdentityRejection::MissingAudioAncestorPath)?;
        if !audio_ancestors_match(hid_path, audio_path) {
            return Err(IdentityRejection::AncestorMismatch {
                hid_path: hid_path.to_owned(),
                audio_path: audio_path.to_owned(),
            });
        }
        Ok(())
    }

    /// 判断 `serial` 是否为原厂 `1.2.5` 硬编码的占位符（勘误 E-09）。
    pub fn is_placeholder_serial(serial: &str) -> bool {
        is_placeholder_serial(serial)
    }

    /// 生成排除原厂占位符后的多机唯一识别键。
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
            && !Self::is_placeholder_serial(ble)
        {
            return Ok(format!("ble:{ble}"));
        }
        if let Some(serial) = self
            .usb_serial
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && Self::is_placeholder_serial(s))
        {
            return Err(IdentityRejection::PlaceholderSerial {
                serial: serial.to_owned(),
            });
        }
        if let Some(ble) = self
            .ble_address
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && Self::is_placeholder_serial(s))
        {
            return Err(IdentityRejection::PlaceholderSerial {
                serial: ble.to_owned(),
            });
        }
        Err(IdentityRejection::MissingPhysicalAncestorPath)
    }
}

impl BleDeviceIdentity {
    /// BLE 传输 Fail-Closed 门控：要求非空外设 ID 且已发现 MM3A GATT 服务（`1100` 或 `FF12`），
    /// 严禁仅凭广播名包含 `"MM3A"` 或原厂占位序列号放行。
    pub fn verify_ble_fail_closed(&self) -> Result<(), IdentityRejection> {
        let id = self
            .peripheral_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(IdentityRejection::MissingBlePeripheralId)?;

        if is_placeholder_serial(id) {
            return Err(IdentityRejection::PlaceholderSerial {
                serial: id.to_owned(),
            });
        }

        let has_target_service = self.service_uuids.iter().any(|uuid| {
            let trimmed = uuid.trim();
            trimmed.eq_ignore_ascii_case(GAIA_SERVICE_UUID)
                || trimmed.eq_ignore_ascii_case(OTA_SERVICE_UUID)
        });
        if !has_target_service {
            return Err(IdentityRejection::MissingTargetGattService);
        }
        Ok(())
    }

    /// 返回排除原厂占位序列号后的 BLE 唯一识别键。
    pub fn unique_unit_key(&self) -> Result<String, IdentityRejection> {
        self.verify_ble_fail_closed()?;
        let id = self
            .peripheral_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(IdentityRejection::MissingBlePeripheralId)?;
        Ok(format!("ble:{id}"))
    }
}
