//! Windows `WASAPI` (`IMMDeviceEnumerator` + `IAudioEndpointVolume`) 原生实现。
//!
//! 严格枚举活动输出端点（`eRender` + `DEVICE_STATE_ACTIVE`），校验枚举器/实例 ID 排除蓝牙
//! (`BTHENUM` / `BTHHFENUM`) 并匹配 `MOONDROP MM3A` USB 设备，写入前执行 dB 容差与静音防回环检查。

use std::ptr;

use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName, PKEY_Device_InstanceId,
};
use windows::Win32::Foundation::{PROPERTYKEY, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, ENDPOINT_HARDWARE_SUPPORT_MUTE, ENDPOINT_HARDWARE_SUPPORT_VOLUME,
    IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantClear, PropVariantToStringAlloc,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::PWSTR;

use crate::{
    MASTER_VOL_MAX_DB, OsAudioError, OsAudioSyncOutcome, OsAudioSyncTarget, UsbAudioEndpointProbe,
    classify_windows_usb_audio, db_to_linear_scalar, is_mm3a_usb_audio_device,
    should_skip_scalar_write_for_max, should_skip_volume_write_for_max, step_to_target_db_for_max,
    volume_min_db_for_max,
};

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn initialize() -> Result<Self, OsAudioError> {
        // SAFETY: 在当前工作线程初始化 COM 套间；若已处于 STA（`RPC_E_CHANGED_MODE`）则直接复用且不卸载。
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(OsAudioError::PlatformCallFailed(format!(
                "WASAPI CoInitializeEx 失败 (HRESULT=0x{:08x})",
                hr.0
            )))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: 仅当本次 `CoInitializeEx` 返回 `S_OK` / `S_FALSE` 时配对调用 `CoUninitialize`。
            unsafe {
                CoUninitialize();
            }
        }
    }
}

struct PropVariantGuard(PROPVARIANT);

impl Drop for PropVariantGuard {
    fn drop(&mut self) {
        // SAFETY: 释放由 `IPropertyStore::GetValue` 填充的 `PROPVARIANT` 内部资源。
        let _ = unsafe { PropVariantClear(&raw mut self.0) };
    }
}

struct CoTaskMemPwstr(PWSTR);

impl Drop for CoTaskMemPwstr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: 指针由 COM 分配器 (`GetId` / `PropVariantToStringAlloc`) 返回。
            unsafe {
                CoTaskMemFree(Some(self.0.0.cast()));
            }
        }
    }
}

fn read_property_string(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    // SAFETY: `key` 为有效 `PROPERTYKEY` 指针，返回值由 `PropVariantGuard` 负责 `PropVariantClear`。
    let prop = PropVariantGuard(unsafe { store.GetValue(key) }.ok()?);
    // SAFETY: 从已初始化的 `PROPVARIANT` 提取 UTF-16 字符串，由 `CoTaskMemPwstr` 负责释放。
    let pwstr = CoTaskMemPwstr(unsafe { PropVariantToStringAlloc(&raw const prop.0) }.ok()?);
    if pwstr.0.is_null() {
        return None;
    }
    // SAFETY: `pwstr.0` 非空且指向合法 NUL 结尾 UTF-16 缓冲区。
    unsafe { pwstr.0.to_string() }.ok()
}

fn read_device_id(device: &IMMDevice) -> Option<String> {
    // SAFETY: `GetId` 返回由 COM 任务内存分配器分配的 NUL 结尾 UTF-16 字符串。
    let pwstr = CoTaskMemPwstr(unsafe { device.GetId() }.ok()?);
    if pwstr.0.is_null() {
        return None;
    }
    // SAFETY: `pwstr.0` 非空且有效。
    unsafe { pwstr.0.to_string() }.ok()
}

fn find_mm3a_usb_endpoint() -> Result<(IMMDevice, String, String, String), OsAudioError> {
    // SAFETY: COM 已由调用方 `ComGuard` 初始化。
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|err| {
            OsAudioError::PlatformCallFailed(format!("创建 MMDeviceEnumerator 失败：{err}"))
        })?;

    // SAFETY: 仅枚举活动渲染输出设备，绝不触碰录音设备或离线设备。
    let collection = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        .map_err(|err| OsAudioError::PlatformCallFailed(format!("枚举音频输出端点失败：{err}")))?;

    // SAFETY: 读取集合元素数量。
    let count = unsafe { collection.GetCount() }
        .map_err(|err| OsAudioError::PlatformCallFailed(format!("读取音频端点数量失败：{err}")))?;

    for idx in 0..count {
        // SAFETY: `idx < count` 在有效索引范围内。
        let Ok(device) = (unsafe { collection.Item(idx) }) else {
            continue;
        };
        let endpoint_id = read_device_id(&device).unwrap_or_default();
        // SAFETY: 以只读模式打开设备属性存储。
        let Ok(store) = (unsafe { device.OpenPropertyStore(STGM_READ) }) else {
            continue;
        };
        let friendly_name =
            read_property_string(&store, &PKEY_Device_FriendlyName).unwrap_or_default();
        let enumerator_name =
            read_property_string(&store, &PKEY_Device_EnumeratorName).unwrap_or_default();
        let instance_id = read_property_string(&store, &PKEY_Device_InstanceId).unwrap_or_default();

        let is_usb = classify_windows_usb_audio(&enumerator_name, &instance_id, &endpoint_id);
        let uid_hint = format!("{enumerator_name} {instance_id} {endpoint_id}");
        if is_mm3a_usb_audio_device(&friendly_name, &uid_hint, is_usb) {
            return Ok((device, endpoint_id, friendly_name, uid_hint));
        }
    }

    Err(OsAudioError::EndpointNotFound)
}

fn activate_endpoint_volume(device: &IMMDevice) -> Result<IAudioEndpointVolume, OsAudioError> {
    // SAFETY: 激活标准 `IAudioEndpointVolume` COM 接口。
    unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(|err| {
        OsAudioError::PlatformCallFailed(format!("激活 IAudioEndpointVolume 失败：{err}"))
    })
}

fn read_volume_range_opt(ep: &IAudioEndpointVolume) -> Option<(f32, f32)> {
    let mut min_db = 0.0_f32;
    let mut max_db = 0.0_f32;
    let mut inc_db = 0.0_f32;
    // SAFETY: 三个输出指针均指向有效栈变量。
    unsafe { ep.GetVolumeRange(&raw mut min_db, &raw mut max_db, &raw mut inc_db) }.ok()?;
    if min_db.is_finite() && max_db.is_finite() && max_db > min_db {
        Some((min_db, max_db))
    } else {
        None
    }
}

fn apply_volume_step(
    ep: &IAudioEndpointVolume,
    step: u8,
    max_vol: u8,
) -> Result<bool, OsAudioError> {
    let (min_db, max_db) =
        read_volume_range_opt(ep).unwrap_or((volume_min_db_for_max(max_vol), MASTER_VOL_MAX_DB));
    let target_db = step_to_target_db_for_max(step, max_vol).clamp(min_db, max_db);

    // SAFETY: 读取当前端点主音量（dB）。
    if let Ok(current_db) = unsafe { ep.GetMasterVolumeLevel() }
        && should_skip_volume_write_for_max(current_db, target_db, max_vol)
    {
        return Ok(false);
    }

    // SAFETY: 写入精确 dB 音量；若驱动不支持直接 dB 设置则回退标量接口。
    if unsafe { ep.SetMasterVolumeLevel(target_db, ptr::null()) }.is_ok() {
        return Ok(true);
    }

    let target_scalar = db_to_linear_scalar(target_db, min_db, max_db);
    // SAFETY: 读取当前归一化主音量标量执行防回环比较。
    if let Ok(current_scalar) = unsafe { ep.GetMasterVolumeLevelScalar() }
        && should_skip_scalar_write_for_max(current_scalar, target_scalar, max_vol)
    {
        return Ok(false);
    }
    // SAFETY: 写入归一化主音量标量。
    unsafe { ep.SetMasterVolumeLevelScalar(target_scalar, ptr::null()) }
        .map_err(|err| OsAudioError::PlatformCallFailed(format!("WASAPI 设置主音量失败：{err}")))?;
    Ok(true)
}

fn apply_mute(ep: &IAudioEndpointVolume, target_muted: bool) -> Result<bool, OsAudioError> {
    // SAFETY: 读取当前端点静音状态。
    if let Ok(current) = unsafe { ep.GetMute() }
        && current.as_bool() == target_muted
    {
        return Ok(false);
    }
    // SAFETY: 写入目标静音状态。
    unsafe { ep.SetMute(target_muted, ptr::null()) }.map_err(|err| {
        OsAudioError::PlatformCallFailed(format!("WASAPI 设置静音状态失败：{err}"))
    })?;
    Ok(true)
}

pub(crate) fn sync_mm3a_usb_audio(
    target: OsAudioSyncTarget,
) -> Result<OsAudioSyncOutcome, OsAudioError> {
    let _com = ComGuard::initialize()?;
    let (device, _id, _name, _uid) = find_mm3a_usb_endpoint()?;
    let ep = activate_endpoint_volume(&device)?;
    let mut outcome = OsAudioSyncOutcome::default();
    if let Some(step) = target.volume_step {
        outcome.volume_updated = apply_volume_step(&ep, step, target.max_vol)?;
    }
    if let Some(muted) = target.muted {
        outcome.mute_updated = apply_mute(&ep, muted)?;
    }
    Ok(outcome)
}

pub(crate) fn probe_mm3a_usb_audio() -> Result<UsbAudioEndpointProbe, OsAudioError> {
    let _com = ComGuard::initialize()?;
    let (device, id, name, uid) = find_mm3a_usb_endpoint()?;
    let ep = activate_endpoint_volume(&device)?;
    let volume_db_range = read_volume_range_opt(&ep);
    // SAFETY: 只读查询端点硬件音量与静音能力位掩码。
    let hw_support = unsafe { ep.QueryHardwareSupport() }.ok();
    let hw_volume = hw_support.is_some_and(|mask| (mask & ENDPOINT_HARDWARE_SUPPORT_VOLUME) != 0);
    let hw_mute = hw_support.is_some_and(|mask| (mask & ENDPOINT_HARDWARE_SUPPORT_MUTE) != 0);
    // SAFETY: 只读查询端点当前音量与静音状态。
    let volume_db = unsafe { ep.GetMasterVolumeLevel() }.ok();
    // SAFETY: 只读查询端点当前标量音量。
    let volume_scalar = unsafe { ep.GetMasterVolumeLevelScalar() }.ok();
    // SAFETY: 只读查询端点当前静音标志。
    let muted = unsafe { ep.GetMute() }
        .ok()
        .map(windows::core::BOOL::as_bool);

    Ok(UsbAudioEndpointProbe {
        id,
        name,
        uid,
        volume_db,
        volume_scalar,
        volume_db_range,
        muted,
        volume_db_settable: hw_volume && volume_db_range.is_some(),
        volume_scalar_settable: hw_volume,
        mute_settable: hw_mute,
    })
}
