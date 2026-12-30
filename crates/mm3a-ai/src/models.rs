//! AI 基座请求与只读建议响应强类型模型。
//!
//! 所有输入上下文均为只读脱敏摘要，所有输出均为只读建议载荷，绝不包含任何硬件写入指令。

use mm3a_protocol::{FilterType, PeqBand};
use serde::{Deserialize, Serialize};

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
    pub muted: bool,
    pub eq_preset: String,
    pub firmware_track: String,
    pub locale: String,
    pub local_hour: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_peq_summary: Option<String>,
}

impl Default for AiAcousticContext {
    fn default() -> Self {
        Self {
            connected: false,
            input_source: "Usb".to_owned(),
            master_volume: 10,
            muted: false,
            eq_preset: "Monitor".to_owned(),
            firmware_track: "V2Full".to_owned(),
            locale: "zh-CN".to_owned(),
            local_hour: 12,
            current_peq_summary: None,
        }
    }
}

impl AiAcousticContext {
    pub fn is_english(&self) -> bool {
        self.locale.trim().to_ascii_lowercase().starts_with("en")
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

const fn default_true() -> bool {
    true
}
