//! macOS `CoreAudio` + `CoreFoundation` 零外部依赖原生实现。
//!
//! 严格校验输出流数量 > 0 且 `kAudioDevicePropertyTransportType == kAudioDeviceTransportTypeUSB`
//! (`'usb '`)，避免误操作同名蓝牙 `MOONDROP MM3A` 或内置扬声器；
//! 音量同步优先直接读写 `kAudioDevicePropertyVolumeDecibels` (`'vold'`)，与 MM3A UAC1 FU2
//! 动态范围（`v2.2+` `-50.0..=0.0 dB` / 旧版 `-45.0..=0.0 dB`）精确对齐，并在不可写时回退至 `'db2v'` / 线性标量 `'volm'`。

use std::ffi::{CStr, c_char, c_void};
use std::ptr;

use crate::{
    MASTER_VOL_MAX_DB, OsAudioError, OsAudioSyncOutcome, OsAudioSyncTarget, UsbAudioEndpointProbe,
    db_to_linear_scalar, is_mm3a_usb_audio_device, should_skip_scalar_write_for_max,
    should_skip_volume_write_for_max, step_to_target_db_for_max, volume_min_db_for_max,
};

type AudioObjectID = u32;
type AudioDeviceID = u32;
type AudioObjectPropertySelector = u32;
type AudioObjectPropertyScope = u32;
type AudioObjectPropertyElement = u32;
type OSStatus = i32;
type CFIndex = isize;
type CFStringEncoding = u32;
type CFStringRef = *const c_void;
type CFTypeRef = *const c_void;

const NO_ERR: OSStatus = 0;
const K_AUDIO_OBJECT_SYSTEM_OBJECT: AudioObjectID = 1;
const K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL: AudioObjectPropertyScope = u32::from_be_bytes(*b"glob");
const K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT: AudioObjectPropertyScope = u32::from_be_bytes(*b"outp");
const K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN: AudioObjectPropertyElement = 0;

const K_AUDIO_HARDWARE_PROPERTY_DEVICES: AudioObjectPropertySelector = u32::from_be_bytes(*b"dev#");
const K_AUDIO_DEVICE_PROPERTY_STREAMS: AudioObjectPropertySelector = u32::from_be_bytes(*b"stm#");
const K_AUDIO_DEVICE_PROPERTY_TRANSPORT_TYPE: AudioObjectPropertySelector =
    u32::from_be_bytes(*b"tran");
const K_AUDIO_DEVICE_TRANSPORT_TYPE_USB: u32 = u32::from_be_bytes(*b"usb ");
const K_AUDIO_DEVICE_PROPERTY_DEVICE_NAME_CFSTRING: AudioObjectPropertySelector =
    u32::from_be_bytes(*b"lnam");
const K_AUDIO_DEVICE_PROPERTY_DEVICE_UID: AudioObjectPropertySelector =
    u32::from_be_bytes(*b"uid ");
const K_AUDIO_DEVICE_PROPERTY_VOLUME_DECIBELS: AudioObjectPropertySelector =
    u32::from_be_bytes(*b"vold");
const K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR: AudioObjectPropertySelector =
    u32::from_be_bytes(*b"volm");
const K_AUDIO_DEVICE_PROPERTY_VOLUME_RANGE_DECIBELS: AudioObjectPropertySelector =
    u32::from_be_bytes(*b"vdb#");
const K_AUDIO_DEVICE_PROPERTY_VOLUME_DECIBELS_TO_SCALAR: AudioObjectPropertySelector =
    u32::from_be_bytes(*b"db2v");
const K_AUDIO_DEVICE_PROPERTY_MUTE: AudioObjectPropertySelector = u32::from_be_bytes(*b"mute");

const K_CF_STRING_ENCODING_UTF8: CFStringEncoding = 0x0800_0100;

#[repr(C)]
#[derive(Clone, Copy)]
struct AudioObjectPropertyAddress {
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
    element: AudioObjectPropertyElement,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AudioValueRange {
    minimum: f64,
    maximum: f64,
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectHasProperty(
        in_object_id: AudioObjectID,
        in_address: *const AudioObjectPropertyAddress,
    ) -> u8;

    fn AudioObjectIsPropertySettable(
        in_object_id: AudioObjectID,
        in_address: *const AudioObjectPropertyAddress,
        out_is_settable: *mut u8,
    ) -> OSStatus;

    fn AudioObjectGetPropertyDataSize(
        in_object_id: AudioObjectID,
        in_address: *const AudioObjectPropertyAddress,
        in_qualifier_data_size: u32,
        in_qualifier_data: *const c_void,
        out_data_size: *mut u32,
    ) -> OSStatus;

    fn AudioObjectGetPropertyData(
        in_object_id: AudioObjectID,
        in_address: *const AudioObjectPropertyAddress,
        in_qualifier_data_size: u32,
        in_qualifier_data: *const c_void,
        io_data_size: *mut u32,
        out_data: *mut c_void,
    ) -> OSStatus;

    fn AudioObjectSetPropertyData(
        in_object_id: AudioObjectID,
        in_address: *const AudioObjectPropertyAddress,
        in_qualifier_data_size: u32,
        in_qualifier_data: *const c_void,
        in_data_size: u32,
        in_data: *const c_void,
    ) -> OSStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
    fn CFStringGetMaximumSizeForEncoding(length: CFIndex, encoding: CFStringEncoding) -> CFIndex;
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: CFIndex,
        encoding: CFStringEncoding,
    ) -> u8;
    fn CFRelease(cf: CFTypeRef);
}

struct CfStringGuard(CFStringRef);

impl Drop for CfStringGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` 由 `AudioObjectGetPropertyData` 按 CoreFoundation Create/Copy 规则返回，持有独立引用计数。
            unsafe {
                CFRelease(self.0);
            }
        }
    }
}

fn prop_addr(
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
    element: AudioObjectPropertyElement,
) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        selector,
        scope,
        element,
    }
}

fn is_property_settable(
    object_id: AudioObjectID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
    element: AudioObjectPropertyElement,
) -> bool {
    let addr = prop_addr(selector, scope, element);
    // SAFETY: `addr` 指向合法栈结构体。
    if unsafe { AudioObjectHasProperty(object_id, &raw const addr) } == 0 {
        return false;
    }
    let mut settable: u8 = 0;
    // SAFETY: `addr` 与 `settable` 均为有效指针。
    let status =
        unsafe { AudioObjectIsPropertySettable(object_id, &raw const addr, &raw mut settable) };
    status == NO_ERR && settable != 0
}

fn get_property_data<T: Copy>(
    object_id: AudioObjectID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
    element: AudioObjectPropertyElement,
    mut value: T,
) -> Result<T, OSStatus> {
    let addr = prop_addr(selector, scope, element);
    let Ok(expected_size) = u32::try_from(size_of::<T>()) else {
        return Err(-1);
    };
    let mut size = expected_size;
    // SAFETY: `value` 大小与 `size` 精确匹配，输出缓冲区对齐且可写。
    let status = unsafe {
        AudioObjectGetPropertyData(
            object_id,
            &raw const addr,
            0,
            ptr::null(),
            &raw mut size,
            (&raw mut value).cast::<c_void>(),
        )
    };
    if status == NO_ERR && size == expected_size {
        Ok(value)
    } else if status == NO_ERR {
        Err(-1)
    } else {
        Err(status)
    }
}

fn set_property_data<T: Copy>(
    object_id: AudioObjectID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
    element: AudioObjectPropertyElement,
    value: T,
) -> Result<(), OSStatus> {
    let addr = prop_addr(selector, scope, element);
    let Ok(size) = u32::try_from(size_of::<T>()) else {
        return Err(-1);
    };
    // SAFETY: `value` 大小与 `size` 精确匹配，输入指针有效。
    let status = unsafe {
        AudioObjectSetPropertyData(
            object_id,
            &raw const addr,
            0,
            ptr::null(),
            size,
            (&raw const value).cast::<c_void>(),
        )
    };
    if status == NO_ERR {
        Ok(())
    } else {
        Err(status)
    }
}

fn get_cf_string_property(
    device_id: AudioDeviceID,
    selector: AudioObjectPropertySelector,
) -> Option<String> {
    let raw_ref = get_property_data::<CFStringRef>(
        device_id,
        selector,
        K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
        K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
        ptr::null(),
    )
    .ok()?;
    if raw_ref.is_null() {
        return None;
    }
    let guard = CfStringGuard(raw_ref);

    // SAFETY: `guard.0` 经空指针检查，为有效 `CFStringRef`。
    let len = unsafe { CFStringGetLength(guard.0) };
    if len < 0 {
        return None;
    }
    // SAFETY: 查询 UTF-8 编码所需最大字节数并加 1 容纳 NUL 终止符。
    let max_size = unsafe { CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) };
    if max_size < 0 {
        return None;
    }
    let buf_len = usize::try_from(max_size.checked_add(1)?).ok()?;
    let mut buf = vec![0_u8; buf_len];
    let buf_cf_len = CFIndex::try_from(buf.len()).ok()?;
    // SAFETY: `buf` 长度与 `buf_cf_len` 一致且可写，写入 NUL 结尾 UTF-8 字符串。
    let ok = unsafe {
        CFStringGetCString(
            guard.0,
            buf.as_mut_ptr().cast::<c_char>(),
            buf_cf_len,
            K_CF_STRING_ENCODING_UTF8,
        )
    };
    if ok == 0 {
        return None;
    }
    let cstr = CStr::from_bytes_until_nul(&buf).ok()?;
    Some(cstr.to_string_lossy().into_owned())
}

fn has_output_streams(device_id: AudioDeviceID) -> bool {
    let addr = prop_addr(
        K_AUDIO_DEVICE_PROPERTY_STREAMS,
        K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
        K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
    );
    let mut size: u32 = 0;
    // SAFETY: 查询输出流列表字节长度。
    let status = unsafe {
        AudioObjectGetPropertyDataSize(device_id, &raw const addr, 0, ptr::null(), &raw mut size)
    };
    status == NO_ERR && size > 0
}

/// 将 `CoreAudio` 返回的原始字节长度向下对齐为 `AudioDeviceID` 元素个数与对应字节容量，
/// 确保传入 `AudioObjectGetPropertyData` 的 `io_size` 绝不超过已分配缓冲区字节长度。
fn aligned_device_buffer_capacity(raw_size: u32) -> Result<(usize, u32), OsAudioError> {
    let elem_size = size_of::<AudioDeviceID>();
    let count = (raw_size as usize) / elem_size;
    let byte_len = count.checked_mul(elem_size).ok_or_else(|| {
        OsAudioError::PlatformCallFailed("CoreAudio 设备缓冲区字节长度溢出".to_owned())
    })?;
    let capacity_bytes = u32::try_from(byte_len).map_err(|_| {
        OsAudioError::PlatformCallFailed("CoreAudio 设备缓冲区字节长度超出 u32 上限".to_owned())
    })?;
    Ok((count, capacity_bytes))
}

fn clamped_actual_device_count(io_size: u32, allocated_len: usize) -> usize {
    let elem_size = size_of::<AudioDeviceID>();
    ((io_size as usize) / elem_size).min(allocated_len)
}

fn enumerate_audio_devices() -> Result<Vec<AudioDeviceID>, OsAudioError> {
    let addr = prop_addr(
        K_AUDIO_HARDWARE_PROPERTY_DEVICES,
        K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
        K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
    );

    // USB 热插拔可能在 `GetPropertyDataSize` 与 `GetPropertyData` 之间新增设备（TOCTOU），
    // 若返回的 `io_size` 写满缓冲区且再次探测字节数更大，则重试一次以避免截断新接入设备。
    for attempt in 0..2 {
        let mut raw_size: u32 = 0;
        // SAFETY: 查询系统音频设备列表所需缓冲区字节长度。
        let status = unsafe {
            AudioObjectGetPropertyDataSize(
                K_AUDIO_OBJECT_SYSTEM_OBJECT,
                &raw const addr,
                0,
                ptr::null(),
                &raw mut raw_size,
            )
        };
        if status != NO_ERR {
            return Err(OsAudioError::PlatformCallFailed(format!(
                "CoreAudio 查询设备数量失败 (OSStatus={status})"
            )));
        }

        let (count, capacity_bytes) = aligned_device_buffer_capacity(raw_size)?;
        if count == 0 {
            return Ok(Vec::new());
        }

        let mut devices = vec![0_u32; count];
        let mut io_size = capacity_bytes;
        // SAFETY: `io_size == count * size_of::<AudioDeviceID>()` 与 `devices` 已分配字节数精确相等，
        // 对齐且可写，不存在因 `raw_size` 非 4 字节对齐导致的越界写风险。
        let status = unsafe {
            AudioObjectGetPropertyData(
                K_AUDIO_OBJECT_SYSTEM_OBJECT,
                &raw const addr,
                0,
                ptr::null(),
                &raw mut io_size,
                devices.as_mut_ptr().cast::<c_void>(),
            )
        };
        if status != NO_ERR {
            return Err(OsAudioError::PlatformCallFailed(format!(
                "CoreAudio 枚举设备失败 (OSStatus={status})"
            )));
        }

        if attempt == 0 && io_size >= capacity_bytes {
            let mut latest_size: u32 = 0;
            // SAFETY: 二次查询列表字节数以检测热插拔扩容。
            let recheck_status = unsafe {
                AudioObjectGetPropertyDataSize(
                    K_AUDIO_OBJECT_SYSTEM_OBJECT,
                    &raw const addr,
                    0,
                    ptr::null(),
                    &raw mut latest_size,
                )
            };
            if recheck_status == NO_ERR && latest_size > capacity_bytes {
                continue;
            }
        }

        let actual_count = clamped_actual_device_count(io_size, devices.len());
        devices.truncate(actual_count);
        return Ok(devices);
    }

    Ok(Vec::new())
}

fn find_mm3a_usb_device() -> Result<(AudioDeviceID, String, String), OsAudioError> {
    for device_id in enumerate_audio_devices()? {
        if !has_output_streams(device_id) {
            continue;
        }
        let transport = get_property_data::<u32>(
            device_id,
            K_AUDIO_DEVICE_PROPERTY_TRANSPORT_TYPE,
            K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
            K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            0,
        )
        .unwrap_or(0);
        let is_usb = transport == K_AUDIO_DEVICE_TRANSPORT_TYPE_USB;
        if !is_usb {
            continue;
        }
        let name = get_cf_string_property(device_id, K_AUDIO_DEVICE_PROPERTY_DEVICE_NAME_CFSTRING)
            .unwrap_or_default();
        let uid = get_cf_string_property(device_id, K_AUDIO_DEVICE_PROPERTY_DEVICE_UID)
            .unwrap_or_default();
        if is_mm3a_usb_audio_device(&name, &uid, is_usb) {
            return Ok((device_id, name, uid));
        }
    }
    Err(OsAudioError::EndpointNotFound)
}

fn resolve_settable_channels(
    device_id: AudioDeviceID,
    selector: AudioObjectPropertySelector,
) -> Vec<AudioObjectPropertyElement> {
    if is_property_settable(device_id, selector, K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT, 0) {
        return vec![0];
    }
    let mut channels = Vec::new();
    for ch in [1_u32, 2_u32] {
        if is_property_settable(
            device_id,
            selector,
            K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
            ch,
        ) {
            channels.push(ch);
        }
    }
    channels
}

fn read_volume_db_range(
    device_id: AudioDeviceID,
    channel: AudioObjectPropertyElement,
) -> Option<(f32, f32)> {
    let range = get_property_data::<AudioValueRange>(
        device_id,
        K_AUDIO_DEVICE_PROPERTY_VOLUME_RANGE_DECIBELS,
        K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
        channel,
        AudioValueRange::default(),
    )
    .ok()?;
    #[allow(clippy::cast_possible_truncation)]
    let min_db = range.minimum as f32;
    #[allow(clippy::cast_possible_truncation)]
    let max_db = range.maximum as f32;
    if min_db.is_finite() && max_db.is_finite() && max_db > min_db {
        Some((min_db, max_db))
    } else {
        None
    }
}

fn all_channels_within_db_tolerance<F>(
    channels: &[AudioObjectPropertyElement],
    target_db: f32,
    max_vol: u8,
    mut read_db: F,
) -> bool
where
    F: FnMut(AudioObjectPropertyElement) -> Option<f32>,
{
    !channels.is_empty()
        && channels.iter().all(|&ch| {
            read_db(ch)
                .is_some_and(|cur_db| should_skip_volume_write_for_max(cur_db, target_db, max_vol))
        })
}

fn all_channels_within_scalar_tolerance<F>(
    channels: &[AudioObjectPropertyElement],
    target_scalar: f32,
    max_vol: u8,
    mut read_scalar: F,
) -> bool
where
    F: FnMut(AudioObjectPropertyElement) -> Option<f32>,
{
    !channels.is_empty()
        && channels.iter().all(|&ch| {
            read_scalar(ch).is_some_and(|cur_scalar| {
                should_skip_scalar_write_for_max(cur_scalar, target_scalar, max_vol)
            })
        })
}

fn all_channels_match_mute<F>(
    channels: &[AudioObjectPropertyElement],
    target_muted: bool,
    mut read_muted: F,
) -> bool
where
    F: FnMut(AudioObjectPropertyElement) -> Option<bool>,
{
    !channels.is_empty()
        && channels
            .iter()
            .all(|&ch| read_muted(ch) == Some(target_muted))
}

fn apply_volume_step(
    device_id: AudioDeviceID,
    step: u8,
    max_vol: u8,
) -> Result<bool, OsAudioError> {
    let raw_target_db = step_to_target_db_for_max(step, max_vol);
    let fallback_min_db = volume_min_db_for_max(max_vol);

    // 优先直接写入 dB（`AppleUSBAudioEngine` 的主通道 `'vold'` 原生可写且与 UAC1 FU2 精确对齐）
    let db_channels = resolve_settable_channels(device_id, K_AUDIO_DEVICE_PROPERTY_VOLUME_DECIBELS);
    if let Some(&primary_ch) = db_channels.first() {
        let (min_db, max_db) = read_volume_db_range(device_id, primary_ch)
            .unwrap_or((fallback_min_db, MASTER_VOL_MAX_DB));
        let target_db = raw_target_db.clamp(min_db, max_db);

        // 多声道（如 L/R 独立通道 `[1, 2]`）必须全部满足容差才跳过写回，避免右声道偏移残留。
        if all_channels_within_db_tolerance(&db_channels, target_db, max_vol, |ch| {
            get_property_data::<f32>(
                device_id,
                K_AUDIO_DEVICE_PROPERTY_VOLUME_DECIBELS,
                K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
                ch,
                0.0,
            )
            .ok()
        }) {
            return Ok(false);
        }

        for ch in db_channels {
            set_property_data(
                device_id,
                K_AUDIO_DEVICE_PROPERTY_VOLUME_DECIBELS,
                K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
                ch,
                target_db,
            )
            .map_err(|status| {
                OsAudioError::PlatformCallFailed(format!(
                    "CoreAudio 设置通道 {ch} 音量 dB 失败 (OSStatus={status})"
                ))
            })?;
        }
        return Ok(true);
    }

    // 回退路径：通过 `'db2v'` 或范围线性映射写入标量 `'volm'`
    let scalar_channels =
        resolve_settable_channels(device_id, K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR);
    let Some(&primary_ch) = scalar_channels.first() else {
        return Ok(false);
    };
    let (min_db, max_db) =
        read_volume_db_range(device_id, primary_ch).unwrap_or((fallback_min_db, MASTER_VOL_MAX_DB));
    let target_db = raw_target_db.clamp(min_db, max_db);

    let target_scalar = get_property_data::<f32>(
        device_id,
        K_AUDIO_DEVICE_PROPERTY_VOLUME_DECIBELS_TO_SCALAR,
        K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
        primary_ch,
        target_db,
    )
    .ok()
    .filter(|v| v.is_finite())
    .map_or_else(
        || db_to_linear_scalar(target_db, min_db, max_db),
        |v| v.clamp(0.0, 1.0),
    );

    if all_channels_within_scalar_tolerance(&scalar_channels, target_scalar, max_vol, |ch| {
        get_property_data::<f32>(
            device_id,
            K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR,
            K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
            ch,
            0.0,
        )
        .ok()
    }) {
        return Ok(false);
    }

    for ch in scalar_channels {
        set_property_data(
            device_id,
            K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR,
            K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
            ch,
            target_scalar,
        )
        .map_err(|status| {
            OsAudioError::PlatformCallFailed(format!(
                "CoreAudio 设置通道 {ch} 标量音量失败 (OSStatus={status})"
            ))
        })?;
    }
    Ok(true)
}

fn apply_mute(device_id: AudioDeviceID, target_muted: bool) -> Result<bool, OsAudioError> {
    let mute_channels = resolve_settable_channels(device_id, K_AUDIO_DEVICE_PROPERTY_MUTE);
    if mute_channels.is_empty() {
        return Ok(false);
    }

    if all_channels_match_mute(&mute_channels, target_muted, |ch| {
        get_property_data::<u32>(
            device_id,
            K_AUDIO_DEVICE_PROPERTY_MUTE,
            K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
            ch,
            0,
        )
        .ok()
        .map(|raw| raw != 0)
    }) {
        return Ok(false);
    }

    let raw_value = u32::from(target_muted);
    for ch in mute_channels {
        set_property_data(
            device_id,
            K_AUDIO_DEVICE_PROPERTY_MUTE,
            K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
            ch,
            raw_value,
        )
        .map_err(|status| {
            OsAudioError::PlatformCallFailed(format!(
                "CoreAudio 设置通道 {ch} 静音状态失败 (OSStatus={status})"
            ))
        })?;
    }
    Ok(true)
}

pub(crate) fn sync_mm3a_usb_audio(
    target: OsAudioSyncTarget,
) -> Result<OsAudioSyncOutcome, OsAudioError> {
    let (device_id, _name, _uid) = find_mm3a_usb_device()?;
    let mut outcome = OsAudioSyncOutcome::default();
    if let Some(step) = target.volume_step {
        outcome.volume_updated = apply_volume_step(device_id, step, target.max_vol)?;
    }
    if let Some(muted) = target.muted {
        outcome.mute_updated = apply_mute(device_id, muted)?;
    }
    Ok(outcome)
}

pub(crate) fn probe_mm3a_usb_audio() -> Result<UsbAudioEndpointProbe, OsAudioError> {
    let (device_id, name, uid) = find_mm3a_usb_device()?;
    let db_channels = resolve_settable_channels(device_id, K_AUDIO_DEVICE_PROPERTY_VOLUME_DECIBELS);
    let scalar_channels =
        resolve_settable_channels(device_id, K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR);
    let mute_channels = resolve_settable_channels(device_id, K_AUDIO_DEVICE_PROPERTY_MUTE);

    let vol_ch = db_channels
        .first()
        .or_else(|| scalar_channels.first())
        .copied()
        .unwrap_or(0);
    let mute_ch = mute_channels.first().copied().unwrap_or(0);

    let volume_db = get_property_data::<f32>(
        device_id,
        K_AUDIO_DEVICE_PROPERTY_VOLUME_DECIBELS,
        K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
        vol_ch,
        0.0,
    )
    .ok();
    let volume_scalar = get_property_data::<f32>(
        device_id,
        K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR,
        K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
        vol_ch,
        0.0,
    )
    .ok();
    let volume_db_range = read_volume_db_range(device_id, vol_ch);
    let muted = get_property_data::<u32>(
        device_id,
        K_AUDIO_DEVICE_PROPERTY_MUTE,
        K_AUDIO_DEVICE_PROPERTY_SCOPE_OUTPUT,
        mute_ch,
        0,
    )
    .ok()
    .map(|v| v != 0);

    Ok(UsbAudioEndpointProbe {
        id: device_id.to_string(),
        name,
        uid,
        volume_db,
        volume_scalar,
        volume_db_range,
        muted,
        volume_db_settable: !db_channels.is_empty(),
        volume_scalar_settable: !scalar_channels.is_empty(),
        mute_settable: !mute_channels.is_empty(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MASTER_VOL_MAX, MASTER_VOL_MAX_FINE};

    #[test]
    fn aligned_device_buffer_truncates_unaligned_size_and_clamps_actual_count() {
        // 非 4 字节对齐的原始大小必须向下对齐，避免 io_size 超出 Vec<u32> 字节容量
        assert_eq!(aligned_device_buffer_capacity(0), Ok((0, 0)));
        assert_eq!(aligned_device_buffer_capacity(3), Ok((0, 0)));
        assert_eq!(aligned_device_buffer_capacity(11), Ok((2, 8)));
        assert_eq!(aligned_device_buffer_capacity(12), Ok((3, 12)));

        // 返回 io_size 超过已分配长度时也必须封顶至 allocated_len
        assert_eq!(clamped_actual_device_count(8, 2), 2);
        assert_eq!(clamped_actual_device_count(16, 2), 2);
        assert_eq!(clamped_actual_device_count(7, 2), 1);
    }

    #[test]
    fn multi_channel_anti_loop_requires_all_channels_to_match() {
        let stereo = [1_u32, 2_u32];

        // 声道 1 命中目标但声道 2 存在左右平衡偏移：不得跳过写回
        assert!(!all_channels_within_db_tolerance(
            &stereo,
            -22.5,
            MASTER_VOL_MAX,
            |ch| if ch == 1 { Some(-22.5) } else { Some(-18.0) },
        ));
        assert!(all_channels_within_db_tolerance(
            &stereo,
            -22.5,
            MASTER_VOL_MAX,
            |_| Some(-22.3),
        ));
        // 任一通道读取失败时不得跳过
        assert!(!all_channels_within_db_tolerance(
            &stereo,
            -25.0,
            MASTER_VOL_MAX_FINE,
            |ch| if ch == 1 { Some(-25.0) } else { None },
        ));

        // 标量域多声道一致性
        assert!(!all_channels_within_scalar_tolerance(
            &stereo,
            0.50,
            MASTER_VOL_MAX,
            |ch| if ch == 1 { Some(0.50) } else { Some(0.40) },
        ));
        assert!(all_channels_within_scalar_tolerance(
            &stereo,
            0.50,
            MASTER_VOL_MAX,
            |_| Some(0.51),
        ));

        // 静音态多声道一致性
        assert!(!all_channels_match_mute(&stereo, true, |ch| Some(ch == 1)));
        assert!(all_channels_match_mute(&stereo, true, |_| Some(true)));
        assert!(!all_channels_match_mute(&[], true, |_| Some(true)));
    }
}
