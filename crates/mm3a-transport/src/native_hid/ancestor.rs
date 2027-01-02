//! USB HID 报告描述符 `0x4B` 解析与跨平台物理 USB / 音频祖先路径归一化。

#[cfg(target_os = "windows")]
#[path = "../native_hid_windows.rs"]
mod windows_ancestor;

use std::path::Path;

use mm3a_protocol::constants::HID_REPORT_ID;

pub use crate::identity::audio_ancestors_match;

/// USB HID 规范（HID 1.11）单个设备报告描述符最大读取缓冲（4 KiB）。
pub(super) const HID_MAX_REPORT_DESCRIPTOR_LEN: usize = 4_096;
/// USB HID 规范 Long Item 头部标识字节（`0xFE`）。
const HID_LONG_ITEM_PREFIX: u8 = 0xFE;
/// USB HID 规范 Global Item 类型编码（`(prefix >> 2) & 0x03 == 1`）。
const HID_ITEM_TYPE_GLOBAL: u8 = 0x01;
/// USB HID 规范 Global `Report ID` 标签编码（`(prefix >> 4) & 0x0F == 0x08`）。
const HID_GLOBAL_TAG_REPORT_ID: u8 = 0x08;

/// 按 USB HID 1.11 规范（Section 6.2.2.2）精确解析原始报告描述符，判断其是否声明了 Report ID `0x4B`。
///
/// 严格按 Short/Long Item 长度推进游标，拒绝将其他 Item 载荷中巧合出现的 `[0x85, 0x4B]` 误判为匹配；
/// 若描述符被截断或格式损坏则返回 `false`（Fail-Closed）。
pub fn report_descriptor_has_report_4b(desc: &[u8]) -> bool {
    if desc.is_empty() {
        return false;
    }

    let mut found = false;
    let mut i = 0_usize;

    while i < desc.len() {
        let prefix = desc[i];
        if prefix == HID_LONG_ITEM_PREFIX {
            // Long Item 格式：[0xFE, data_size, long_item_tag, data...]
            if i + 3 > desc.len() {
                return false;
            }
            let data_size = usize::from(desc[i + 1]);
            let Some(next) = i.checked_add(3).and_then(|v| v.checked_add(data_size)) else {
                return false;
            };
            if next > desc.len() {
                return false;
            }
            i = next;
            continue;
        }

        let size_code = prefix & 0x03;
        let data_size = match size_code {
            0 => 0_usize,
            1 => 1_usize,
            2 => 2_usize,
            _ => 4_usize,
        };
        let item_type = (prefix >> 2) & 0x03;
        let item_tag = (prefix >> 4) & 0x0F;

        let Some(data_end) = i.checked_add(1).and_then(|v| v.checked_add(data_size)) else {
            return false;
        };
        if data_end > desc.len() {
            return false;
        }

        if item_type == HID_ITEM_TYPE_GLOBAL
            && item_tag == HID_GLOBAL_TAG_REPORT_ID
            && data_size > 0
        {
            let mut report_id = 0_u32;
            for (shift, &byte) in desc[i + 1..data_end].iter().enumerate() {
                report_id |= u32::from(byte) << (shift * 8);
            }
            if report_id == u32::from(HID_REPORT_ID) {
                found = true;
            }
        }

        i = data_end;
    }

    found
}

/// 将 Linux `sysfs` 规范化路径（如 `/sys/devices/.../usb1/1-2/1-2:1.2/0003:35D8:012E.0001`）
/// 收敛到物理 USB 设备祖先节点（`/sys/devices/.../usb1/1-2`）。
pub fn normalize_linux_sysfs_usb_ancestor(canonical_path: &str) -> Option<String> {
    let trimmed = canonical_path.trim();
    if trimmed.is_empty() || !trimmed.starts_with('/') {
        return None;
    }

    let mut current = Path::new(trimmed);
    while let Some(name) = current.file_name().and_then(|n| n.to_str()) {
        // USB 接口节点形如 `1-2:1.2`（含 `:` 配置/接口后缀），其父目录即物理 USB 设备节点 `1-2`。
        if name.contains(':')
            && name
                .split(':')
                .next()
                .is_some_and(|prefix| prefix.contains('-'))
        {
            return current
                .parent()
                .and_then(Path::to_str)
                .filter(|p| !p.is_empty() && *p != "/")
                .map(str::to_owned);
        }
        let Some(parent) = current.parent() else {
            break;
        };
        current = parent;
    }

    Some(trimmed.to_owned())
}

/// 从 macOS `IOKit` HID 路径提取物理 `IOUSBHostDevice` 祖先路径摘要。
pub fn normalize_macos_iokit_usb_ancestor(hid_path: &str) -> Option<String> {
    let trimmed = hid_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(idx) = trimmed.find("/IOUSBHostInterface") {
        let prefix = trimmed[..idx].trim_end_matches('/');
        if !prefix.is_empty() {
            return Some(prefix.to_owned());
        }
    }
    if let Some(idx) = trimmed.find("/IOHIDInterface") {
        let prefix = trimmed[..idx].trim_end_matches('/');
        if !prefix.is_empty() {
            return Some(prefix.to_owned());
        }
    }
    Some(trimmed.to_owned())
}

/// 将 Windows `DEVPKEY_Device_ContainerId` GUID 字符串归一化为 `win-container:<uuid>`；
/// 拒绝全零 Nil GUID（`00000000-0000-0000-0000-000000000000`）与非法格式。
pub fn normalize_windows_container_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let without_prefix = lower
        .strip_prefix("win-container:")
        .or_else(|| lower.strip_prefix("container_id:"))
        .unwrap_or(&lower)
        .trim();
    let unwrapped = without_prefix
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(without_prefix)
        .trim();
    let parts: Vec<&str> = unwrapped.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    let expected_lens = [8_usize, 4, 4, 4, 12];
    if !parts
        .iter()
        .zip(expected_lens)
        .all(|(p, len)| p.len() == len && p.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    if unwrapped == "00000000-0000-0000-0000-000000000000" {
        return None;
    }
    Some(format!("win-container:{unwrapped}"))
}

/// 从 Windows `SetupAPI` HID 设备路径（如 `\\?\hid#vid_35d8&pid_012e&mi_02#7&...#{...}`）、
/// `PnP` 设备实例 ID（如 `USB\VID_35D8&PID_012E\6&...`）或 `ContainerId` GUID
/// 归一化出稳定物理 USB 设备祖先摘要。
pub fn normalize_windows_setupapi_usb_ancestor(hid_path: &str) -> Option<String> {
    let trimmed = hid_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(cid) = normalize_windows_container_id(trimmed) {
        return Some(cid);
    }
    let lower = trimmed.to_ascii_lowercase();
    let stripped = lower.strip_prefix(r"\\?\").unwrap_or(&lower);
    let sep = if stripped.contains('#') { '#' } else { '\\' };
    let mut parts = stripped.split(sep);
    let _bus = parts.next()?.trim();
    let hw_id = parts.next()?.trim();
    let instance_id = parts.next()?.trim();
    if hw_id.is_empty() || instance_id.is_empty() {
        return None;
    }
    // 剥离复合接口段 `&mi_XX` 与 `&colXX`，使同一物理设备的 HID 与音频接口可对齐祖先。
    let base_hw_id = hw_id
        .split('&')
        .filter(|seg| !seg.starts_with("mi_") && !seg.starts_with("col"))
        .collect::<Vec<_>>()
        .join("&");
    if base_hw_id.is_empty() {
        return None;
    }
    Some(format!("win-usb:{base_hw_id}#{instance_id}"))
}

/// 从 Windows `CM_Get_Parent` 上溯得到的设备实例 ID 链 `[leaf, parent, ...]` 中
/// 选择共享的 `usbccgp` 复合 USB 父设备节点（`USB\VID_...&PID_...` 且不含 `&MI_`），
/// 使同一物理设备下不同深度的 HID（`&MI_02`）与音频（`&MI_00`）接口解析出完全一致的物理祖先键。
pub fn select_windows_usb_composite_parent(ancestor_dev_instance_ids: &[&str]) -> Option<String> {
    for raw in ancestor_dev_instance_ids {
        let lower = raw.trim().to_ascii_lowercase();
        let stripped = lower.strip_prefix(r"\\?\").unwrap_or(&lower);
        let sep = if stripped.contains('\\') { '\\' } else { '#' };
        let mut parts = stripped.split(sep);
        let Some(bus) = parts.next().map(str::trim) else {
            continue;
        };
        let Some(hw_id) = parts.next().map(str::trim) else {
            continue;
        };
        let Some(instance_id) = parts.next().map(str::trim) else {
            continue;
        };
        if bus == "usb"
            && hw_id.contains("vid_")
            && hw_id.contains("pid_")
            && !hw_id.split('&').any(|seg| seg.starts_with("mi_"))
            && !instance_id.is_empty()
        {
            return normalize_windows_setupapi_usb_ancestor(raw);
        }
    }
    ancestor_dev_instance_ids
        .first()
        .and_then(|leaf| normalize_windows_setupapi_usb_ancestor(leaf))
}

/// 从 macOS `IOKit` 音频设备路径或 `CoreAudio` UID 提取物理 `IOUSBHostDevice` 祖先路径摘要，
/// 使其与 [`normalize_macos_iokit_usb_ancestor`] 对同一物理设备产生一致的规范前缀。
pub fn normalize_macos_audio_iokit_usb_ancestor(audio_path: &str) -> Option<String> {
    let trimmed = audio_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    for marker in [
        "/IOUSBHostInterface",
        "/AppleUSBAudioDevice",
        "/AppleUSBAudioEngine",
        "/IOAudioEngine",
    ] {
        if let Some(idx) = trimmed.find(marker) {
            let prefix = trimmed[..idx].trim_end_matches('/');
            if !prefix.is_empty() {
                return Some(prefix.to_owned());
            }
        }
    }
    // 处理形如 `AppleUSBAudioEngine:MOONDROP:MM3A:14200000:1` 的 CoreAudio UID 定位串。
    if let Some(rest) = trimmed.strip_prefix("AppleUSBAudioEngine:") {
        let segments: Vec<&str> = rest.split(':').filter(|s| !s.is_empty()).collect();
        if segments.len() >= 3 {
            let location_id = segments[segments.len().saturating_sub(2)];
            if !location_id.is_empty() {
                return Some(format!(
                    "macos-usb-audio:{}",
                    location_id.to_ascii_lowercase()
                ));
            }
        }
    }
    normalize_macos_iokit_usb_ancestor(trimmed)
}

/// 从 Windows `SetupAPI` / `WASAPI` 音频端点设备路径或 `ContainerId`
/// 归一化出物理 USB 祖先摘要，使其与 [`normalize_windows_setupapi_usb_ancestor`] 对同一物理设备对齐。
pub fn normalize_windows_audio_setupapi_usb_ancestor(endpoint_path: &str) -> Option<String> {
    let trimmed = endpoint_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(cid) = normalize_windows_container_id(trimmed) {
        return Some(cid);
    }
    let lower = trimmed.to_ascii_lowercase();
    // 排除非 USB 总线音频端点（如板载 HDAUDIO / SWD 虚拟设备）。
    let stripped = lower.strip_prefix(r"\\?\").unwrap_or(&lower);
    let sep = if stripped.contains('#') { '#' } else { '\\' };
    let bus = stripped.split(sep).next()?.trim();
    if !matches!(bus, "usb" | "hid" | "usbaudio") {
        return None;
    }
    normalize_windows_setupapi_usb_ancestor(trimmed)
}

/// 解析 Windows 音频端点路径对应的共享物理 USB 祖先键：
/// 在 Windows 上优先通过 `CfgMgr32` 查询 `DEVPKEY_Device_ContainerId` / `CM_Get_Parent`，
/// 与 [`resolve_hid_usb_ancestor_path`] 对同一 `usbccgp` 复合设备产出一致键；失败时安全回退字符串归一化。
pub fn resolve_windows_audio_usb_ancestor(endpoint_path: &str) -> Option<String> {
    let trimmed = endpoint_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(cid) = normalize_windows_container_id(trimmed) {
        return Some(cid);
    }
    let lower = trimmed.to_ascii_lowercase();
    let stripped = lower.strip_prefix(r"\\?\").unwrap_or(&lower);
    let sep = if stripped.contains('#') { '#' } else { '\\' };
    let bus = stripped.split(sep).next()?.trim();
    if !matches!(bus, "usb" | "hid" | "usbaudio") {
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(resolved) = windows_ancestor::resolve_windows_interface_usb_ancestor(trimmed) {
            return Some(resolved);
        }
    }
    normalize_windows_audio_setupapi_usb_ancestor(trimmed)
}

/// 在指定 `sysfs` 声卡目录（默认 `/sys/class/sound`）下扫描 `card*/device`，
/// 纯安全解析与 `hid_ancestor` 共享同一物理 USB 祖先节点的音频输出设备路径。
pub fn probe_linux_audio_usb_ancestor_in_root(
    sound_class_root: &Path,
    hid_ancestor: &str,
) -> Option<String> {
    let expected = normalize_linux_sysfs_usb_ancestor(hid_ancestor)?;
    let entries = std::fs::read_dir(sound_class_root).ok()?;
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev_link = entry.path().join("device");
        let Ok(canonical) = std::fs::canonicalize(&dev_link) else {
            continue;
        };
        let Some(canon_str) = canonical.to_str() else {
            continue;
        };
        if let Some(audio_ancestor) = normalize_linux_sysfs_usb_ancestor(canon_str)
            && audio_ancestors_match(&expected, &audio_ancestor)
        {
            return Some(audio_ancestor);
        }
    }
    None
}

/// 在 Linux `/sys/class/sound/card*/device` 中探测与当前 HID 物理 USB 祖先一致的声卡祖先路径。
pub fn resolve_linux_audio_usb_ancestor(hid_ancestor: &str) -> Option<String> {
    probe_linux_audio_usb_ancestor_in_root(Path::new("/sys/class/sound"), hid_ancestor)
}

/// 按当前操作系统解析 HID 设备路径对应的物理 USB 祖先路径（Fail-Closed：缺失或非法时返回 `None`）。
pub fn resolve_hid_usb_ancestor_path(hid_path: &str) -> Option<String> {
    let trimmed = hid_path.trim();
    if trimmed.is_empty() {
        return None;
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(dev_name) = Path::new(trimmed).file_name().and_then(|n| n.to_str())
            && dev_name.starts_with("hidraw")
        {
            let sysfs_link = format!("/sys/class/hidraw/{dev_name}/device");
            if let Ok(canonical) = std::fs::canonicalize(&sysfs_link)
                && let Some(canon_str) = canonical.to_str()
            {
                return normalize_linux_sysfs_usb_ancestor(canon_str);
            }
        }
        normalize_linux_sysfs_usb_ancestor(trimmed)
    }

    #[cfg(target_os = "macos")]
    {
        normalize_macos_iokit_usb_ancestor(trimmed)
    }

    #[cfg(target_os = "windows")]
    {
        windows_ancestor::resolve_windows_interface_usb_ancestor(trimmed)
            .or_else(|| normalize_windows_setupapi_usb_ancestor(trimmed))
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Some(trimmed.to_owned())
    }
}
