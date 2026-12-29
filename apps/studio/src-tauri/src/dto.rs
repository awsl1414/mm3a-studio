//! M2 冻结的 20 项新 Tauri IPC 请求与响应 DTO（与 `apps/studio/src/lib/types.ts` 1:1 字段对齐）。
//!
//! 含敏感凭据字段的请求结构体一律手动实现脱敏 `Debug`，严禁在日志或调试输出中暴露明文密码/验证码。

use std::fmt;

use mm3a_community::{CommunityRegion, REDACTED_MARKER};
use mm3a_protocol::{FirmwareTrack, PeqBand, TargetCurveProfile};
use serde::{Deserialize, Serialize};

/// `AutoEQ` 内置 4 组目标参考曲线（对齐 `TargetCurveProfile`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutoEqTargetCurve {
    Hifi,
    Monitor,
    Movie,
    Vocal,
}

impl AutoEqTargetCurve {
    pub const fn into_protocol(self) -> TargetCurveProfile {
        match self {
            Self::Hifi => TargetCurveProfile::Hifi,
            Self::Monitor => TargetCurveProfile::Monitor,
            Self::Movie => TargetCurveProfile::Movie,
            Self::Vocal => TargetCurveProfile::Vocal,
        }
    }
}

/// `solve_autoeq` 请求载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoEqSolveRequest {
    pub measurement_text: String,
    pub target_curve: AutoEqTargetCurve,
    pub max_boost_db: f32,
    #[serde(default)]
    pub sample_rate_hz: Option<u32>,
}

/// `solve_autoeq` 响应载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoEqSolveResult {
    pub bands: Vec<PeqBand>,
    pub recommended_pre_gain_db: f32,
    pub rms_error_before_db: f32,
    pub rms_error_after_db: f32,
    pub point_count: usize,
    pub target_curve: AutoEqTargetCurve,
}

/// `import_apo_text` 响应载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApoImportResult {
    pub bands: Vec<PeqBand>,
    pub raw_preamp_db: Option<f32>,
    pub safe_pre_gain_db: f32,
    pub clamped_positive_preamp: bool,
    pub active_band_count: usize,
}

/// 前端社区区域枚举（`'cn' | 'en' | 'jp' | 'kr'`）。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommunityRegionDto {
    #[default]
    Cn,
    En,
    Jp,
    Kr,
}

impl CommunityRegionDto {
    pub const fn to_community_region(self) -> CommunityRegion {
        match self {
            Self::Cn => CommunityRegion::Cn,
            Self::En | Self::Kr => CommunityRegion::Global,
            Self::Jp => CommunityRegion::Jp,
        }
    }

    pub const fn from_community_region(region: CommunityRegion) -> Self {
        match region {
            CommunityRegion::Cn => Self::Cn,
            CommunityRegion::Global | CommunityRegion::Hmt => Self::En,
            CommunityRegion::Jp => Self::Jp,
        }
    }
}

/// 社区登录方式（`'password' | 'code'`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommunityAuthMode {
    Password,
    Code,
}

/// 社区登录会话只读投影（严禁包含明文密码或 Token）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunitySessionDto {
    pub signed_in: bool,
    pub region: CommunityRegionDto,
    pub account_hint: Option<String>,
    pub nickname: Option<String>,
    pub expires_at_epoch_sec: Option<u64>,
}

impl Default for CommunitySessionDto {
    fn default() -> Self {
        Self {
            signed_in: false,
            region: CommunityRegionDto::Cn,
            account_hint: None,
            nickname: None,
            expires_at_epoch_sec: None,
        }
    }
}

/// `login_community` 请求载荷（手动脱敏 `Debug`，严禁打印 `secret`）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityLoginRequest {
    pub region: CommunityRegionDto,
    pub auth_mode: CommunityAuthMode,
    pub account: String,
    pub secret: String,
}

impl fmt::Debug for CommunityLoginRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommunityLoginRequest")
            .field("region", &self.region)
            .field("auth_mode", &self.auth_mode)
            .field("account", &self.account)
            .field("secret", &REDACTED_MARKER)
            .finish()
    }
}

/// 社区远端 PEQ 调音预设 DTO。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityPresetRemoteDto {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub tag: String,
    pub author: String,
    pub region: CommunityRegionDto,
    pub downloads: u64,
    pub likes: u64,
    pub liked: bool,
    pub verified: bool,
    pub bands: Vec<PeqBand>,
    pub pre_gain_db: f32,
}

/// `toggle_community_like` 响应 DTO。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityLikeResultDto {
    pub liked: bool,
    pub likes: u64,
}

/// `publish_community_preset` 请求 DTO。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishPresetRequest {
    pub title: String,
    pub summary: String,
    pub tag: String,
    pub region: CommunityRegionDto,
    pub bands: Vec<PeqBand>,
    pub pre_gain_db: f32,
}

/// 离线补丁目标档位（`'v2-lite' | 'v2-full' | 'v2-debug'`）。
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatchProfileId {
    #[serde(rename = "v2-lite")]
    V2Lite,
    #[serde(rename = "v2-full")]
    V2Full,
    #[serde(rename = "v2-debug")]
    V2Debug,
}

impl PatchProfileId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V2Lite => "v2-lite",
            Self::V2Full => "v2-full",
            Self::V2Debug => "v2-debug",
        }
    }

    pub const fn v2_profile_id(self) -> u8 {
        match self {
            Self::V2Lite => 1,
            Self::V2Full => 2,
            Self::V2Debug => 3,
        }
    }

    pub const fn into_detected(self) -> DetectedFotProfile {
        match self {
            Self::V2Lite => DetectedFotProfile::V2Lite,
            Self::V2Full => DetectedFotProfile::V2Full,
            Self::V2Debug => DetectedFotProfile::V2Debug,
        }
    }
}

/// BLE `FF15` OTA 刷机/回滚目标档位（含原厂 `stock-1.2.5` 回滚）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OtaTargetProfile {
    #[serde(rename = "v2-lite")]
    V2Lite,
    #[serde(rename = "v2-full")]
    V2Full,
    #[serde(rename = "v2-debug")]
    V2Debug,
    #[serde(rename = "stock-1.2.5")]
    Stock125,
}

impl OtaTargetProfile {
    pub const fn firmware_track(self) -> FirmwareTrack {
        match self {
            Self::Stock125 => FirmwareTrack::Stock125,
            Self::V2Lite => FirmwareTrack::V2Lite,
            Self::V2Full => FirmwareTrack::V2Full,
            Self::V2Debug => FirmwareTrack::V2Debug,
        }
    }
}

/// `.fot` 镜像探测到的固件档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DetectedFotProfile {
    #[serde(rename = "v2-lite")]
    V2Lite,
    #[serde(rename = "v2-full")]
    V2Full,
    #[serde(rename = "v2-debug")]
    V2Debug,
    #[serde(rename = "stock-1.2.5")]
    Stock125,
    #[serde(rename = "unknown")]
    Unknown,
}

/// `build_offline_patch_fot` 请求 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildPatchFotRequest {
    pub profile: PatchProfileId,
    pub baseline_fot_path: String,
    pub xres_silent_pack: bool,
}

/// `inspect_fot_file` 与 `build_offline_patch_fot` 统一校验结果 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchFotInspectDto {
    pub path: String,
    pub file_name: String,
    pub size_bytes: usize,
    pub magic_valid: bool,
    pub boot_tag: String,
    pub rom_product_id: String,
    pub crc_valid: bool,
    pub sha256: String,
    pub detected_profile: DetectedFotProfile,
    pub xres_silent_pack: bool,
    pub valid: bool,
    pub rejection_reason: Option<String>,
}

/// OTA 刷前单项预检结论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaPreflightCheckItemDto {
    pub id: String,
    pub passed: bool,
    pub detail: String,
}

/// `run_ota_preflight` 响应 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaPreflightDto {
    pub ready: bool,
    pub fot_path: String,
    pub ble_connected: bool,
    pub usb_disconnected: bool,
    pub gaia_core_verified: bool,
    pub battery_or_ac_stable: bool,
    pub fot_verified: bool,
    pub checks: Vec<OtaPreflightCheckItemDto>,
    pub blocking_reason: Option<String>,
}

/// `start_ble_ff15_ota` 请求 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartBleOtaRequest {
    pub fot_path: String,
    pub target_profile: OtaTargetProfile,
    /// 前端 5 项安全确认清单，必须长度精确为 5 且全部为 `true`。
    pub safety_checklist: Vec<bool>,
}

/// 免拆机调试台 `ACM8625S` I2C 寄存器快照 DTO（对齐前端 `I2cRegisterSnapshot`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct I2cRegisterSnapshotDto {
    pub bus_address: String,
    pub channel_label: String,
    pub reg_hex: String,
    pub name: String,
    pub value_hex: String,
    pub decoded: String,
}

/// `read_debug_ram_snapshot` 响应 DTO（对齐前端 `DebugRamSnapshotDto`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugRamSnapshotDto {
    pub captured_at: String,
    pub firmware_track: FirmwareTrack,
    pub nvram_page0_hex: String,
    pub v2_cfg_crc8_hex: String,
    pub v2_flags_hex: String,
    pub active_source_code: u8,
    pub bt_state_code: Option<u8>,
    pub bt_codec_code: Option<u8>,
    pub bt_latency_ms: Option<u16>,
    pub bt_link_count: Option<u8>,
    pub sample_rate_hz: Option<u32>,
    pub registers: Vec<I2cRegisterSnapshotDto>,
}
