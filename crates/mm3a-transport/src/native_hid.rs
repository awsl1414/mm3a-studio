//! 基于 `hidapi` 的跨平台原生 USB HID 发现、报告描述符 `0x4B` 校验与独立阻塞 I/O 工作线程实现（`native-hid` feature）。

#[cfg(target_os = "windows")]
#[path = "native_hid_windows.rs"]
mod windows_ancestor;

use std::ffi::CString;
use std::path::Path;
use std::sync::{Mutex, mpsc};
use std::thread;

use hidapi::HidApi;
use mm3a_protocol::constants::{
    HID_REPORT_ID, HID_REPORT_LEN, HID_STALE_DRAIN_LIMIT, HID_USAGE_PAGE, USB_PID, USB_VID,
};
use tokio::sync::oneshot;

use crate::identity::{IdentityRejection, PhysicalDeviceIdentity};
use crate::traits::{BoxFuture, HidTransport, TransportError};

/// USB HID 规范（HID 1.11）单个设备报告描述符最大读取缓冲（4 KiB）。
const HID_MAX_REPORT_DESCRIPTOR_LEN: usize = 4_096;
/// USB HID 规范 Long Item 头部标识字节（`0xFE`）。
const HID_LONG_ITEM_PREFIX: u8 = 0xFE;
/// USB HID 规范 Global Item 类型编码（`(prefix >> 2) & 0x03 == 1`）。
const HID_ITEM_TYPE_GLOBAL: u8 = 0x01;
/// USB HID 规范 Global `Report ID` 标签编码（`(prefix >> 4) & 0x0F == 0x08`）。
const HID_GLOBAL_TAG_REPORT_ID: u8 = 0x08;

/// `hidapi` 枚举到的物理 MM3A HID 接口摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumeratedHidDevice {
    pub path: String,
    pub serial_number: Option<String>,
    pub product_string: Option<String>,
    pub usage_page: u16,
    pub interface_number: i32,
}

/// 通过 `Report 0x4B` 与物理 USB 祖先路径校验后的可连接 MM3A HID 设备。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredHidDevice {
    pub info: EnumeratedHidDevice,
    pub identity: PhysicalDeviceIdentity,
}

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

pub use crate::identity::audio_ancestors_match;

/// 校验 HID 中断写返回值必须严格等于 64 字节完整报告长度。
pub(crate) fn validate_hid_write_len(written: usize) -> Result<(), TransportError> {
    if written == HID_REPORT_LEN {
        Ok(())
    } else {
        Err(TransportError::Io {
            message: format!("HID 短写异常：期望 {HID_REPORT_LEN} B，实际写入 {written} B"),
        })
    }
}

/// 校验 HID 中断读返回值仅允许 `0`（超时无数据）或完整 64 字节报告，严禁短读补零放行。
pub(crate) fn validate_hid_read_len(
    read_bytes: usize,
    buf: [u8; HID_REPORT_LEN],
) -> Result<Option<[u8; HID_REPORT_LEN]>, TransportError> {
    match read_bytes {
        0 => Ok(None),
        HID_REPORT_LEN => Ok(Some(buf)),
        other => Err(TransportError::Io {
            message: format!("HID 短读异常：期望 {HID_REPORT_LEN} B，实际读取 {other} B"),
        }),
    }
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

/// 枚举匹配 MM3A `VID:PID`（`0x35D8:0x012E`）的已连接 USB HID 接口。
pub fn enumerate_mm3a_hid_devices() -> Result<Vec<EnumeratedHidDevice>, TransportError> {
    let api = HidApi::new().map_err(|err| TransportError::Io {
        message: format!("hidapi 初始化失败：{err}"),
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

/// 发现并执行两级 Fail-Closed 身份与报告描述符 `0x4B` 校验的 MM3A HID 控制端点列表。
///
/// 仅返回同时满足 `VID 0x35D8 / PID 0x012E`、报告描述符含 Report ID `0x4B`
/// 且具有有效物理 USB 祖先路径的设备。
pub fn discover_mm3a_hid_devices() -> Result<Vec<DiscoveredHidDevice>, TransportError> {
    let api = HidApi::new().map_err(|err| TransportError::Io {
        message: format!("hidapi 初始化失败：{err}"),
    })?;

    let mut discovered = Vec::new();
    for info in api.device_list() {
        if info.vendor_id() != USB_VID || info.product_id() != USB_PID {
            continue;
        }
        if info.usage_page() != HID_USAGE_PAGE && info.usage_page() != 0 {
            continue;
        }

        let path = info.path().to_string_lossy().into_owned();
        let Ok(dev) = api.open_path(info.path()) else {
            continue;
        };

        let mut desc_buf = [0_u8; HID_MAX_REPORT_DESCRIPTOR_LEN];
        let has_report_4b = match dev.get_report_descriptor(&mut desc_buf) {
            Ok(len) if len > 0 && len <= desc_buf.len() => {
                report_descriptor_has_report_4b(&desc_buf[..len])
            }
            _ => false,
        };
        if !has_report_4b {
            continue;
        }

        let hid_ancestor = resolve_hid_usb_ancestor_path(&path);
        // ADR-007 Level-2 要求 `audio_usb_ancestor_path` 严格来自系统当前活动默认音频输出
        // （CoreAudio/WASAPI/PipeWire/PulseAudio 默认 Sink），被动 HID 枚举阶段禁止用任意
        // `/sys/class/sound/card*` 预填，否则在耳机/HDMI 为默认输出时会误放行音量键拦截。
        let audio_ancestor = None;

        let identity = PhysicalDeviceIdentity {
            usb_vid: Some(info.vendor_id()),
            usb_pid: Some(info.product_id()),
            hid_usb_ancestor_path: hid_ancestor,
            audio_usb_ancestor_path: audio_ancestor,
            hid_has_report_4b: true,
            usb_serial: info.serial_number().map(str::to_owned),
            ble_address: None,
            advertised_name: info.product_string().map(str::to_owned),
        };
        if identity.verify_usb_device_fail_closed().is_err() {
            continue;
        }

        discovered.push(DiscoveredHidDevice {
            info: EnumeratedHidDevice {
                path,
                serial_number: info.serial_number().map(str::to_owned),
                product_string: info.product_string().map(str::to_owned),
                usage_page: info.usage_page(),
                interface_number: info.interface_number(),
            },
            identity,
        });
    }
    tracing::debug!(count = discovered.len(), "完成 USB HID 物理设备探测");
    Ok(discovered)
}

enum HidWorkerRequest {
    Write {
        frame: [u8; HID_REPORT_LEN],
        reply: oneshot::Sender<Result<(), TransportError>>,
    },
    Read {
        timeout_ms: u64,
        reply: oneshot::Sender<Result<Option<[u8; HID_REPORT_LEN]>, TransportError>>,
    },
    DrainStale {
        max_reads: usize,
        reply: oneshot::Sender<Result<usize, TransportError>>,
    },
}

/// 将阻塞式 `hidapi::HidDevice` 隔离在专用操作系统线程中的对象安全异步传输包装。
///
/// 避免同步 USB 中断读阻塞 Tokio 异步调度器，打开时强制读取并校验原始 Report Descriptor
/// 包含 Report ID `0x4B`，且严格持有物理设备身份用于 Fail-Closed 门控。
#[derive(Debug)]
pub struct NativeHidTransport {
    identity: PhysicalDeviceIdentity,
    tx: Mutex<mpsc::Sender<HidWorkerRequest>>,
}

impl NativeHidTransport {
    /// 打开由 [`discover_mm3a_hid_devices`] 发现并通过预检的 MM3A HID 设备。
    pub fn open_discovered(dev: &DiscoveredHidDevice) -> Result<Self, TransportError> {
        Self::open_path(&dev.info.path, dev.identity.clone())
    }

    /// 按设备路径打开物理 MM3A HID 接口，强制执行 Report Descriptor `0x4B` 校验并启动阻塞 I/O 工作线程。
    pub fn open_path(path: &str, identity: PhysicalDeviceIdentity) -> Result<Self, TransportError> {
        identity.verify_usb_device_fail_closed()?;
        tracing::info!(
            interface_path = %path,
            has_serial = identity.usb_serial.is_some(),
            "打开原生 USB HID 设备通道"
        );
        let c_path = CString::new(path).map_err(|err| TransportError::Io {
            message: format!("无效的 HID 设备路径 `{path}`：{err}"),
        })?;

        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), TransportError>>();
        let (req_tx, req_rx) = mpsc::channel::<HidWorkerRequest>();

        thread::Builder::new()
            .name("mm3a-hid-io".to_owned())
            .spawn(move || {
                let device = match HidApi::new().and_then(|api| api.open_path(&c_path)) {
                    Ok(dev) => dev,
                    Err(err) => {
                        let _ = ready_tx.send(Err(TransportError::Io {
                            message: format!("打开 HID 设备失败：{err}"),
                        }));
                        return;
                    }
                };

                // 打开后二次核验真实设备的 Report Descriptor 包含 Report ID 0x4B（Fail-Closed）。
                let mut desc_buf = [0_u8; HID_MAX_REPORT_DESCRIPTOR_LEN];
                let has_4b = match device.get_report_descriptor(&mut desc_buf) {
                    Ok(len) if len > 0 && len <= desc_buf.len() => {
                        report_descriptor_has_report_4b(&desc_buf[..len])
                    }
                    _ => false,
                };
                if !has_4b {
                    let _ = ready_tx.send(Err(TransportError::IdentityRejected(
                        IdentityRejection::MissingReport4b,
                    )));
                    return;
                }

                let _ = ready_tx.send(Ok(()));

                while let Ok(req) = req_rx.recv() {
                    match req {
                        HidWorkerRequest::Write { frame, reply } => {
                            // 仅走中断 OUT 写入 64 B，绝不触发会 STALL 的 EP0 SET_REPORT。
                            let res = device
                                .write(&frame)
                                .map_err(|err| TransportError::Io {
                                    message: format!("HID 写入失败：{err}"),
                                })
                                .and_then(validate_hid_write_len);
                            let _ = reply.send(res);
                        }
                        HidWorkerRequest::Read { timeout_ms, reply } => {
                            let mut buf = [0_u8; HID_REPORT_LEN];
                            let timeout = i32::try_from(timeout_ms).unwrap_or(i32::MAX);
                            let res = device
                                .read_timeout(&mut buf, timeout)
                                .map_err(|err| TransportError::Io {
                                    message: format!("HID 读取失败：{err}"),
                                })
                                .and_then(|n| validate_hid_read_len(n, buf));
                            let _ = reply.send(res);
                        }
                        HidWorkerRequest::DrainStale { max_reads, reply } => {
                            let limit = max_reads.min(HID_STALE_DRAIN_LIMIT);
                            let mut drained = 0_usize;
                            let mut buf = [0_u8; HID_REPORT_LEN];
                            let mut result = Ok(0_usize);
                            for _ in 0..limit {
                                match device.read_timeout(&mut buf, 0) {
                                    Ok(0) => {
                                        result = Ok(drained);
                                        break;
                                    }
                                    Ok(_) => {
                                        drained += 1;
                                        result = Ok(drained);
                                    }
                                    Err(err) => {
                                        result = Err(TransportError::Io {
                                            message: format!("HID 排空读取失败：{err}"),
                                        });
                                        break;
                                    }
                                }
                            }
                            let _ = reply.send(result);
                        }
                    }
                }
            })
            .map_err(|err| TransportError::Io {
                message: format!("启动 HID 阻塞工作线程失败：{err}"),
            })?;

        ready_rx
            .recv()
            .map_err(|_| TransportError::Disconnected)??;

        Ok(Self {
            identity,
            tx: Mutex::new(req_tx),
        })
    }
}

impl HidTransport for NativeHidTransport {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>> {
        let frame_copy = *frame;
        Box::pin(async move {
            let (reply_tx, reply_rx) = oneshot::channel();
            {
                let sender = self
                    .tx
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                sender
                    .send(HidWorkerRequest::Write {
                        frame: frame_copy,
                        reply: reply_tx,
                    })
                    .map_err(|_| TransportError::Disconnected)?;
            }
            reply_rx.await.map_err(|_| TransportError::Disconnected)?
        })
    }

    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
        Box::pin(async move {
            let (reply_tx, reply_rx) = oneshot::channel();
            {
                let sender = self
                    .tx
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                sender
                    .send(HidWorkerRequest::Read {
                        timeout_ms,
                        reply: reply_tx,
                    })
                    .map_err(|_| TransportError::Disconnected)?;
            }
            reply_rx.await.map_err(|_| TransportError::Disconnected)?
        })
    }

    fn drain_stale_reports(
        &self,
        max_reads: usize,
    ) -> BoxFuture<'_, Result<usize, TransportError>> {
        Box::pin(async move {
            let (reply_tx, reply_rx) = oneshot::channel();
            {
                let sender = self
                    .tx
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                sender
                    .send(HidWorkerRequest::DrainStale {
                        max_reads,
                        reply: reply_tx,
                    })
                    .map_err(|_| TransportError::Disconnected)?;
            }
            reply_rx.await.map_err(|_| TransportError::Disconnected)?
        })
    }

    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        Some(&self.identity)
    }
}
