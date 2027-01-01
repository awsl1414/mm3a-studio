//! 隔离的跨平台操作系统 USB 音频端点音量与静音同步层（仅限 `MOONDROP MM3A` USB 输出端点）。
//!
//! 全部原生音频 API FFI（macOS `CoreAudio` / Windows `WASAPI`）严格收敛于本 crate，
//! 使主工作区继续保持 `unsafe_code = "forbid"`；Linux 侧基于纯安全命令行（`wpctl` / `pactl` / `amixer`）实现。

#[cfg(target_os = "linux")]
mod linux;
pub mod linux_parse;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use std::fmt;

/// 原厂与旧版 `v2.0`/`v2.1` 硬件主音量档位上限（`0..=16`，对应 UAC1 FU2 `-45.0..=0.0 dB`）。
pub const MASTER_VOL_MAX: u8 = 16;
/// `v2.2+` 精细硬件主音量档位上限（`0..=100`，`0.50 dB/步`，对应 UAC1 FU2 `-50.0..=0.0 dB`）。
pub const MASTER_VOL_MAX_FINE: u8 = 100;
/// 旧版 16 档 UAC1 FU2 最小音量（dB）。
pub const MASTER_VOL_MIN_DB: f32 = -45.0;
/// `v2.2+` 100 档精细 UAC1 FU2 最小音量（dB）。
pub const MASTER_VOL_MIN_DB_FINE: f32 = -50.0;
/// UAC1 FU2 最大音量（dB）。
pub const MASTER_VOL_MAX_DB: f32 = 0.0;
/// 旧版 16 档单档硬件音量步进（`45.0 / 16 = 2.8125 dB`）。
pub const MASTER_VOL_STEP_DB: f32 = 2.8125;
/// `v2.2+` 100 档单档硬件音量步进（`50.0 / 100 = 0.50 dB`）。
pub const MASTER_VOL_STEP_DB_FINE: f32 = 0.5;
/// 旧版 16 档防回环音量写跳过阈值（dB）：偏差不超过 `±0.6 dB` 时跳过写回。
pub const VOLUME_DB_TOLERANCE: f32 = 0.6;
/// `v2.2+` 100 档防回环音量写跳过阈值（dB）：单步仅 `0.50 dB`，偏差不超过 `±0.22 dB` 时才跳过写回。
pub const VOLUME_DB_TOLERANCE_FINE: f32 = 0.22;
/// 旧版 16 档防回环归一化标量写跳过阈值（`0.0..=1.0`）：偏差不超过 `±0.02` 时跳过写回。
pub const VOLUME_SCALAR_TOLERANCE: f32 = 0.02;
/// `v2.2+` 100 档防回环归一化标量写跳过阈值（`0.0..=1.0`）：单步仅 `0.01`，偏差不超过 `±0.004` 时才跳过写回。
pub const VOLUME_SCALAR_TOLERANCE_FINE: f32 = 0.004;

/// 同步至操作系统 USB 音频端点的目标状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OsAudioSyncTarget {
    /// 目标硬件音量档位（`0..=max_vol`）；为 `None` 时不修改系统音量。
    pub volume_step: Option<u8>,
    /// 硬件主音量档位上限（`100` 表示 v2.2 精细 `-50.0..=0.0 dB`；`16` 表示旧版 `-45.0..=0.0 dB`）。
    pub max_vol: u8,
    /// 目标静音状态；为 `None` 时不修改系统静音。
    pub muted: Option<bool>,
}

/// 一次系统音频同步执行的实际写入结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OsAudioSyncOutcome {
    /// 是否实际写入了系统音量（因防回环命中容差或未请求写入时为 `false`）。
    pub volume_updated: bool,
    /// 是否实际写入了系统静音（因当前状态已一致或未请求写入时为 `false`）。
    pub mute_updated: bool,
}

/// 只读诊断探针返回的 USB 音频端点状态快照。
#[derive(Debug, Clone, PartialEq)]
pub struct UsbAudioEndpointProbe {
    pub id: String,
    pub name: String,
    pub uid: String,
    pub volume_db: Option<f32>,
    pub volume_scalar: Option<f32>,
    pub volume_db_range: Option<(f32, f32)>,
    pub muted: Option<bool>,
    pub volume_db_settable: bool,
    pub volume_scalar_settable: bool,
    pub mute_settable: bool,
}

/// 操作系统音频端点同步与探测错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsAudioError {
    /// 未找到处于活动状态的 `MOONDROP MM3A` USB 输出端点。
    EndpointNotFound,
    /// 当前目标平台不执行桌面 OS 音频同步（如 Android / iOS）。
    UnsupportedPlatform,
    /// 平台原生音频 API 或系统工具调用失败。
    PlatformCallFailed(String),
}

impl fmt::Display for OsAudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EndpointNotFound => write!(f, "未找到活动的 MOONDROP MM3A USB 音频输出端点"),
            Self::UnsupportedPlatform => write!(f, "当前平台不支持系统 USB 音频端点同步"),
            Self::PlatformCallFailed(msg) => write!(f, "系统音频端点操作失败：{msg}"),
        }
    }
}

impl std::error::Error for OsAudioError {}

/// 规范化硬件主音量档位上限（防御性回退 `0 -> 16`）。
pub const fn effective_max_vol(max_vol: u8) -> u8 {
    if max_vol == 0 {
        MASTER_VOL_MAX
    } else {
        max_vol
    }
}

/// 返回指定硬件音量上限对应的 UAC1 FU2 最小分贝值（`>= 100` 为 `-50.0 dB`，其余为 `-45.0 dB`）。
pub const fn volume_min_db_for_max(max_vol: u8) -> f32 {
    if max_vol >= MASTER_VOL_MAX_FINE {
        MASTER_VOL_MIN_DB_FINE
    } else {
        MASTER_VOL_MIN_DB
    }
}

/// 返回指定硬件音量上限对应的 dB 域防回环写跳过容差。
pub const fn volume_db_tolerance_for_max(max_vol: u8) -> f32 {
    if max_vol >= MASTER_VOL_MAX_FINE {
        VOLUME_DB_TOLERANCE_FINE
    } else {
        VOLUME_DB_TOLERANCE
    }
}

/// 返回指定硬件音量上限对应的标量域防回环写跳过容差。
pub const fn volume_scalar_tolerance_for_max(max_vol: u8) -> f32 {
    if max_vol >= MASTER_VOL_MAX_FINE {
        VOLUME_SCALAR_TOLERANCE_FINE
    } else {
        VOLUME_SCALAR_TOLERANCE
    }
}

/// 按真实硬件音量档位上限将 `step` 映射为精确 UAC1 FU2 目标分贝值：
/// - `max_vol >= 100`：`-50.0..=0.0 dB`（`0.50 dB/步`）；
/// - `max_vol == 16`：`-45.0..=0.0 dB`（`2.8125 dB/步`）。
pub fn step_to_target_db_for_max(step: u8, max_vol: u8) -> f32 {
    let eff_max = effective_max_vol(max_vol);
    let min_db = volume_min_db_for_max(eff_max);
    let clamped = step.min(eff_max);
    min_db + (f32::from(clamped) / f32::from(eff_max)) * (MASTER_VOL_MAX_DB - min_db)
}

/// 将旧版 16 档 MM3A 硬件音量档位（`0..=16`）映射为精确 UAC1 FU2 目标分贝值（`-45.0..=0.0 dB`）。
pub fn step_to_target_db(step: u8) -> f32 {
    step_to_target_db_for_max(step, MASTER_VOL_MAX)
}

/// 在给定 `[min_db, max_db]` 范围内将分贝值线性归一化为 `0.0..=1.0` 标量。
pub fn db_to_linear_scalar(db: f32, min_db: f32, max_db: f32) -> f32 {
    if !db.is_finite() || !min_db.is_finite() || !max_db.is_finite() || max_db <= min_db {
        return 0.0;
    }
    ((db.clamp(min_db, max_db) - min_db) / (max_db - min_db)).clamp(0.0, 1.0)
}

/// 动态防回环判定（dB 域）：`100` 档精细模式使用 `±0.22 dB`，旧版 `16` 档使用 `±0.6 dB`。
pub fn should_skip_volume_write_for_max(current_db: f32, target_db: f32, max_vol: u8) -> bool {
    current_db.is_finite()
        && target_db.is_finite()
        && (current_db - target_db).abs() <= volume_db_tolerance_for_max(max_vol)
}

/// 防回环判定（dB 域，旧版 16 档默认容差 `±0.6 dB`）。
pub fn should_skip_volume_write(current_db: f32, target_db: f32) -> bool {
    should_skip_volume_write_for_max(current_db, target_db, MASTER_VOL_MAX)
}

/// 动态防回环判定（标量域）：`100` 档精细模式使用 `±0.004`，旧版 `16` 档使用 `±0.02`。
pub fn should_skip_scalar_write_for_max(
    current_scalar: f32,
    target_scalar: f32,
    max_vol: u8,
) -> bool {
    current_scalar.is_finite()
        && target_scalar.is_finite()
        && (current_scalar - target_scalar).abs() <= volume_scalar_tolerance_for_max(max_vol)
}

/// 防回环判定（标量域，旧版 16 档默认容差 `±0.02`）。
pub fn should_skip_scalar_write(current_scalar: f32, target_scalar: f32) -> bool {
    should_skip_scalar_write_for_max(current_scalar, target_scalar, MASTER_VOL_MAX)
}

/// 严格判定给定音频输出端点是否为 `MOONDROP MM3A` 的 USB 输出设备。
///
/// 必须同时满足：
/// 1. `is_usb == true`（排除蓝牙、HDMI、内置扬声器与耳机）；
/// 2. 名称与 UID/ID 均不含蓝牙总线特征（`bluetooth` / `bthenum` / `bthhf` / `bluez`）；
/// 3. 名称或 UID/ID 命中 `MOONDROP MM3A`（忽略大小写）或 USB VID/PID `35D8:012E`。
pub fn is_mm3a_usb_audio_device(name: &str, uid_or_id: &str, is_usb: bool) -> bool {
    if !is_usb {
        return false;
    }
    let name_lower = name.to_ascii_lowercase();
    let uid_lower = uid_or_id.to_ascii_lowercase();

    for bt_marker in ["bluetooth", "bthenum", "bthhf", "bluez"] {
        if name_lower.contains(bt_marker) || uid_lower.contains(bt_marker) {
            return false;
        }
    }

    let combined = format!("{name_lower} {uid_lower}");
    let has_brand_and_model = combined.contains("moondrop mm3a")
        || (combined.contains("moondrop") && combined.contains("mm3a"));
    let has_usb_vid_pid = combined.contains("35d8") && combined.contains("012e");

    has_brand_and_model || has_usb_vid_pid
}

/// 依据 Windows `PKEY_Device_EnumeratorName`、`PKEY_Device_InstanceId` 与端点 ID 严格判定是否为 USB 音频端点。
pub fn classify_windows_usb_audio(
    enumerator_name: &str,
    instance_id: &str,
    endpoint_id: &str,
) -> bool {
    let enumerator_lower = enumerator_name.to_ascii_lowercase();
    let instance_lower = instance_id.to_ascii_lowercase();
    let endpoint_lower = endpoint_id.to_ascii_lowercase();

    for bt_marker in ["bthenum", "bthhf", "bluetooth"] {
        if enumerator_lower.contains(bt_marker)
            || instance_lower.contains(bt_marker)
            || endpoint_lower.contains(bt_marker)
        {
            return false;
        }
    }

    enumerator_lower == "usb"
        || enumerator_lower.starts_with("usb")
        || instance_lower.contains("usb\\")
        || instance_lower.contains("vid_35d8")
        || endpoint_lower.contains("vid_35d8")
}

/// 将目标音量档位和/或静音状态同步至当前系统的 `MOONDROP MM3A` USB 音频输出端点。
pub fn sync_mm3a_usb_audio(target: OsAudioSyncTarget) -> Result<OsAudioSyncOutcome, OsAudioError> {
    if target.volume_step.is_none() && target.muted.is_none() {
        return Ok(OsAudioSyncOutcome::default());
    }

    #[cfg(target_os = "macos")]
    {
        macos::sync_mm3a_usb_audio(target)
    }
    #[cfg(target_os = "windows")]
    {
        windows::sync_mm3a_usb_audio(target)
    }
    #[cfg(target_os = "linux")]
    {
        linux::sync_mm3a_usb_audio(target)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = target;
        Err(OsAudioError::UnsupportedPlatform)
    }
}

/// 只读探测当前系统的 `MOONDROP MM3A` USB 音频输出端点与可写属性（绝不修改任何音量或静音状态）。
pub fn probe_mm3a_usb_audio() -> Result<UsbAudioEndpointProbe, OsAudioError> {
    #[cfg(target_os = "macos")]
    {
        macos::probe_mm3a_usb_audio()
    }
    #[cfg(target_os = "windows")]
    {
        windows::probe_mm3a_usb_audio()
    }
    #[cfg(target_os = "linux")]
    {
        linux::probe_mm3a_usb_audio()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Err(OsAudioError::UnsupportedPlatform)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_matcher_accepts_only_mm3a_usb_endpoints() {
        assert!(is_mm3a_usb_audio_device(
            "MOONDROP MM3A",
            "AppleUSBAudioEngine:BAB:MOONDROP MM3A:20170726905926:1",
            true
        ));
        assert!(is_mm3a_usb_audio_device(
            "扬声器 (MOONDROP MM3A)",
            "USB\\VID_35D8&PID_012E\\20170726905926",
            true
        ));
        assert!(is_mm3a_usb_audio_device(
            "USB Audio Device",
            "USB\\VID_35D8&PID_012E&MI_00",
            true
        ));
        assert!(is_mm3a_usb_audio_device(
            "MOONDROP MM3A Analog Stereo",
            "alsa_output.usb-BAB_MOONDROP_MM3A_20170726905926-00.analog-stereo",
            true
        ));

        // 蓝牙同名设备必须严格拒绝
        assert!(!is_mm3a_usb_audio_device(
            "MOONDROP MM3A",
            "41-42-3B-5D-4A-91:output",
            false
        ));
        assert!(!is_mm3a_usb_audio_device(
            "MOONDROP MM3A",
            "bluez_output.41_42_3B_5D_4A_91.1",
            true
        ));
        assert!(!is_mm3a_usb_audio_device(
            "MOONDROP MM3A Stereo",
            "BTHENUM\\{0000110B-0000-1000-8000-00805F9B34FB}",
            true
        ));

        // 非 MM3A 系统扬声器/耳机/其他 USB 声卡必须拒绝
        assert!(!is_mm3a_usb_audio_device(
            "Mac mini扬声器",
            "BuiltInSpeakerDevice",
            false
        ));
        assert!(!is_mm3a_usb_audio_device(
            "AirPods Pro",
            "AA-BB-CC-DD-EE-FF:output",
            false
        ));
        assert!(!is_mm3a_usb_audio_device(
            "Focusrite Scarlett 2i2 USB",
            "AppleUSBAudioEngine:Focusrite:Scarlett 2i2",
            true
        ));
    }

    #[test]
    fn windows_usb_classifier_distinguishes_usb_from_bluetooth() {
        assert!(classify_windows_usb_audio(
            "USB",
            "SWD\\MMDEVAPI\\{0.0.0.00000000}.{1234}",
            "{0.0.0.00000000}.{1234}"
        ));
        assert!(classify_windows_usb_audio(
            "SWD",
            "USB\\VID_35D8&PID_012E\\20170726905926",
            "{0.0.0.00000000}.{1234}"
        ));
        assert!(!classify_windows_usb_audio(
            "BTHENUM",
            "BTHENUM\\DEV_41423B5D4A91",
            "{0.0.0.00000000}.{5678}"
        ));
        assert!(!classify_windows_usb_audio(
            "HDAUDIO",
            "HDAUDIO\\FUNC_01&VEN_10EC",
            "{0.0.0.00000000}.{9999}"
        ));
    }

    #[test]
    fn step_to_target_db_matches_uac1_fu2_grid_and_clamps() {
        assert!((step_to_target_db(0) - (-45.0)).abs() < 1e-5);
        assert!((step_to_target_db(1) - (-42.1875)).abs() < 1e-5);
        assert!((step_to_target_db(8) - (-22.5)).abs() < 1e-5);
        assert!((step_to_target_db(15) - (-2.8125)).abs() < 1e-5);
        assert!((step_to_target_db(16) - 0.0).abs() < 1e-5);
        assert!((step_to_target_db(99) - 0.0).abs() < 1e-5);

        // v2.2 100 档精细音量：-50.0..=0.0 dB，每步精确 0.50 dB
        assert!((step_to_target_db_for_max(0, MASTER_VOL_MAX_FINE) - (-50.0)).abs() < 1e-5);
        assert!((step_to_target_db_for_max(1, MASTER_VOL_MAX_FINE) - (-49.5)).abs() < 1e-5);
        assert!((step_to_target_db_for_max(50, MASTER_VOL_MAX_FINE) - (-25.0)).abs() < 1e-5);
        assert!((step_to_target_db_for_max(75, MASTER_VOL_MAX_FINE) - (-12.5)).abs() < 1e-5);
        assert!((step_to_target_db_for_max(99, MASTER_VOL_MAX_FINE) - (-0.5)).abs() < 1e-5);
        assert!((step_to_target_db_for_max(100, MASTER_VOL_MAX_FINE) - 0.0).abs() < 1e-5);
        assert!((step_to_target_db_for_max(150, MASTER_VOL_MAX_FINE) - 0.0).abs() < 1e-5);
        // max_vol == 0 防御性回退至旧版 16 档
        assert!((step_to_target_db_for_max(8, 0) - (-22.5)).abs() < 1e-5);
    }

    #[test]
    fn anti_loop_tolerance_skips_within_threshold_and_writes_outside() {
        assert!(should_skip_volume_write(-22.5, -22.5));
        assert!(should_skip_volume_write(-22.0, -22.5));
        assert!(should_skip_volume_write(-23.09, -22.5));
        assert!(!should_skip_volume_write(-23.2, -22.5));
        assert!(!should_skip_volume_write(-19.6875, -22.5));
        assert!(!should_skip_volume_write(f32::NAN, -22.5));

        assert!(should_skip_scalar_write(0.50, 0.51));
        assert!(should_skip_scalar_write(0.50, 0.481));
        assert!(!should_skip_scalar_write(0.50, 0.53));
        assert!(!should_skip_scalar_write(f32::INFINITY, 0.50));

        // 100 档精细模式下单步为 0.50 dB / 0.01 标量：相邻 1% 步进绝不可被防回环容差误吞
        assert!(should_skip_volume_write_for_max(
            -25.0,
            -25.2,
            MASTER_VOL_MAX_FINE
        ));
        assert!(!should_skip_volume_write_for_max(
            -25.0,
            -24.5,
            MASTER_VOL_MAX_FINE
        ));
        assert!(!should_skip_volume_write_for_max(
            -25.0,
            -25.5,
            MASTER_VOL_MAX_FINE
        ));
        assert!(should_skip_scalar_write_for_max(
            0.50,
            0.503,
            MASTER_VOL_MAX_FINE
        ));
        assert!(!should_skip_scalar_write_for_max(
            0.50,
            0.51,
            MASTER_VOL_MAX_FINE
        ));
        assert!(!should_skip_scalar_write_for_max(
            0.50,
            0.49,
            MASTER_VOL_MAX_FINE
        ));
    }

    #[test]
    fn db_to_linear_scalar_clamps_and_guards_degenerate_ranges() {
        assert!((db_to_linear_scalar(-45.0, -45.0, 0.0) - 0.0).abs() < 1e-5);
        assert!((db_to_linear_scalar(-22.5, -45.0, 0.0) - 0.5).abs() < 1e-5);
        assert!((db_to_linear_scalar(0.0, -45.0, 0.0) - 1.0).abs() < 1e-5);
        assert!((db_to_linear_scalar(-90.0, -45.0, 0.0) - 0.0).abs() < 1e-5);
        assert!((db_to_linear_scalar(6.0, -45.0, 0.0) - 1.0).abs() < 1e-5);
        assert!((db_to_linear_scalar(-10.0, 0.0, 0.0) - 0.0).abs() < 1e-5);
    }
}
