//! 基于 `hidapi` 的跨平台原生 USB HID 发现、macOS 共享打开、路径去重与单次打开工作线程接入（`native-hid` feature）。

mod ancestor;
#[cfg(test)]
mod tests;
mod worker;

use std::collections::{HashMap, HashSet};
use std::ffi::CString;

use hidapi::{HidApi, HidDevice};
use mm3a_protocol::constants::{HID_USAGE_PAGE, USB_PID, USB_VID};

use self::ancestor::HID_MAX_REPORT_DESCRIPTOR_LEN;
pub use self::ancestor::{
    audio_ancestors_match, normalize_linux_sysfs_usb_ancestor,
    normalize_macos_audio_iokit_usb_ancestor, normalize_macos_iokit_usb_ancestor,
    normalize_windows_audio_setupapi_usb_ancestor, normalize_windows_container_id,
    normalize_windows_setupapi_usb_ancestor, probe_linux_audio_usb_ancestor_in_root,
    report_descriptor_has_report_4b, resolve_hid_usb_ancestor_path,
    resolve_linux_audio_usb_ancestor, resolve_windows_audio_usb_ancestor,
    select_windows_usb_composite_parent,
};
pub use self::worker::{HID_WRITE_TIMEOUT, HID_WRITE_TIMEOUT_MS, NativeHidTransport};
#[cfg(test)]
pub(crate) use self::worker::{validate_hid_read_len, validate_hid_write_len};
use crate::identity::PhysicalDeviceIdentity;
use crate::traits::TransportError;

/// Consumer Control Usage Page (`0x000C`)：macOS `IOHIDDevice` 上 MM3A 的 `PrimaryUsagePage` 为 `0x000C`，
/// 与控制面 `0x008C` 共享同一物理 HID 接口路径；当 `DeviceUsagePairs` 未拆分枚举 `0x008C` 时允许作为回退候选进入 `0x4B` 描述符校验。
pub const HID_USAGE_PAGE_CONSUMER_CONTROL: u16 = 0x000C;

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

/// 单次打开模式返回的已校验 MM3A HID 设备及其就绪工作线程传输句柄。
#[derive(Debug)]
pub struct OpenedHidDevice {
    pub discovered: DiscoveredHidDevice,
    pub transport: NativeHidTransport,
}

/// 原始 `hidapi` 设备条目摘要（用于纯函数去重与单元测试）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawHidCandidate {
    pub vendor_id: u16,
    pub product_id: u16,
    pub path: String,
    pub serial_number: Option<String>,
    pub product_string: Option<String>,
    pub usage_page: u16,
    pub interface_number: i32,
}

#[inline]
const fn usage_page_priority(usage_page: u16) -> u8 {
    match usage_page {
        HID_USAGE_PAGE => 3,
        0 => 2,
        HID_USAGE_PAGE_CONSUMER_CONTROL => 1,
        _ => 0,
    }
}

/// 纯函数：过滤 MM3A `VID:PID`，按规范 `path` 去重（优先保留 `usage_page == 0x008C`），
/// 并在同一物理 USB 祖先未单独枚举 `0x008C` 时允许回退检查 `0x000C` / `0`，避免 macOS `DeviceUsagePairs` 变化或重复路径二次打开。
pub(super) fn deduplicate_mm3a_hid_candidates(
    raw_candidates: impl IntoIterator<Item = RawHidCandidate>,
) -> Vec<EnumeratedHidDevice> {
    let mut order: Vec<String> = Vec::new();
    let mut by_path: HashMap<String, EnumeratedHidDevice> = HashMap::new();

    for cand in raw_candidates {
        if cand.vendor_id != USB_VID || cand.product_id != USB_PID {
            continue;
        }
        let priority = usage_page_priority(cand.usage_page);
        if priority == 0 {
            continue;
        }
        let canonical_path = cand.path.trim().to_owned();
        if canonical_path.is_empty() {
            continue;
        }

        let item = EnumeratedHidDevice {
            path: canonical_path.clone(),
            serial_number: cand.serial_number,
            product_string: cand.product_string,
            usage_page: cand.usage_page,
            interface_number: cand.interface_number,
        };

        if let Some(existing) = by_path.get_mut(&canonical_path) {
            let existing_priority = usage_page_priority(existing.usage_page);
            if priority > existing_priority {
                let fallback_serial = existing.serial_number.clone();
                let fallback_product = existing.product_string.clone();
                *existing = item;
                if existing.serial_number.is_none() {
                    existing.serial_number = fallback_serial;
                }
                if existing.product_string.is_none() {
                    existing.product_string = fallback_product;
                }
            } else {
                if existing.serial_number.is_none() {
                    existing.serial_number = item.serial_number;
                }
                if existing.product_string.is_none() {
                    existing.product_string = item.product_string;
                }
            }
        } else {
            order.push(canonical_path.clone());
            by_path.insert(canonical_path, item);
        }
    }

    let mut deduped: Vec<EnumeratedHidDevice> = order
        .into_iter()
        .filter_map(|path| by_path.remove(&path))
        .collect();

    // 若同一物理 USB 祖先已有显式 `0x008C` 接口（例如 Windows 拆分 `&col01 (0x000C)` / `&col02 (0x008C)`），
    // 剔除同祖先上的 `0x000C` 回退项，仅保留控制面 `0x008C`；若未枚举 `0x008C`，保留 `0x000C` 进入 `0x4B` 实测。
    let explicit_8c_ancestors: HashSet<String> = deduped
        .iter()
        .filter(|dev| dev.usage_page == HID_USAGE_PAGE)
        .filter_map(|dev| resolve_hid_usb_ancestor_path(&dev.path))
        .collect();

    if !explicit_8c_ancestors.is_empty() {
        deduped.retain(|dev| {
            if dev.usage_page != HID_USAGE_PAGE_CONSUMER_CONTROL {
                return true;
            }
            resolve_hid_usb_ancestor_path(&dev.path)
                .is_none_or(|ancestor| !explicit_8c_ancestors.contains(&ancestor))
        });
    }

    deduped
}

fn collect_mm3a_hid_candidates(api: &HidApi) -> Vec<EnumeratedHidDevice> {
    let raw = api.device_list().map(|info| RawHidCandidate {
        vendor_id: info.vendor_id(),
        product_id: info.product_id(),
        path: info.path().to_string_lossy().into_owned(),
        serial_number: info.serial_number().map(str::to_owned),
        product_string: info.product_string().map(str::to_owned),
        usage_page: info.usage_page(),
        interface_number: info.interface_number(),
    });
    deduplicate_mm3a_hid_candidates(raw)
}

/// 枚举匹配 MM3A `VID:PID`（`0x35D8:0x012E`）的已连接 USB HID 接口（按规范路径去重并优先 `0x008C`）。
pub fn enumerate_mm3a_hid_devices() -> Result<Vec<EnumeratedHidDevice>, TransportError> {
    let api = HidApi::new().map_err(|err| TransportError::Io {
        message: format!("hidapi 初始化失败：{err}"),
    })?;
    Ok(collect_mm3a_hid_candidates(&api))
}

fn probe_verified_mm3a_hid_devices() -> Result<Vec<(DiscoveredHidDevice, HidDevice)>, TransportError>
{
    let api = HidApi::new().map_err(|err| TransportError::Io {
        message: format!("hidapi 初始化失败：{err}"),
    })?;

    let candidates = collect_mm3a_hid_candidates(&api);
    let mut verified = Vec::new();

    for info in candidates {
        let c_path = match CString::new(info.path.as_str()) {
            Ok(c_path) => c_path,
            Err(err) => {
                tracing::warn!(
                    path = %info.path,
                    usage_page = format_args!("0x{:04X}", info.usage_page),
                    error = %err,
                    "跳过包含非法 NUL 字节的 USB HID 路径"
                );
                continue;
            }
        };

        let dev = match api.open_path(&c_path) {
            Ok(dev) => dev,
            Err(err) => {
                tracing::warn!(
                    path = %info.path,
                    usage_page = format_args!("0x{:04X}", info.usage_page),
                    interface_number = info.interface_number,
                    error = %err,
                    "打开候选 USB HID 接口失败，跳过该路径"
                );
                continue;
            }
        };

        let mut desc_buf = [0_u8; HID_MAX_REPORT_DESCRIPTOR_LEN];
        let has_report_4b = match dev.get_report_descriptor(&mut desc_buf) {
            Ok(len) if len > 0 && len <= desc_buf.len() => {
                let matched = report_descriptor_has_report_4b(&desc_buf[..len]);
                if !matched {
                    tracing::warn!(
                        path = %info.path,
                        usage_page = format_args!("0x{:04X}", info.usage_page),
                        desc_len = len,
                        "候选 USB HID 报告描述符未声明 Report ID 0x4B，跳过"
                    );
                }
                matched
            }
            Ok(len) => {
                tracing::warn!(
                    path = %info.path,
                    usage_page = format_args!("0x{:04X}", info.usage_page),
                    desc_len = len,
                    "候选 USB HID 报告描述符长度异常，跳过"
                );
                false
            }
            Err(err) => {
                tracing::warn!(
                    path = %info.path,
                    usage_page = format_args!("0x{:04X}", info.usage_page),
                    error = %err,
                    "读取候选 USB HID 报告描述符失败，跳过"
                );
                false
            }
        };
        if !has_report_4b {
            continue;
        }

        let hid_ancestor = resolve_hid_usb_ancestor_path(&info.path);
        // ADR-007 Level-2 要求 `audio_usb_ancestor_path` 严格来自系统当前活动默认音频输出
        // （CoreAudio/WASAPI/PipeWire/PulseAudio 默认 Sink），被动 HID 枚举阶段禁止用任意
        // `/sys/class/sound/card*` 预填，否则在耳机/HDMI 为默认输出时会误放行音量键拦截。
        let identity = PhysicalDeviceIdentity {
            usb_vid: Some(USB_VID),
            usb_pid: Some(USB_PID),
            hid_usb_ancestor_path: hid_ancestor,
            audio_usb_ancestor_path: None,
            hid_has_report_4b: true,
            usb_serial: info.serial_number.clone(),
            ble_address: None,
            advertised_name: info.product_string.clone(),
        };
        if let Err(rej) = identity.verify_usb_device_fail_closed() {
            tracing::warn!(
                path = %info.path,
                usage_page = format_args!("0x{:04X}", info.usage_page),
                reason = %rej,
                "候选 USB HID 接口未通过 Fail-Closed 物理身份校验，跳过"
            );
            continue;
        }

        verified.push((DiscoveredHidDevice { info, identity }, dev));
    }

    tracing::debug!(count = verified.len(), "完成 USB HID 物理设备探测");
    Ok(verified)
}

/// 发现并执行两级 Fail-Closed 身份与报告描述符 `0x4B` 校验的 MM3A HID 控制端点列表。
///
/// 仅返回同时满足 `VID 0x35D8 / PID 0x012E`、报告描述符含 Report ID `0x4B`
/// 且具有有效物理 USB 祖先路径的设备。
pub fn discover_mm3a_hid_devices() -> Result<Vec<DiscoveredHidDevice>, TransportError> {
    Ok(probe_verified_mm3a_hid_devices()?
        .into_iter()
        .map(|(discovered, _dev)| discovered)
        .collect())
}

/// 单次打开模式：发现、校验 Report ID `0x4B` 并将已打开的 `HidDevice` 直接移交 `mm3a-hid-io` 工作线程，
/// 彻底消除 `discover_mm3a_hid_devices` + `open_discovered` 导致的重复打开关闭与二次描述符读取。
pub fn discover_and_open_mm3a_hid_devices() -> Result<Vec<OpenedHidDevice>, TransportError> {
    let verified = probe_verified_mm3a_hid_devices()?;
    let mut opened = Vec::with_capacity(verified.len());
    for (discovered, device) in verified {
        match NativeHidTransport::from_verified_device(device, discovered.identity.clone()) {
            Ok(transport) => opened.push(OpenedHidDevice {
                discovered,
                transport,
            }),
            Err(err) => {
                tracing::warn!(
                    path = %discovered.info.path,
                    usage_page = format_args!("0x{:04X}", discovered.info.usage_page),
                    error = %err,
                    "单次打开移交 USB HID 工作线程失败，跳过该设备"
                );
            }
        }
    }
    Ok(opened)
}
