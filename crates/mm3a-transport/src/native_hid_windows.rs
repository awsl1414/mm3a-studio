//! Windows `CfgMgr32` 物理 USB 复合设备祖先解析（`DEVPKEY_Device_ContainerId` + `CM_Get_Parent` 回退）。
//!
//! 在 Windows `usbccgp` 复合设备上，HID 接口（`&MI_02`）与 UAC1 音频接口（`&MI_00`）
//! 位于不同的子设备树节点且拥有不同的接口级 `instance_id`；通过查询共享的
//! `DEVPKEY_Device_ContainerId` 或沿 `CM_Get_Parent` 上溯至复合父节点 `USB\VID_...&PID_...`，
//! 可让两者的物理 USB 祖先路径严格一致，同时仍区分插在不同端口上的多台同型号 MM3A。

#![allow(unsafe_code)]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use super::{normalize_windows_container_id, select_windows_usb_composite_parent};

type ConfigRet = u32;
type DevInst = u32;
type DevPropType = u32;

const CR_SUCCESS: ConfigRet = 0;
const CR_BUFFER_SMALL: ConfigRet = 0x0000_001A;
const CM_LOCATE_DEVNODE_NORMAL: u32 = 0;
const DEVPROP_TYPE_GUID: DevPropType = 0x0000_000D;
const DEVPROP_TYPE_STRING: DevPropType = 0x0000_0012;
const MAX_PARENT_WALK_DEPTH: usize = 5;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct DevPropKey {
    fmtid: Guid,
    pid: u32,
}

/// `DEVPKEY_Device_InstanceId`: `{78c34fc8-104a-4aca-9ea4-524d52996e57}, 256`
const DEVPKEY_DEVICE_INSTANCE_ID: DevPropKey = DevPropKey {
    fmtid: Guid {
        data1: 0x78c3_4fc8,
        data2: 0x104a,
        data3: 0x4aca,
        data4: [0x9e, 0xa4, 0x52, 0x4d, 0x52, 0x99, 0x6e, 0x57],
    },
    pid: 256,
};

/// `DEVPKEY_Device_ContainerId`: `{8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c}, 2`
const DEVPKEY_DEVICE_CONTAINER_ID: DevPropKey = DevPropKey {
    fmtid: Guid {
        data1: 0x8c7e_d206,
        data2: 0x3f8a,
        data3: 0x4827,
        data4: [0xb3, 0xab, 0xae, 0x9e, 0x1f, 0xae, 0xfc, 0x6c],
    },
    pid: 2,
};

#[link(name = "cfgmgr32")]
unsafe extern "system" {
    fn CM_Get_Device_Interface_PropertyW(
        psz_device_interface: *const u16,
        property_key: *const DevPropKey,
        property_type: *mut DevPropType,
        property_buffer: *mut u8,
        property_buffer_size: *mut u32,
        ul_flags: u32,
    ) -> ConfigRet;

    fn CM_Locate_DevNodeW(
        pdn_dev_inst: *mut DevInst,
        p_device_id: *const u16,
        ul_flags: u32,
    ) -> ConfigRet;

    fn CM_Get_DevNode_PropertyW(
        dn_dev_inst: DevInst,
        property_key: *const DevPropKey,
        property_type: *mut DevPropType,
        property_buffer: *mut u8,
        property_buffer_size: *mut u32,
        ul_flags: u32,
    ) -> ConfigRet;

    fn CM_Get_Parent(pdn_dev_inst: *mut DevInst, dn_dev_inst: DevInst, ul_flags: u32) -> ConfigRet;

    fn CM_Get_Device_IDW(
        dn_dev_inst: DevInst,
        buffer: *mut u16,
        buffer_len: u32,
        ul_flags: u32,
    ) -> ConfigRet;
}

fn to_wide_nul(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn format_guid_string(g: &Guid) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7],
    )
}

fn query_interface_instance_id(interface_path: &str) -> Option<String> {
    let wide_iface = to_wide_nul(interface_path);
    let mut prop_type: DevPropType = 0;
    let mut buf_size: u32 = 0;
    // SAFETY: 首次调用传入空缓冲区查询所需字节长度，指针均为有效栈变量或 NUL 结尾 UTF-16 字符串。
    let cr = unsafe {
        CM_Get_Device_Interface_PropertyW(
            wide_iface.as_ptr(),
            &raw const DEVPKEY_DEVICE_INSTANCE_ID,
            &raw mut prop_type,
            std::ptr::null_mut(),
            &raw mut buf_size,
            0,
        )
    };
    if (cr != CR_BUFFER_SMALL && cr != CR_SUCCESS) || buf_size < 2 || buf_size > 8192 {
        return None;
    }
    let mut buf = vec![0_u8; buf_size as usize];
    // SAFETY: `buf` 已分配精确 `buf_size` 字节，由内核写入 UTF-16 实例 ID。
    let cr = unsafe {
        CM_Get_Device_Interface_PropertyW(
            wide_iface.as_ptr(),
            &raw const DEVPKEY_DEVICE_INSTANCE_ID,
            &raw mut prop_type,
            buf.as_mut_ptr(),
            &raw mut buf_size,
            0,
        )
    };
    if cr != CR_SUCCESS || prop_type != DEVPROP_TYPE_STRING {
        return None;
    }
    let u16_slice: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&w| w != 0)
        .collect();
    let text = String::from_utf16_lossy(&u16_slice);
    (!text.is_empty()).then_some(text)
}

fn locate_devnode(instance_id: &str) -> Option<DevInst> {
    let wide = to_wide_nul(instance_id);
    let mut dev_inst: DevInst = 0;
    // SAFETY: `wide` 为 NUL 结尾 UTF-16 字符串，`dev_inst` 为有效输出指针。
    let cr =
        unsafe { CM_Locate_DevNodeW(&raw mut dev_inst, wide.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
    (cr == CR_SUCCESS && dev_inst != 0).then_some(dev_inst)
}

fn query_devnode_container_id(dev_inst: DevInst) -> Option<String> {
    let mut prop_type: DevPropType = 0;
    let mut guid = Guid {
        data1: 0,
        data2: 0,
        data3: 0,
        data4: [0; 8],
    };
    let mut buf_size = u32::try_from(std::mem::size_of::<Guid>()).ok()?;
    // SAFETY: `guid` 缓冲区大小与 `buf_size` 精确匹配 `size_of::<Guid>()`（16 字节）。
    let cr = unsafe {
        CM_Get_DevNode_PropertyW(
            dev_inst,
            &raw const DEVPKEY_DEVICE_CONTAINER_ID,
            &raw mut prop_type,
            (&raw mut guid).cast::<u8>(),
            &raw mut buf_size,
            0,
        )
    };
    if cr != CR_SUCCESS || prop_type != DEVPROP_TYPE_GUID {
        return None;
    }
    normalize_windows_container_id(&format_guid_string(&guid))
}

fn query_devnode_id(dev_inst: DevInst) -> Option<String> {
    let mut buf = vec![0_u16; 512];
    let buf_len = u32::try_from(buf.len()).ok()?;
    // SAFETY: `buf` 具有 `buf_len` 个 UTF-16 字符容量。
    let cr = unsafe { CM_Get_Device_IDW(dev_inst, buf.as_mut_ptr(), buf_len, 0) };
    if cr != CR_SUCCESS {
        return None;
    }
    let nul_pos = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let text = String::from_utf16_lossy(&buf[..nul_pos]);
    (!text.is_empty()).then_some(text)
}

/// 通过 Windows `CfgMgr32` 将设备接口路径（`\\?\hid#...` 或 `\\?\usb#...`）或设备实例 ID
/// 解析为跨复合接口一致的物理 USB 祖先键：优先返回 `DEVPKEY_Device_ContainerId`，
/// 不可用时沿 `CM_Get_Parent` 上溯至共享复合父设备 `USB\VID_...&PID_...`。
pub(super) fn resolve_windows_interface_usb_ancestor(path_or_instance: &str) -> Option<String> {
    let instance_id = if path_or_instance.starts_with(r"\\?\") {
        query_interface_instance_id(path_or_instance)?
    } else {
        path_or_instance.to_owned()
    };
    let dev_inst = locate_devnode(&instance_id)?;
    if let Some(cid) = query_devnode_container_id(dev_inst) {
        return Some(cid);
    }

    let mut chain = vec![instance_id];
    let mut current = dev_inst;
    for _ in 0..MAX_PARENT_WALK_DEPTH {
        let mut parent: DevInst = 0;
        // SAFETY: `current` 为有效 DevInst，`parent` 为有效栈输出指针。
        let cr = unsafe { CM_Get_Parent(&raw mut parent, current, 0) };
        if cr != CR_SUCCESS || parent == 0 || parent == current {
            break;
        }
        if let Some(cid) = query_devnode_container_id(parent) {
            return Some(cid);
        }
        if let Some(parent_id) = query_devnode_id(parent) {
            chain.push(parent_id);
        }
        current = parent;
    }

    let refs: Vec<&str> = chain.iter().map(String::as_str).collect();
    select_windows_usb_composite_parent(&refs)
}
