//! AI 基座请求与只读建议响应强类型模型。
//!
//! 所有输入上下文均为只读脱敏摘要，所有输出均为只读建议载荷，绝不包含任何硬件写入指令。
//! 携带可选 API Key 的管理请求类型均手写脱敏 `Debug`，严禁在日志流中泄漏明文密钥。

use std::fmt;

use mm3a_protocol::constants::{
    MASTER_VOL_MAX_FINE, MASTER_VOL_MAX_LEGACY, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX,
};
use mm3a_protocol::{FilterType, PeqBand};
use serde::{Deserialize, Serialize};

use crate::config::{
    AiConfigStatus, AiFeatureBindings, AiProviderKind, DEFAULT_AI_TIMEOUT_MS, REDACTED_API_KEY,
};

/// AI 回复生成来源标识（前端据此区分实时模型输出与本地确定性规则回退）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AiReplySource {
    RemoteLlm,
    LocalRuleFallback,
}

/// 桌宠情绪白名单枚举。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AiMascotMood {
    #[default]
    Calm,
    Happy,
    Focused,
    Curious,
    Sleepy,
    Playful,
}

impl AiMascotMood {
    /// 将模型输出的自由文本宽松归一化到情绪白名单，非法值安全回退为 `Calm`。
    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "happy" | "cheerful" | "joy" | "excited" | "warm" => Self::Happy,
            "focused" | "serious" | "monitor" | "analytic" | "listening" => Self::Focused,
            "curious" | "thinking" | "wonder" => Self::Curious,
            "sleepy" | "tired" | "night" | "cozy" | "quiet" => Self::Sleepy,
            "playful" | "wink" | "shy" | "teasing" => Self::Playful,
            _ => Self::Calm,
        }
    }
}

/// 桌宠推荐动作姿态白名单枚举。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AiMascotPose {
    #[default]
    Idle,
    Wave,
    Listen,
    Nod,
    Sleep,
    Sparkle,
    Note,
}

impl AiMascotPose {
    /// 将模型输出的自由文本宽松归一化到姿态白名单，非法值安全回退为 `Idle`。
    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "wave" | "greet" | "greeting" | "hello" => Self::Wave,
            "listen" | "listening" | "headphone" | "ears" => Self::Listen,
            "nod" | "agree" | "happy" | "pat" => Self::Nod,
            "sleep" | "sleepy" | "rest" | "nap" => Self::Sleep,
            "sparkle" | "star" | "shine" | "cheer" => Self::Sparkle,
            "note" | "music" | "sing" | "rhythm" => Self::Note,
            _ => Self::Idle,
        }
    }
}

/// 桌宠互动触发类型。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AiMascotInteractionKind {
    #[default]
    Greeting,
    Pat,
    Chat,
    StateChange,
}

/// 传入 AI 的只读设备与声学上下文摘要（不含序列号、凭据或底层地址）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiAcousticContext {
    pub connected: bool,
    pub input_source: String,
    pub master_volume: u8,
    /// 设备真实主音量档位上限（`16` 为原厂/旧版，`100` 为 `v2.2+` 精细主音量；缺省按 `master_volume` 推导保底）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_volume_max: Option<u8>,
    pub muted: bool,
    pub eq_preset: String,
    pub firmware_track: String,
    pub locale: String,
    pub local_hour: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_peq_summary: Option<String>,
    /// 设备真实硬件 PEQ 频段上限（`8..=18`，缺省按 8 段处理）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_peq_bands: Option<u8>,
}

impl Default for AiAcousticContext {
    fn default() -> Self {
        Self {
            connected: false,
            input_source: "Usb".to_owned(),
            master_volume: 10,
            master_volume_max: None,
            muted: false,
            eq_preset: "Monitor".to_owned(),
            firmware_track: "V2Full".to_owned(),
            locale: "zh-CN".to_owned(),
            local_hour: 12,
            current_peq_summary: None,
            max_peq_bands: None,
        }
    }
}

impl AiAcousticContext {
    pub fn is_english(&self) -> bool {
        self.locale.trim().to_ascii_lowercase().starts_with("en")
    }

    /// 返回经硬件边界钳位（`8..=18`）后的有效 PEQ 频段上限。
    pub fn resolved_max_peq_bands(&self) -> usize {
        self.max_peq_bands
            .map_or(PEQ_BAND_COUNT, usize::from)
            .clamp(PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX)
    }

    /// 返回经硬件边界钳位（`1..=100`）后的有效主音量档位上限。
    ///
    /// 缺省时默认按传统 `16` 档解析；若 `master_volume > 16` 且未传上限，则自动按 `100` 档精细刻度解释，
    /// 避免在混合版本上下文下误将 100 档音量视作超过 100%。
    pub fn resolved_master_volume_max(&self) -> u8 {
        let fallback = if self.master_volume > MASTER_VOL_MAX_LEGACY {
            MASTER_VOL_MAX_FINE
        } else {
            MASTER_VOL_MAX_LEGACY
        };
        self.master_volume_max
            .filter(|&v| v > 0)
            .unwrap_or(fallback)
            .clamp(1, MASTER_VOL_MAX_FINE)
    }

    /// 返回归一化后的主音量比例（`0.0..=1.0`），与底层是 16 档还是 100 档解耦。
    pub fn master_volume_ratio(&self) -> f32 {
        let max_vol = self.resolved_master_volume_max();
        f32::from(self.master_volume.min(max_vol)) / f32::from(max_vol)
    }

    /// 返回四舍五入后的主音量百分比（`0..=100`）。
    pub fn master_volume_percent(&self) -> u8 {
        let max_vol = u16::from(self.resolved_master_volume_max());
        let vol = u16::from(self.master_volume).min(max_vol);
        #[allow(clippy::cast_possible_truncation)]
        {
            ((vol * 100 + max_vol / 2) / max_vol) as u8
        }
    }
}

/// 桌宠智能互动请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiMascotRequest {
    #[serde(default)]
    pub interaction: AiMascotInteractionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_message: Option<String>,
    #[serde(default)]
    pub recent_lines: Vec<String>,
    pub context: AiAcousticContext,
    #[serde(default = "default_true")]
    pub allow_fallback: bool,
}

/// 桌宠智能互动响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiMascotReply {
    pub text: String,
    pub mood: AiMascotMood,
    pub suggested_pose: AiMascotPose,
    pub source: AiReplySource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_reason: Option<String>,
}

/// 单段 AI 建议 PEQ 参数（经 `AiPeqGuard` 安全钳位）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiPeqBandProposal {
    pub index: u8,
    pub freq_hz: u16,
    pub q: f32,
    pub gain_db: f32,
    pub filter_type: FilterType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
}

impl AiPeqBandProposal {
    /// 转换为协议层只读 `PeqBand` 结构（供工作台预览与 RBJ 频响计算）。
    pub const fn to_peq_band(&self) -> PeqBand {
        PeqBand {
            index: self.index,
            freq_hz: self.freq_hz,
            q: self.q,
            gain_db: self.gain_db,
            filter_type: self.filter_type,
        }
    }
}

/// 自然语言 8 段 PEQ 调音请求（支持从零生成或结合 `context.current_peq_summary` 多轮精调）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiPeqRequest {
    pub prompt: String,
    pub context: AiAcousticContext,
    #[serde(default = "default_true")]
    pub allow_fallback: bool,
}

/// 自然语言 8 段 PEQ 调音只读建议载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiPeqSuggestion {
    pub summary: String,
    pub rationale: String,
    pub bands: Vec<AiPeqBandProposal>,
    pub recommended_pre_gain_db: f32,
    pub source: AiReplySource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_reason: Option<String>,
}

/// 只读硬件与声学状态诊断请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiDiagnosticRequest {
    pub symptom: String,
    pub context: AiAcousticContext,
    #[serde(default = "default_true")]
    pub allow_fallback: bool,
}

/// 消费级只读硬件与声学状态诊断建议。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiDiagnosticAdvice {
    pub summary: String,
    pub steps: Vec<String>,
    pub source: AiReplySource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_reason: Option<String>,
}

/// AI 服务商连通性测试结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiConnectionTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_echo: Option<String>,
    pub message: String,
}

/// 从远端服务端发现的单个模型条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiDiscoveredModel {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owned_by: Option<String>,
}

/// 远端模型列表拉取结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiModelDiscoveryResult {
    pub provider_kind: AiProviderKind,
    pub base_url: String,
    pub models: Vec<AiDiscoveredModel>,
}

/// 多模型中心全局开关与分场景指派更新请求（零单模型旧字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveAiConfigRequest {
    pub enabled: bool,
    #[serde(default)]
    pub active_profile_id: Option<String>,
    #[serde(default)]
    pub feature_bindings: AiFeatureBindings,
    pub enable_mascot_chat: bool,
    pub enable_peq_assistant: bool,
    pub enable_diagnostics: bool,
}

/// 新建或编辑远端模型配置请求（手动脱敏 `Debug`，严禁打印 `api_key` 明文）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UpsertAiProfileRequest {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub provider_kind: AiProviderKind,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub available_models: Vec<String>,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_api_key: bool,
    #[serde(default)]
    pub set_active: bool,
}

impl fmt::Debug for UpsertAiProfileRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpsertAiProfileRequest")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("provider_kind", &self.provider_kind)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("available_models", &self.available_models)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key.as_ref().map(|_| REDACTED_API_KEY))
            .field("clear_api_key", &self.clear_api_key)
            .field("set_active", &self.set_active)
            .finish()
    }
}

/// 编辑态草稿测试载体（测试任意草稿时不修改当前主配置，手动脱敏 `Debug`）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiProfileDraft {
    pub provider_kind: AiProviderKind,
    pub base_url: String,
    pub model: String,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub inherit_key_from_profile_id: Option<String>,
}

impl fmt::Debug for AiProfileDraft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AiProfileDraft")
            .field("provider_kind", &self.provider_kind)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key.as_ref().map(|_| REDACTED_API_KEY))
            .field(
                "inherit_key_from_profile_id",
                &self.inherit_key_from_profile_id,
            )
            .finish()
    }
}

/// 独立连通性测试请求：支持测试当前激活配置、指定已存配置 ID 或未保存草稿。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TestAiConnectionRequest {
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub draft: Option<AiProfileDraft>,
}

/// 一键发现/拉取远端模型列表请求（支持已存配置 ID 或编辑中临时参数，手动脱敏 `Debug`）。
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FetchAiModelsRequest {
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub provider_kind: Option<AiProviderKind>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub api_key: Option<String>,
}

impl fmt::Debug for FetchAiModelsRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FetchAiModelsRequest")
            .field("profile_id", &self.profile_id)
            .field("provider_kind", &self.provider_kind)
            .field("base_url", &self.base_url)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key.as_ref().map(|_| REDACTED_API_KEY))
            .finish()
    }
}

/// JSON 配置包导入结果（返回新增/去重跳过数量与最新脱敏状态）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiImportProfilesResult {
    pub imported_count: usize,
    pub skipped_count: usize,
    pub status: AiConfigStatus,
}

const fn default_true() -> bool {
    true
}

const fn default_timeout_ms() -> u64 {
    DEFAULT_AI_TIMEOUT_MS
}
