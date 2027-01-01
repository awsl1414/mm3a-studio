//! 扩展 Tauri IPC 请求与响应 DTO（与 `apps/studio/src/lib/types.ts` 1:1 字段对齐）。
//!
//! 含敏感凭据字段的请求结构体一律手动实现脱敏 `Debug`，严禁在日志或调试输出中暴露明文密码/验证码。

#[cfg(any(desktop, test))]
use std::collections::BTreeMap;
use std::fmt;

use mm3a_ai::{
    AiConfigStatus, AiImportProfilesResult, AiModelDiscoveryResult, FetchAiModelsRequest,
    SaveAiConfigRequest as AiSaveConfigRequest, TestAiConnectionRequest, UpsertAiProfileRequest,
};
use mm3a_community::{CommunityRegion, REDACTED_MARKER};
#[cfg(any(desktop, test))]
use mm3a_protocol::FirmwareTrack;
use mm3a_protocol::{InputSource, LedConfig, PeqBand, SleepConfig, TargetCurveProfile};
use mm3a_storage::{BlobPurpose, KvNamespace, MaintenanceReport};
use serde::{Deserialize, Serialize};

#[cfg(desktop)]
use crate::automation_runtime::{HotkeyBindingDto, SceneRuleDto};
use crate::switch_policy::{SwitchControlId, SwitchPersistenceMode};

/// 运行平台形态因子（驱动桌面双窗/三窗外壳与移动端自适应外壳）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum PlatformFormFactor {
    Desktop,
    Mobile,
}

/// 全 5 端平台能力向量（13 字段单源契约，供桌面与 Android/iOS 移动端按能力裁剪界面）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlatformCapabilities {
    pub os: String,
    pub form_factor: PlatformFormFactor,
    pub is_mobile: bool,
    pub supports_usb_hid: bool,
    pub supports_ble: bool,
    pub supports_tray: bool,
    pub supports_desktop_mascot: bool,
    pub supports_global_shortcuts: bool,
    pub supports_daemon_cli: bool,
    pub supports_native_glass: bool,
    pub supports_ambient_particles: bool,
    pub supports_debug_workbench: bool,
    pub supports_offline_firmware_build: bool,
}

impl PlatformCapabilities {
    /// 按规范化 OS 标识返回全 5 端权威平台能力真值（macOS / Windows / Linux / Android / iOS）。
    pub fn for_os(os: &str) -> Self {
        match os {
            "macos" => Self {
                os: "macos".to_owned(),
                form_factor: PlatformFormFactor::Desktop,
                is_mobile: false,
                supports_usb_hid: true,
                supports_ble: true,
                supports_tray: true,
                supports_desktop_mascot: true,
                supports_global_shortcuts: true,
                supports_daemon_cli: true,
                supports_native_glass: true,
                supports_ambient_particles: true,
                supports_debug_workbench: true,
                supports_offline_firmware_build: true,
            },
            "windows" => Self {
                os: "windows".to_owned(),
                form_factor: PlatformFormFactor::Desktop,
                is_mobile: false,
                supports_usb_hid: true,
                supports_ble: true,
                supports_tray: true,
                supports_desktop_mascot: true,
                supports_global_shortcuts: true,
                supports_daemon_cli: true,
                supports_native_glass: false,
                supports_ambient_particles: true,
                supports_debug_workbench: true,
                supports_offline_firmware_build: true,
            },
            "linux" => Self {
                os: "linux".to_owned(),
                form_factor: PlatformFormFactor::Desktop,
                is_mobile: false,
                supports_usb_hid: true,
                supports_ble: true,
                supports_tray: true,
                supports_desktop_mascot: true,
                supports_global_shortcuts: true,
                supports_daemon_cli: true,
                supports_native_glass: false,
                supports_ambient_particles: true,
                supports_debug_workbench: true,
                supports_offline_firmware_build: true,
            },
            "android" => Self {
                os: "android".to_owned(),
                form_factor: PlatformFormFactor::Mobile,
                is_mobile: true,
                supports_usb_hid: true,
                supports_ble: true,
                supports_tray: false,
                supports_desktop_mascot: false,
                supports_global_shortcuts: false,
                supports_daemon_cli: false,
                supports_native_glass: false,
                supports_ambient_particles: false,
                supports_debug_workbench: false,
                supports_offline_firmware_build: false,
            },
            "ios" => Self {
                os: "ios".to_owned(),
                form_factor: PlatformFormFactor::Mobile,
                is_mobile: true,
                supports_usb_hid: false,
                supports_ble: true,
                supports_tray: false,
                supports_desktop_mascot: false,
                supports_global_shortcuts: false,
                supports_daemon_cli: false,
                supports_native_glass: false,
                supports_ambient_particles: false,
                supports_debug_workbench: false,
                supports_offline_firmware_build: false,
            },
            other => Self {
                os: other.to_owned(),
                form_factor: PlatformFormFactor::Desktop,
                is_mobile: false,
                supports_usb_hid: false,
                supports_ble: false,
                supports_tray: false,
                supports_desktop_mascot: false,
                supports_global_shortcuts: false,
                supports_daemon_cli: false,
                supports_native_glass: false,
                supports_ambient_particles: false,
                supports_debug_workbench: false,
                supports_offline_firmware_build: false,
            },
        }
    }

    pub fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::for_os("macos")
        }
        #[cfg(target_os = "windows")]
        {
            Self::for_os("windows")
        }
        #[cfg(target_os = "linux")]
        {
            Self::for_os("linux")
        }
        #[cfg(target_os = "android")]
        {
            Self::for_os("android")
        }
        #[cfg(target_os = "ios")]
        {
            Self::for_os("ios")
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "windows",
            target_os = "linux",
            target_os = "android",
            target_os = "ios"
        )))]
        {
            Self::for_os(std::env::consts::OS)
        }
    }
}

/// `AutoEQ` 内置 4 组目标参考曲线（对齐 `TargetCurveProfile`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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

/// 单个频响 `(freqHz, splDb)` 采样点 DTO（用于 `AutoEQ` 自定义目标点表与官方频响目录）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FrPointDto {
    pub freq_hz: f64,
    pub spl_db: f64,
}

/// `solve_autoeq` 请求载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AutoEqSolveRequest {
    pub measurement_text: String,
    pub target_curve: AutoEqTargetCurve,
    pub max_boost_db: f32,
    #[serde(default)]
    pub sample_rate_hz: Option<u32>,
    #[serde(default)]
    pub custom_target_points: Option<Vec<FrPointDto>>,
    #[serde(default)]
    pub min_freq_hz: Option<f64>,
    #[serde(default)]
    pub max_freq_hz: Option<f64>,
    /// 目标求解频段数（`1..=18`，未传时按已连设备能力或默认 8 段执行）。
    #[serde(default)]
    pub band_count: Option<usize>,
}

/// `solve_autoeq` 响应载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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

    /// 返回严格白名单限定的官方水月雨社区网页 URL（严禁拼接任意用户输入）。
    pub const fn official_web_url(self) -> &'static str {
        match self {
            Self::Cn => "https://hub.moondroplab.tech/",
            Self::En | Self::Kr => "https://hub.moondroplab.com/",
            Self::Jp => "https://hub.moondrop.co.jp/",
        }
    }
}

/// 社区登录方式（`'password' | 'code'`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum CommunityAuthMode {
    Password,
    Code,
}

/// 社区登录会话只读投影（严禁包含明文密码或 Token）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunitySessionDto {
    pub signed_in: bool,
    pub region: CommunityRegionDto,
    pub account_hint: Option<String>,
    pub nickname: Option<String>,
    pub expires_at_epoch_sec: Option<u64>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub user_uuid: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub avatar_data_url: Option<String>,
    #[serde(default)]
    pub published_count: Option<u32>,
    #[serde(default)]
    pub favorites_count: Option<u32>,
}

impl Default for CommunitySessionDto {
    fn default() -> Self {
        Self {
            signed_in: false,
            region: CommunityRegionDto::Cn,
            account_hint: None,
            nickname: None,
            expires_at_epoch_sec: None,
            username: None,
            user_uuid: None,
            email: None,
            bio: None,
            avatar_url: None,
            avatar_data_url: None,
            published_count: None,
            favorites_count: None,
        }
    }
}

/// `login_community` 请求载荷（手动脱敏 `Debug`，严禁打印 `secret`）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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

/// `community_register` 请求载荷（手动脱敏 `Debug`，严禁打印 `password` 与 `code`）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityRegisterRequest {
    pub region: CommunityRegionDto,
    pub username: String,
    pub email: String,
    pub password: String,
    pub code: String,
}

impl fmt::Debug for CommunityRegisterRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommunityRegisterRequest")
            .field("region", &self.region)
            .field("username", &self.username)
            .field("email", &self.email)
            .field("password", &REDACTED_MARKER)
            .field("code", &REDACTED_MARKER)
            .finish()
    }
}

/// `community_register` 响应 DTO（仅返回脱敏邮箱提示，不回显凭据）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityRegisterResultDto {
    pub region: CommunityRegionDto,
    pub username: String,
    pub email_hint: String,
}

/// 社区远端 PEQ 调音预设 DTO。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub favorites_count: u32,
    #[serde(default)]
    pub favorited: bool,
    #[serde(default)]
    pub comments_count: u32,
    #[serde(default)]
    pub is_featured: bool,
    #[serde(default)]
    pub author_avatar_url: Option<String>,
    #[serde(default)]
    pub author_avatar_data_url: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
}

/// `list_community_presets` 分页响应 DTO（含服务端总数与翻页游标信息）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityPresetPageDto {
    pub items: Vec<CommunityPresetRemoteDto>,
    pub total: u64,
    pub page: u32,
    pub page_size: u32,
    pub has_more: bool,
}

/// `toggle_community_like` 响应 DTO。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityLikeResultDto {
    pub liked: bool,
    pub likes: u64,
}

/// `toggle_community_favorite` 响应 DTO。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityFavoriteResultDto {
    pub favorited: bool,
    pub favorites_count: u32,
}

/// `list_community_comments` / `post_community_comment` 单条社区评论 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityCommentDto {
    pub id: String,
    pub peq_config_id: String,
    pub author: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub content: String,
    pub created_at_ms: i64,
}

/// `list_community_tags` 单条社区标签 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityTagDto {
    pub uuid: String,
    pub title: String,
    #[serde(default)]
    pub tag_type: Option<String>,
}

/// 官方/社区参考曲线目录单条 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReferenceCurveCatalogItemDto {
    pub uuid: String,
    pub name: String,
    pub file: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub source_type: String,
}

/// `fetch_official_fr_catalog` 响应 DTO（包含 MM3A 官方原始频响点表与参考曲线目录）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OfficialFrCatalogDto {
    pub mm3a_original_points: Vec<FrPointDto>,
    pub reference_curves: Vec<ReferenceCurveCatalogItemDto>,
}

/// `publish_community_preset` 请求 DTO。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg(any(desktop, test))]
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
pub enum PatchProfileId {
    #[serde(rename = "v2-lite")]
    V2Lite,
    #[serde(rename = "v2-full")]
    V2Full,
    #[serde(rename = "v2-debug")]
    V2Debug,
}

#[cfg(any(desktop, test))]
impl PatchProfileId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V2Lite => "v2-lite",
            Self::V2Full => "v2-full",
            Self::V2Debug => "v2-debug",
        }
    }
}

/// BLE `FF15` OTA 刷机/回滚目标档位（含原厂 `stock-1.2.5` 回滚）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V2Lite => "v2-lite",
            Self::V2Full => "v2-full",
            Self::V2Debug => "v2-debug",
            Self::Stock125 => "stock-1.2.5",
        }
    }
}

/// `.fot` 镜像探测到的固件档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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

impl DetectedFotProfile {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V2Lite => "v2-lite",
            Self::V2Full => "v2-full",
            Self::V2Debug => "v2-debug",
            Self::Stock125 => "stock-1.2.5",
            Self::Unknown => "unknown",
        }
    }
}

/// `build_offline_patch_fot` 请求 DTO。
#[cfg(any(desktop, test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BuildPatchFotRequest {
    pub profile: PatchProfileId,
    pub baseline_fot_path: String,
    pub xres_silent_pack: bool,
}

/// `inspect_fot_file` 与 `build_offline_patch_fot` 统一校验结果 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OtaPreflightCheckItemDto {
    pub id: String,
    pub passed: bool,
    pub detail: String,
}

/// `run_ota_preflight` 响应 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StartBleOtaRequest {
    pub fot_path: String,
    pub target_profile: OtaTargetProfile,
    /// 前端 5 项安全确认清单，必须长度精确为 5 且全部为 `true`。
    pub safety_checklist: Vec<bool>,
}

/// 双 `ACM8625S` 功放 7-bit I2C 总线地址白名单（右声道主机 `0x58` / 左声道从机 `0x5C`）。
#[cfg(all(any(desktop, test), feature = "dto-schema"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum AcmI2cBusAddress {
    #[serde(rename = "0x58")]
    RightMaster,
    #[serde(rename = "0x5C")]
    LeftSlave,
}

/// 免拆机调试台 `ACM8625S` I2C 寄存器快照 DTO（对齐前端 `I2cRegisterSnapshot`）。
#[cfg(any(desktop, test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct I2cRegisterSnapshotDto {
    #[cfg_attr(feature = "dto-schema", schemars(with = "AcmI2cBusAddress"))]
    pub bus_address: String,
    pub channel_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_hex: Option<String>,
    pub reg_hex: String,
    pub name: String,
    pub value_hex: String,
    pub decoded: String,
}

/// `v2-debug` 5 字节环形诊断日志单条解码事件 DTO（对齐 `mm3a_protocol::DebugRingEvent`）。
#[cfg(any(desktop, test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DebugRingEventDto {
    pub slot: u8,
    pub raw_byte: u8,
    pub raw_hex: String,
    pub category: String,
    pub name: String,
}

/// `read_debug_ram_snapshot` 响应 DTO（对齐前端 `DebugRamSnapshotDto`）。
#[cfg(any(desktop, test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring_log_head: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring_log_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring_log_events: Option<Vec<DebugRingEventDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions_raw_hex: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debug_agent_armed: Option<bool>,
}

/// 策略驱动开关写入载荷（与 `SwitchControlId` 一一对应）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(tag = "switchId", rename_all = "snake_case")]
pub enum SwitchActionPayload {
    LrReverse {
        reversed: bool,
    },
    AutoSleep {
        sleep: SleepConfig,
    },
    LedState {
        led: LedConfig,
    },
    LrBalance {
        #[serde(rename = "balanceDb")]
        balance_db: f32,
    },
    PromptToneMuted {
        muted: bool,
    },
    BtGameMode {
        enabled: bool,
    },
    MonoDownmix {
        enabled: bool,
    },
    OffTimer {
        enabled: bool,
        minutes: u8,
    },
    BootDefaultInput {
        #[serde(rename = "bootDefaultSource")]
        boot_default_source: Option<InputSource>,
    },
    MultipointLabs {
        enabled: bool,
        #[serde(rename = "acknowledgeLabsRisk")]
        acknowledge_labs_risk: bool,
        #[serde(rename = "disableLdacAutomatically")]
        disable_ldac_automatically: bool,
    },
}

impl SwitchActionPayload {
    pub const fn switch_id(&self) -> SwitchControlId {
        match self {
            Self::LrReverse { .. } => SwitchControlId::LrReverse,
            Self::AutoSleep { .. } => SwitchControlId::AutoSleep,
            Self::LedState { .. } => SwitchControlId::LedState,
            Self::LrBalance { .. } => SwitchControlId::LrBalance,
            Self::PromptToneMuted { .. } => SwitchControlId::PromptToneMuted,
            Self::BtGameMode { .. } => SwitchControlId::BtGameMode,
            Self::MonoDownmix { .. } => SwitchControlId::MonoDownmix,
            Self::OffTimer { .. } => SwitchControlId::OffTimer,
            Self::BootDefaultInput { .. } => SwitchControlId::BootDefaultInput,
            Self::MultipointLabs { .. } => SwitchControlId::MultipointLabs,
        }
    }
}

/// `set_switch_with_persistence` 请求载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SwitchPersistenceRequest {
    pub action: SwitchActionPayload,
    #[serde(default)]
    pub persistence: Option<SwitchPersistenceMode>,
}

/// `sync_automation_config` 请求载荷。
#[cfg(desktop)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SyncAutomationConfigRequest {
    pub hotkeys: Vec<HotkeyBindingDto>,
    pub scene_rules: Vec<SceneRuleDto>,
}

/// `evaluate_foreground_app` 请求载荷。
#[cfg(desktop)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EvaluateForegroundAppRequest {
    pub process_name: String,
    #[serde(default)]
    pub audio_output: Option<String>,
}

/// 系统通知分类（与 `NotificationPreferences.categories` 及测试通道严格对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum NotificationCategoryDto {
    DeviceEvents,
    OtaEvents,
    AutomationAndPower,
    CareGreetings,
    TrayHints,
    Test,
}

impl NotificationCategoryDto {
    pub const fn key(self) -> &'static str {
        match self {
            Self::DeviceEvents => "deviceEvents",
            Self::OtaEvents => "otaEvents",
            Self::AutomationAndPower => "automationAndPower",
            Self::CareGreetings => "careGreetings",
            Self::TrayHints => "trayHints",
            Self::Test => "test",
        }
    }
}

/// 操作系统原生通知权限状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum NotificationPermissionDto {
    Granted,
    Denied,
    Prompt,
    Unsupported,
}

/// 系统通知被策略拦截或发送失败的结构化原因码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum NotificationSkipReasonDto {
    DisabledByUser,
    CategoryDisabled,
    PermissionDenied,
    CooldownSuppressed,
    AlreadyShownToday,
    Unsupported,
    PluginError,
}

/// `send_system_notification` 请求载荷。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SendSystemNotificationRequest {
    pub category: NotificationCategoryDto,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub dedupe_key: Option<String>,
    #[serde(default)]
    pub cooldown_ms: Option<u64>,
}

/// `send_system_notification` 响应载荷（绝不静默吞错）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NotificationDispatchResultDto {
    pub sent: bool,
    pub permission: NotificationPermissionDto,
    pub skip_reason: Option<NotificationSkipReasonDto>,
    pub error_message: Option<String>,
}

/// `get_ai_status` 及多模型变更命令返回的脱敏 AI 状态 DTO（与 `mm3a_ai::AiConfigStatus` 同源）。
pub type AiStatusDto = AiConfigStatus;

/// `save_ai_config` 多模型中心全局配置更新请求（与 `mm3a_ai::SaveAiConfigRequest` 同源）。
pub type SaveAiConfigRequest = AiSaveConfigRequest;

/// `upsert_ai_profile` 请求载荷（手动脱敏 `Debug` 归口 `mm3a_ai`）。
pub type UpsertAiProfileRequestDto = UpsertAiProfileRequest;

/// `test_ai_connection` 请求载荷（支持指定配置或未保存草稿测试）。
pub type TestAiConnectionRequestDto = TestAiConnectionRequest;

/// `fetch_ai_provider_models` 请求载荷（支持已存配置或编辑中临时端点）。
pub type FetchAiModelsRequestDto = FetchAiModelsRequest;

/// `fetch_ai_provider_models` 返回 DTO。
pub type AiModelDiscoveryResultDto = AiModelDiscoveryResult;

/// `import_ai_profiles` 返回 DTO。
pub type AiImportProfilesResultDto = AiImportProfilesResult;

/// 跨三窗实时刷新事件 `studio://storage-changed` 的变更域枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StorageChangedDomainDto {
    PeqProfiles,
    CustomTargets,
    RoomMeasurements,
    CommunityFavorites,
    AiConversations,
    KvState,
    AssetBlobs,
    All,
}

/// 跨三窗实时刷新事件 `studio://storage-changed` 载荷。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StorageChangedEventDto {
    pub domain: StorageChangedDomainDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<KvNamespace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<BlobPurpose>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// `storage_get_maintenance_report` 与 `storage_run_maintenance_now` 返回的结构化维护报告 DTO（与 `mm3a_storage::MaintenanceReport` 同源）。
pub type MaintenanceReportDto = MaintenanceReport;

#[cfg(feature = "dto-schema")]
mod schema_export {
    use std::collections::{BTreeMap, BTreeSet};

    use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
    use serde_json::{Value, json};

    use super::{
        ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult, AutoEqTargetCurve,
        CommunityAuthMode, CommunityCommentDto, CommunityFavoriteResultDto, CommunityLikeResultDto,
        CommunityLoginRequest, CommunityPresetPageDto, CommunityPresetRemoteDto,
        CommunityRegionDto, CommunityRegisterRequest, CommunityRegisterResultDto,
        CommunitySessionDto, CommunityTagDto, DetectedFotProfile, FrPointDto,
        NotificationCategoryDto, NotificationDispatchResultDto, NotificationPermissionDto,
        NotificationSkipReasonDto, OfficialFrCatalogDto, OtaPreflightCheckItemDto, OtaPreflightDto,
        OtaTargetProfile, PatchFotInspectDto, PlatformCapabilities, PlatformFormFactor,
        PublishPresetRequest, ReferenceCurveCatalogItemDto, SendSystemNotificationRequest,
        StartBleOtaRequest, StorageChangedDomainDto, StorageChangedEventDto, SwitchActionPayload,
        SwitchPersistenceRequest,
    };

    struct SchemaRegistry {
        ser_gen: SchemaGenerator,
        de_gen: SchemaGenerator,
        exports: BTreeMap<String, Value>,
        de_def_names: BTreeSet<String>,
    }

    impl SchemaRegistry {
        fn new() -> Self {
            Self {
                ser_gen: SchemaSettings::default().for_serialize().into_generator(),
                de_gen: SchemaSettings::default().for_deserialize().into_generator(),
                exports: BTreeMap::new(),
                de_def_names: BTreeSet::new(),
            }
        }

        /// 注册 Rust → TS 输出/状态/事件 DTO（`Contract::Serialize`：所有必然序列化的字段均为必填）。
        fn register_out<T: JsonSchema>(&mut self, ts_name: &str) {
            let subschema = self.ser_gen.subschema_for::<T>();
            if let Ok(val) = serde_json::to_value(subschema) {
                self.exports.insert(ts_name.to_owned(), val);
            }
        }

        /// 注册 TS → Rust 请求/输入 DTO（`Contract::Deserialize`：带 `#[serde(default)]` 或 `Option` 的字段可选）。
        fn register_in<T: JsonSchema>(&mut self, ts_name: &str) {
            let subschema = self.de_gen.subschema_for::<T>();
            if let Ok(val) = serde_json::to_value(subschema) {
                if let Some(def_name) = val
                    .get("$ref")
                    .and_then(Value::as_str)
                    .and_then(|s| s.strip_prefix("#/$defs/"))
                {
                    self.de_def_names.insert(def_name.to_owned());
                }
                self.exports.insert(ts_name.to_owned(), val);
            }
        }

        fn into_json(self) -> Result<String, serde_json::Error> {
            let mut defs: BTreeMap<String, Value> = self
                .ser_gen
                .definitions()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();

            for (k, v) in self.de_gen.definitions() {
                if self.de_def_names.contains(k) || !defs.contains_key(k) {
                    defs.insert(k.clone(), v.clone());
                }
            }

            serde_json::to_string_pretty(&json!({
                "schemaVersion": 1,
                "exports": self.exports,
                "$defs": defs,
            }))
        }
    }

    fn register_protocol_and_core_dtos(reg: &mut SchemaRegistry) {
        reg.register_out::<mm3a_protocol::InputSource>("InputSource");
        reg.register_out::<mm3a_protocol::EqPreset>("EqPreset");
        reg.register_out::<mm3a_protocol::FilterType>("FilterType");
        reg.register_out::<mm3a_protocol::FirmwareTrack>("FirmwareTrack");
        reg.register_out::<mm3a_protocol::DeviceCapabilities>("DeviceCapabilities");
        reg.register_out::<mm3a_protocol::PeqBand>("PeqBand");
        reg.register_out::<mm3a_protocol::LedMode>("LedMode");
        reg.register_out::<mm3a_protocol::LedConfig>("LedConfig");
        reg.register_out::<mm3a_protocol::SleepConfig>("SleepConfig");
        reg.register_out::<mm3a_protocol::BootConfig>("BootConfig");
        reg.register_out::<mm3a_protocol::StereoVuTelemetry>("StereoVuTelemetry");

        reg.register_out::<mm3a_core::StudioTheme>("StudioThemeId");
        reg.register_out::<mm3a_core::StudioLocale>("StudioLocale");
        reg.register_out::<mm3a_core::AmbientVisualEffect>("AmbientVisualEffect");
        reg.register_out::<mm3a_core::AmbientEffectIntensity>("AmbientEffectIntensity");
        reg.register_out::<mm3a_core::ThemeBaseScheme>("ThemeBaseScheme");
        reg.register_out::<mm3a_core::AppearanceMode>("AppearanceMode");
        reg.register_out::<mm3a_core::CustomThemeTokens>("CustomThemeTokens");
        reg.register_out::<mm3a_core::CustomThemeVariants>("CustomThemeVariants");
        reg.register_out::<mm3a_core::CustomThemeDefinition>("CustomThemeDefinition");
        reg.register_out::<mm3a_core::GlassSurfaceMode>("GlassSurfaceMode");
        reg.register_out::<mm3a_core::GlassIntensity>("GlassIntensity");
        reg.register_out::<mm3a_core::NotificationCategoryPreferences>(
            "NotificationCategoryPreferencesDto",
        );
        reg.register_out::<mm3a_core::NotificationPreferences>("NotificationPreferencesDto");
        reg.register_out::<mm3a_core::AppUpdatePreferences>("AppUpdatePreferencesDto");
    }

    fn register_ai_dtos(reg: &mut SchemaRegistry) {
        reg.register_out::<mm3a_ai::AiProviderKind>("AiProviderKind");
        reg.register_out::<mm3a_ai::AiFeatureKind>("AiFeatureKind");
        reg.register_out::<mm3a_ai::AiReplySource>("AiReplySource");
        reg.register_out::<mm3a_ai::AiMascotMood>("AiMascotMood");
        reg.register_out::<mm3a_ai::AiMascotPose>("AiMascotPose");
        reg.register_out::<mm3a_ai::AiMascotInteractionKind>("AiMascotInteractionKind");
        reg.register_out::<mm3a_ai::AiFeatureBindings>("AiFeatureBindingsDto");
        reg.register_out::<mm3a_ai::AiProviderPreset>("AiProviderPresetDto");
        reg.register_out::<mm3a_ai::AiModelProfileSummary>("AiModelProfileSummaryDto");
        reg.register_out::<mm3a_ai::AiSecretStorageBackend>("AiSecretStorageBackend");
        reg.register_out::<mm3a_ai::AiConfigStatus>("AiStatusDto");
        reg.register_in::<mm3a_ai::SaveAiConfigRequest>("SaveAiConfigRequest");
        reg.register_in::<mm3a_ai::UpsertAiProfileRequest>("UpsertAiProfileRequest");
        reg.register_in::<mm3a_ai::AiProfileDraft>("AiProfileDraftDto");
        reg.register_in::<mm3a_ai::TestAiConnectionRequest>("TestAiConnectionRequest");
        reg.register_in::<mm3a_ai::FetchAiModelsRequest>("FetchAiModelsRequest");
        reg.register_out::<mm3a_ai::AiDiscoveredModel>("AiDiscoveredModelDto");
        reg.register_out::<mm3a_ai::AiModelDiscoveryResult>("AiModelDiscoveryResultDto");
        reg.register_out::<mm3a_ai::AiImportProfilesResult>("AiImportProfilesResultDto");
        reg.register_in::<mm3a_ai::AiAcousticContext>("AiAcousticContextDto");
        reg.register_in::<mm3a_ai::AiMascotRequest>("AiMascotRequestDto");
        reg.register_out::<mm3a_ai::AiMascotReply>("AiMascotReplyDto");
        reg.register_out::<mm3a_ai::AiPeqBandProposal>("AiPeqBandProposalDto");
        reg.register_in::<mm3a_ai::AiPeqRequest>("AiPeqRequestDto");
        reg.register_out::<mm3a_ai::AiPeqSuggestion>("AiPeqSuggestionDto");
        reg.register_in::<mm3a_ai::AiDiagnosticRequest>("AiDiagnosticRequestDto");
        reg.register_out::<mm3a_ai::AiDiagnosticAdvice>("AiDiagnosticAdviceDto");
        reg.register_out::<mm3a_ai::AiConnectionTestResult>("AiConnectionTestResultDto");
    }

    fn register_storage_dtos(reg: &mut SchemaRegistry) {
        reg.register_out::<mm3a_storage::PeqProfileKind>("StoragePeqProfileKind");
        reg.register_out::<mm3a_storage::PeqSourceKind>("StoragePeqSourceKind");
        reg.register_out::<mm3a_storage::StoredPeqBand>("StoredPeqBandDto");
        reg.register_out::<mm3a_storage::PeqProfile>("StoragePeqProfileDto");
        reg.register_out::<mm3a_storage::CustomTargetCurve>("StorageCustomTargetCurveDto");
        reg.register_out::<mm3a_storage::MeasurementChannelMode>("StorageMeasurementChannelMode");
        reg.register_out::<mm3a_storage::RoomMeasurement>("StorageRoomMeasurementDto");
        reg.register_out::<mm3a_storage::CommunityFavoriteCacheEntry>(
            "StorageCommunityFavoriteEntryDto",
        );
        reg.register_out::<mm3a_storage::AiScene>("StorageAiScene");
        reg.register_out::<mm3a_storage::AiMessageRole>("StorageAiMessageRole");
        reg.register_out::<mm3a_storage::AiMessageSource>("StorageAiMessageSource");
        reg.register_out::<mm3a_storage::AiConversation>("StorageAiConversationDto");
        reg.register_out::<mm3a_storage::AiMessage>("StorageAiMessageDto");
        reg.register_out::<mm3a_storage::KvNamespace>("StorageKvNamespace");
        reg.register_out::<mm3a_storage::KvEntry>("StorageKvEntryDto");
        reg.register_out::<mm3a_storage::BlobPurpose>("StorageBlobPurpose");
        reg.register_out::<mm3a_storage::AssetBlobMeta>("StorageAssetBlobMetaDto");
        reg.register_out::<mm3a_storage::ImportMode>("StorageImportMode");
        reg.register_out::<mm3a_storage::ImportReport>("StorageImportReportDto");
        reg.register_out::<mm3a_storage::StorageStats>("StorageStatsDto");
        reg.register_out::<mm3a_storage::MaintenanceReport>("MaintenanceReportDto");
    }

    fn register_studio_shared_dtos(reg: &mut SchemaRegistry) {
        reg.register_out::<crate::error::ErrorCode>("ErrorCode");
        reg.register_out::<crate::error::CommandError>("CommandError");
        reg.register_out::<PlatformFormFactor>("PlatformFormFactor");
        reg.register_out::<PlatformCapabilities>("PlatformCapabilities");
        reg.register_out::<AutoEqTargetCurve>("AutoEqTargetCurve");
        reg.register_out::<FrPointDto>("FrPointDto");
        reg.register_in::<AutoEqSolveRequest>("AutoEqSolveRequest");
        reg.register_out::<AutoEqSolveResult>("AutoEqSolveResult");
        reg.register_out::<ApoImportResult>("ApoImportResult");
        reg.register_out::<CommunityRegionDto>("CommunityRegion");
        reg.register_out::<CommunityAuthMode>("CommunityAuthMode");
        reg.register_out::<CommunitySessionDto>("CommunitySessionDto");
        reg.register_in::<CommunityLoginRequest>("CommunityLoginRequest");
        reg.register_in::<CommunityRegisterRequest>("CommunityRegisterRequest");
        reg.register_out::<CommunityRegisterResultDto>("CommunityRegisterResultDto");
        reg.register_out::<CommunityPresetRemoteDto>("CommunityPresetRemoteDto");
        reg.register_out::<CommunityPresetPageDto>("CommunityPresetPageDto");
        reg.register_out::<CommunityLikeResultDto>("CommunityLikeResultDto");
        reg.register_out::<CommunityFavoriteResultDto>("CommunityFavoriteResultDto");
        reg.register_out::<CommunityCommentDto>("CommunityCommentDto");
        reg.register_out::<CommunityTagDto>("CommunityTagDto");
        reg.register_out::<ReferenceCurveCatalogItemDto>("ReferenceCurveCatalogItemDto");
        reg.register_out::<OfficialFrCatalogDto>("OfficialFrCatalogDto");
        reg.register_in::<PublishPresetRequest>("PublishPresetRequest");
        reg.register_out::<OtaTargetProfile>("OtaTargetProfile");
        reg.register_out::<DetectedFotProfile>("DetectedFotProfile");
        reg.register_out::<PatchFotInspectDto>("PatchFotInspectDto");
        reg.register_out::<OtaPreflightCheckItemDto>("OtaPreflightCheckItemDto");
        reg.register_out::<OtaPreflightDto>("OtaPreflightDto");
        reg.register_in::<StartBleOtaRequest>("StartBleOtaRequest");
        reg.register_out::<crate::switch_policy::SwitchPersistenceMode>("SwitchPersistenceMode");
        reg.register_out::<crate::switch_policy::SwitchPersistencePolicy>(
            "SwitchPersistencePolicy",
        );
        reg.register_out::<crate::switch_policy::SwitchControlId>("SwitchControlId");
        reg.register_out::<crate::switch_policy::SwitchPolicyEntry>("SwitchPolicyEntry");
        reg.register_in::<SwitchActionPayload>("SwitchActionPayload");
        reg.register_in::<SwitchPersistenceRequest>("SwitchPersistenceRequest");
        reg.register_out::<NotificationCategoryDto>("NotificationCategory");
        reg.register_out::<NotificationPermissionDto>("NotificationPermission");
        reg.register_out::<NotificationSkipReasonDto>("NotificationSkipReason");
        reg.register_in::<SendSystemNotificationRequest>("SendSystemNotificationRequest");
        reg.register_out::<NotificationDispatchResultDto>("NotificationDispatchResultDto");
        reg.register_out::<StorageChangedDomainDto>("StorageChangedDomain");
        reg.register_out::<StorageChangedEventDto>("StorageChangedEventDto");
        reg.register_out::<crate::snapshot::model::AudioStreamInfoDto>("AudioStreamInfoDto");
        reg.register_out::<crate::snapshot::OtaStatusDto>("OtaStatusDto");
        reg.register_out::<crate::snapshot::model::DiagnosticSummaryDto>("DiagnosticSummaryDto");
        reg.register_out::<crate::snapshot::VisualPreferencesDto>("VisualPreferencesDto");
        reg.register_out::<crate::snapshot::StudioSnapshotDto>("StudioSnapshotDto");
        reg.register_out::<crate::liquid_glass::LiquidGlassCapabilitiesDto>(
            "LiquidGlassCapabilitiesDto",
        );
        reg.register_in::<crate::liquid_glass::LiquidGlassApplyRequest>("LiquidGlassApplyRequest");
        reg.register_out::<crate::updater::AppUpdateProgressStage>("AppUpdateProgressStage");
        reg.register_out::<crate::updater::AppUpdateCheckResult>("AppUpdateCheckResultDto");
        reg.register_out::<crate::updater::AppUpdateProgressEvent>("AppUpdateProgressEventDto");
        reg.register_out::<crate::updater::AppUpdateInstallResult>("AppUpdateInstallResultDto");
        reg.register_out::<crate::power_events::PowerEventKind>("PowerEventKind");
        reg.register_out::<crate::power_events::PowerEventSource>("PowerEventSource");
        reg.register_out::<crate::power_events::PowerLifecycleStatusDto>("PowerLifecycleStatusDto");
    }

    #[cfg(desktop)]
    fn register_studio_desktop_dtos(reg: &mut SchemaRegistry) {
        reg.register_out::<super::PatchProfileId>("PatchProfileId");
        reg.register_in::<super::BuildPatchFotRequest>("BuildPatchFotRequest");
        reg.register_out::<super::I2cRegisterSnapshotDto>("I2cRegisterSnapshot");
        reg.register_out::<super::DebugRingEventDto>("DebugRingEventDto");
        reg.register_out::<super::DebugRamSnapshotDto>("DebugRamSnapshotDto");
        reg.register_in::<super::SyncAutomationConfigRequest>("SyncAutomationConfigRequest");
        reg.register_in::<super::EvaluateForegroundAppRequest>("EvaluateForegroundAppRequest");
        reg.register_out::<crate::linux_udev::LinuxUsbPermissionState>("LinuxUsbPermissionState");
        reg.register_out::<crate::linux_udev::LinuxUsbPermissionStatusDto>(
            "LinuxUsbPermissionStatusDto",
        );
        reg.register_out::<crate::linux_udev::LinuxUsbAuthResultDto>("LinuxUsbAuthResultDto");
        reg.register_out::<crate::mascot::MascotDockEdge>("MascotDockEdge");
        reg.register_out::<crate::mascot::MascotLogicalRectDto>("MascotLogicalRectDto");
        reg.register_in::<crate::mascot::MascotSpawnAnchorDto>("MascotSpawnAnchorDto");
        reg.register_out::<crate::mascot::MascotHitRectDto>("MascotHitRectDto");
        reg.register_out::<crate::mascot::WindowAnchorRectDto>("WindowAnchorRectDto");
        reg.register_out::<crate::mascot::PopoverDockPoseDto>("PopoverDockPoseDto");
        reg.register_out::<crate::mascot::MascotAnchorReason>("MascotAnchorReason");
        reg.register_out::<crate::mascot::MascotAnchorEventDto>("MascotAnchorEventDto");
        reg.register_out::<crate::mascot::MascotCommandEventDto>("MascotCommandEventDto");
        reg.register_out::<crate::mascot::MascotDesktopStateDto>("MascotDesktopStateDto");
        reg.register_out::<crate::automation_runtime::HotkeyAction>("HotkeyActionKey");
        reg.register_out::<crate::automation_runtime::HotkeyBindingDto>("HotkeyBinding");
        reg.register_in::<crate::automation_runtime::SceneRuleDto>("AppSceneRule");
        reg.register_out::<crate::automation_runtime::ShortcutBackendMode>("ShortcutBackendMode");
        reg.register_out::<crate::automation_runtime::ForegroundMonitorMode>(
            "ForegroundMonitorMode",
        );
        reg.register_out::<crate::automation_runtime::HotkeyCliMappingDto>("HotkeyCliMappingDto");
        reg.register_out::<crate::automation_runtime::AutomationRuntimeStatusDto>(
            "AutomationRuntimeStatusDto",
        );
        reg.register_out::<crate::automation_runtime::AutomationStateDto>("AutomationStateDto");
    }

    pub fn export_json() -> Result<String, serde_json::Error> {
        let mut reg = SchemaRegistry::new();
        register_protocol_and_core_dtos(&mut reg);
        register_ai_dtos(&mut reg);
        register_storage_dtos(&mut reg);
        register_studio_shared_dtos(&mut reg);
        #[cfg(desktop)]
        register_studio_desktop_dtos(&mut reg);
        reg.into_json()
    }
}

/// 导出全量前端共享 Tauri IPC DTO 的确定性 JSON Schema（供 `scripts/generate_studio_types.mjs` 消费）。
#[cfg(feature = "dto-schema")]
pub fn export_studio_dto_schema_json() -> Result<String, serde_json::Error> {
    schema_export::export_json()
}
