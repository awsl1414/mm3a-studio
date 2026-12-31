//! AI 多协议多模型配置库、脱敏 API Key 与内置服务商模板单一真相源。
//!
//! 安全约束：
//! - `AiSecretKey` 永不在 `Debug` 输出或 JSON 序列化中暴露明文；
//! - 向前端暴露配置状态或导出 JSON 配置包时绝不携带明文密钥，仅暴露 `hasApiKey` 与末尾 4 位掩码；
//! - 严禁将 Google Gemini 等 API Key 拼接至 `base_url` query string。

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::AiError;
use crate::provider::OFFLINE_RULE_MODEL_ID;

/// 多模型配置库持久化与导出契约版本（`schema_version = 2`）。
pub const AI_CONFIG_SCHEMA_VERSION: u32 = 2;
/// 脱敏输出占位符（与 `mm3a-community` 保持一致）。
pub const REDACTED_API_KEY: &str = "[REDACTED]";
/// 默认单次 AI 请求超时时长（毫秒）。
pub const DEFAULT_AI_TIMEOUT_MS: u64 = 15_000;
/// 允许配置的最小 AI 请求超时时长（毫秒）。
pub const MIN_AI_TIMEOUT_MS: u64 = 2_000;
/// 允许配置的最大 AI 请求超时时长（毫秒）。
pub const MAX_AI_TIMEOUT_MS: u64 = 120_000;
/// 单个配置库允许保存的最大模型配置数。
pub const MAX_AI_PROFILES: usize = 64;
/// 单个模型配置下允许挂载的最大可用模型数。
pub const MAX_AVAILABLE_MODELS_PER_PROFILE: usize = 200;

/// 支持的 4 大远端推理协议 + 内置离线规则引擎。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum AiProviderKind {
    /// `OpenAI` 新协议 Responses API（`POST {base}/responses`）。
    #[serde(rename = "openai_responses")]
    OpenAiResponses,
    /// `OpenAI` 经典协议 Chat Completions API（`POST {base}/chat/completions`，兼容 `DeepSeek`/`OpenRouter`/Ollama/LM Studio/OneAPI/vLLM 等）。
    #[serde(rename = "openai_chat_completions")]
    OpenAiChatCompletions,
    /// Anthropic Claude Messages API（`POST {base}/messages`）。
    #[serde(rename = "anthropic_messages")]
    AnthropicMessages,
    /// Google Gemini API（`POST {base}/models/{model}:generateContent`，严格通过 `x-goog-api-key` Header 鉴权）。
    #[serde(rename = "google_gemini")]
    GoogleGemini,
    /// 纯本地确定性声学规则引擎（零网络依赖、零密钥、永不断档）。
    #[default]
    #[serde(rename = "offline_rule")]
    OfflineRule,
}

impl AiProviderKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OpenAiResponses => "openai_responses",
            Self::OpenAiChatCompletions => "openai_chat_completions",
            Self::AnthropicMessages => "anthropic_messages",
            Self::GoogleGemini => "google_gemini",
            Self::OfflineRule => "offline_rule",
        }
    }

    pub const fn is_remote(self) -> bool {
        !matches!(self, Self::OfflineRule)
    }
}

/// 支持独立模型绑定的 AI 业务场景。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AiFeatureKind {
    PeqAssistant,
    MascotChat,
    Diagnostics,
}

/// 分场景模型配置指派（为空时默认跟随全局 `active_profile_id`）。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiFeatureBindings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peq_assistant_profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mascot_chat_profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostics_profile_id: Option<String>,
}

impl AiFeatureBindings {
    pub fn profile_id_for(&self, feature: AiFeatureKind) -> Option<&str> {
        match feature {
            AiFeatureKind::PeqAssistant => self.peq_assistant_profile_id.as_deref(),
            AiFeatureKind::MascotChat => self.mascot_chat_profile_id.as_deref(),
            AiFeatureKind::Diagnostics => self.diagnostics_profile_id.as_deref(),
        }
    }

    pub fn normalize(&mut self) {
        self.peq_assistant_profile_id = normalize_optional_id(self.peq_assistant_profile_id.take());
        self.mascot_chat_profile_id = normalize_optional_id(self.mascot_chat_profile_id.take());
        self.diagnostics_profile_id = normalize_optional_id(self.diagnostics_profile_id.take());
    }

    pub fn clear_references_to(&mut self, profile_id: &str) {
        if self.peq_assistant_profile_id.as_deref() == Some(profile_id) {
            self.peq_assistant_profile_id = None;
        }
        if self.mascot_chat_profile_id.as_deref() == Some(profile_id) {
            self.mascot_chat_profile_id = None;
        }
        if self.diagnostics_profile_id.as_deref() == Some(profile_id) {
            self.diagnostics_profile_id = None;
        }
    }
}

/// AI API 密钥在宿主上的实际保护存储后端（只读脱敏状态，绝不伪装已入系统钥匙串）。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AiSecretStorageBackend {
    OsKeyring,
    #[default]
    IsolatedFile,
}

/// 脱敏封装的 AI API Key。
///
/// 不实现 `Serialize`/`Deserialize`，避免配置对象被意外透传至前端或日志流；
/// 实现零 `unsafe` 的 `Zeroize` + `ZeroizeOnDrop`，在覆写或释放时主动清零堆内存。
#[derive(Clone, Default, PartialEq, Eq)]
pub struct AiSecretKey {
    raw: String,
}

impl AiSecretKey {
    pub fn new(raw: impl Into<String>) -> Self {
        let mut owned = raw.into();
        let trimmed = owned.trim().to_owned();
        owned.zeroize();
        Self { raw: trimmed }
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    /// 显式读取明文密钥（仅限构造受控鉴权请求头与写入宿主 L4 密钥库）。
    pub fn expose(&self) -> &str {
        &self.raw
    }

    /// 生成供 UI 展示的脱敏掩码（仅保留末尾 4 位，过短时全掩码）。
    pub fn masked(&self) -> Option<String> {
        if self.raw.is_empty() {
            return None;
        }
        let chars: Vec<char> = self.raw.chars().collect();
        if chars.len() <= 4 {
            return Some("****".to_owned());
        }
        let suffix: String = chars[chars.len() - 4..].iter().collect();
        Some(format!("****{suffix}"))
    }
}

impl Zeroize for AiSecretKey {
    fn zeroize(&mut self) {
        self.raw.zeroize();
    }
}

impl Drop for AiSecretKey {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl ZeroizeOnDrop for AiSecretKey {}

impl fmt::Debug for AiSecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.raw.is_empty() {
            f.write_str("AiSecretKey(<empty>)")
        } else {
            f.write_str("AiSecretKey(\"")?;
            f.write_str(REDACTED_API_KEY)?;
            f.write_str("\")")
        }
    }
}

/// 内置 9 大服务商快捷模板元数据（单一归口）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiProviderPreset {
    pub id: String,
    pub label: String,
    pub provider_kind: AiProviderKind,
    pub default_base_url: String,
    pub default_model: String,
    pub requires_api_key: bool,
    pub is_local: bool,
}

/// 返回内置 9 大开箱即用服务商快捷模板（覆盖 4 大协议 + 本地推理 + 自定义端点）。
pub fn builtin_provider_presets() -> Vec<AiProviderPreset> {
    vec![
        AiProviderPreset {
            id: "openai_responses".to_owned(),
            label: "OpenAI (Responses API)".to_owned(),
            provider_kind: AiProviderKind::OpenAiResponses,
            default_base_url: "https://api.openai.com/v1".to_owned(),
            default_model: "gpt-5-mini".to_owned(),
            requires_api_key: true,
            is_local: false,
        },
        AiProviderPreset {
            id: "openai_chat".to_owned(),
            label: "OpenAI (Chat Completions)".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            default_base_url: "https://api.openai.com/v1".to_owned(),
            default_model: "gpt-4.1-mini".to_owned(),
            requires_api_key: true,
            is_local: false,
        },
        AiProviderPreset {
            id: "anthropic".to_owned(),
            label: "Anthropic Claude".to_owned(),
            provider_kind: AiProviderKind::AnthropicMessages,
            default_base_url: "https://api.anthropic.com/v1".to_owned(),
            default_model: "claude-sonnet-4-5".to_owned(),
            requires_api_key: true,
            is_local: false,
        },
        AiProviderPreset {
            id: "google_gemini".to_owned(),
            label: "Google Gemini".to_owned(),
            provider_kind: AiProviderKind::GoogleGemini,
            default_base_url: "https://generativelanguage.googleapis.com/v1beta".to_owned(),
            default_model: "gemini-2.5-flash".to_owned(),
            requires_api_key: true,
            is_local: false,
        },
        AiProviderPreset {
            id: "deepseek".to_owned(),
            label: "DeepSeek".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            default_base_url: "https://api.deepseek.com/v1".to_owned(),
            default_model: "deepseek-chat".to_owned(),
            requires_api_key: true,
            is_local: false,
        },
        AiProviderPreset {
            id: "openrouter".to_owned(),
            label: "OpenRouter".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            default_base_url: "https://openrouter.ai/api/v1".to_owned(),
            default_model: "openai/gpt-4.1-mini".to_owned(),
            requires_api_key: true,
            is_local: false,
        },
        AiProviderPreset {
            id: "ollama".to_owned(),
            label: "Ollama (Local)".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            default_base_url: "http://127.0.0.1:11434/v1".to_owned(),
            default_model: "qwen2.5:7b".to_owned(),
            requires_api_key: false,
            is_local: true,
        },
        AiProviderPreset {
            id: "lm_studio".to_owned(),
            label: "LM Studio (Local)".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            default_base_url: "http://127.0.0.1:1234/v1".to_owned(),
            default_model: "local-model".to_owned(),
            requires_api_key: false,
            is_local: true,
        },
        AiProviderPreset {
            id: "custom".to_owned(),
            label: "Custom Endpoint".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            default_base_url: String::new(),
            default_model: String::new(),
            requires_api_key: false,
            is_local: false,
        },
    ]
}

/// 单个远端 AI 模型配置项（`api_key` 不参与序列化且 `Debug` 自动脱敏）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiModelProfile {
    pub id: String,
    pub name: String,
    pub provider_kind: AiProviderKind,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub available_models: Vec<String>,
    #[serde(skip)]
    #[cfg_attr(feature = "schemars", schemars(skip))]
    pub api_key: AiSecretKey,
    pub timeout_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_test_ok: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_latency_ms: Option<u64>,
}

impl fmt::Debug for AiModelProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AiModelProfile")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("provider_kind", &self.provider_kind)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("available_models", &self.available_models)
            .field("api_key", &self.api_key)
            .field("timeout_ms", &self.timeout_ms)
            .field("last_test_ok", &self.last_test_ok)
            .field("last_latency_ms", &self.last_latency_ms)
            .finish()
    }
}

impl AiModelProfile {
    /// 规范化字段空白与可用模型去重，保证当前选中的 `model` 始终位于 `available_models` 中。
    pub fn normalize(&mut self) {
        self.id = self.id.trim().to_owned();
        self.name = self.name.trim().to_owned();
        self.base_url = self.base_url.trim().trim_end_matches('/').to_owned();
        self.model = self.model.trim().to_owned();

        let mut deduped = Vec::new();
        let mut seen = HashSet::new();
        if !self.model.is_empty() && seen.insert(self.model.clone()) {
            deduped.push(self.model.clone());
        }
        for candidate in &self.available_models {
            let trimmed = candidate.trim();
            if trimmed.is_empty() {
                continue;
            }
            if deduped.len() >= MAX_AVAILABLE_MODELS_PER_PROFILE {
                break;
            }
            if seen.insert(trimmed.to_owned()) {
                deduped.push(trimmed.to_owned());
            }
        }
        if self.model.is_empty()
            && let Some(first) = deduped.first()
        {
            self.model.clone_from(first);
        }
        self.available_models = deduped;
    }

    pub fn has_api_key(&self) -> bool {
        !self.api_key.is_empty()
    }

    pub fn api_key_mask(&self) -> Option<String> {
        self.api_key.masked()
    }

    /// 校验单条远端模型配置是否满足保存契约。
    pub fn validate_for_save(&self) -> Result<(), AiError> {
        if self.id.trim().is_empty() {
            return Err(AiError::InvalidConfig {
                field: "id",
                reason: "模型配置 ID 不能为空".to_owned(),
            });
        }
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 64 {
            return Err(AiError::InvalidConfig {
                field: "name",
                reason: "配置名称需在 1..=64 个字符之间".to_owned(),
            });
        }
        if !self.provider_kind.is_remote() {
            return Err(AiError::InvalidConfig {
                field: "provider_kind",
                reason: "自定义模型配置必须使用 4 种远端协议之一".to_owned(),
            });
        }
        if !(MIN_AI_TIMEOUT_MS..=MAX_AI_TIMEOUT_MS).contains(&self.timeout_ms) {
            return Err(AiError::InvalidConfig {
                field: "timeout_ms",
                reason: format!(
                    "超时需在 {MIN_AI_TIMEOUT_MS}..={MAX_AI_TIMEOUT_MS} ms 范围内，当前为 {}",
                    self.timeout_ms
                ),
            });
        }
        validate_base_url(self.base_url.trim())?;
        validate_remote_transport_security(self.base_url.trim(), !self.api_key.is_empty())?;
        if !self.model.trim().is_empty() {
            validate_model_id(self.model.trim())?;
        }
        for candidate in &self.available_models {
            let trimmed = candidate.trim();
            if !trimmed.is_empty() {
                validate_model_id(trimmed)?;
            }
        }
        Ok(())
    }

    /// 校验发起远端模型发现（`GET /models`）前的参数完整性（不要求预先填写模型名）。
    pub fn validate_for_model_discovery(&self) -> Result<(), AiError> {
        if !self.provider_kind.is_remote() {
            return Err(AiError::InvalidConfig {
                field: "provider_kind",
                reason: "离线规则引擎不支持拉取远端模型列表".to_owned(),
            });
        }
        if !(MIN_AI_TIMEOUT_MS..=MAX_AI_TIMEOUT_MS).contains(&self.timeout_ms) {
            return Err(AiError::InvalidConfig {
                field: "timeout_ms",
                reason: format!(
                    "超时需在 {MIN_AI_TIMEOUT_MS}..={MAX_AI_TIMEOUT_MS} ms 范围内，当前为 {}",
                    self.timeout_ms
                ),
            });
        }
        let base_url = self.base_url.trim();
        if base_url.is_empty() {
            return Err(AiError::InvalidConfig {
                field: "base_url",
                reason: "拉取远端模型列表前必须填写有效的 Base URL".to_owned(),
            });
        }
        validate_base_url(base_url)?;
        validate_remote_transport_security(base_url, !self.api_key.is_empty())?;
        if self.requires_api_key_for_endpoint() && self.api_key.is_empty() {
            return Err(AiError::ApiKeyMissing {
                provider: self.provider_kind.as_str().to_owned(),
            });
        }
        Ok(())
    }

    /// 校验发起远端推理请求前的完整参数。
    pub fn validate_for_remote_call(&self) -> Result<(), AiError> {
        self.validate_for_model_discovery()?;
        let model = self.model.trim();
        if model.is_empty() {
            return Err(AiError::InvalidConfig {
                field: "model",
                reason: "必须指定模型名称".to_owned(),
            });
        }
        validate_model_id(model)?;
        Ok(())
    }

    /// 判断当前端点是否必须提供 API Key（官方云端域名强要求，本地推理与自建中转按需放行）。
    pub fn requires_api_key_for_endpoint(&self) -> bool {
        let lower = self.base_url.trim().to_ascii_lowercase();
        match self.provider_kind {
            AiProviderKind::OfflineRule => false,
            AiProviderKind::AnthropicMessages => lower.contains("api.anthropic.com"),
            AiProviderKind::GoogleGemini => lower.contains("googleapis.com"),
            AiProviderKind::OpenAiResponses | AiProviderKind::OpenAiChatCompletions => {
                lower.contains("api.openai.com")
                    || lower.contains("api.deepseek.com")
                    || lower.contains("openrouter.ai")
                    || lower.contains("api.siliconflow.cn")
            }
        }
    }

    /// 导出供前端与 IPC 消费的脱敏配置摘要（绝不含明文 API Key）。
    pub fn to_summary(&self) -> AiModelProfileSummary {
        AiModelProfileSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            provider_kind: self.provider_kind,
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            available_models: self.available_models.clone(),
            timeout_ms: self.timeout_ms,
            has_api_key: self.has_api_key(),
            api_key_mask: self.api_key_mask(),
            last_test_ok: self.last_test_ok,
            last_latency_ms: self.last_latency_ms,
        }
    }

    /// 导出用于 JSON 配置包分享/备份的严格脱敏结构（无密钥字段）。
    pub fn to_exported(&self) -> AiExportedProfile {
        AiExportedProfile {
            id: self.id.clone(),
            name: self.name.clone(),
            provider_kind: self.provider_kind,
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            available_models: self.available_models.clone(),
            timeout_ms: self.timeout_ms,
        }
    }
}

/// 面向前端与 IPC 的单条配置脱敏摘要（绝对不含明文 API Key）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiModelProfileSummary {
    pub id: String,
    pub name: String,
    pub provider_kind: AiProviderKind,
    pub base_url: String,
    pub model: String,
    pub available_models: Vec<String>,
    pub timeout_ms: u64,
    pub has_api_key: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_mask: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_test_ok: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_latency_ms: Option<u64>,
}

/// 面向 JSON 导出/导入的单条配置结构（物理层面不含 API Key 字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiExportedProfile {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub provider_kind: AiProviderKind,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub available_models: Vec<String>,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
}

/// 脱敏 JSON 配置导入/导出包（`schema_version = 2`，绝不含明文 API Key）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiProfileExportBundle {
    pub schema_version: u32,
    pub profiles: Vec<AiExportedProfile>,
}

/// 多模型中心完整运行时配置（`schema_version: 2`，彻底移除单模型旧壳）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiConfig {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile_id: Option<String>,
    #[serde(default)]
    pub profiles: Vec<AiModelProfile>,
    #[serde(default)]
    pub feature_bindings: AiFeatureBindings,
    pub enable_mascot_chat: bool,
    pub enable_peq_assistant: bool,
    pub enable_diagnostics: bool,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            active_profile_id: None,
            profiles: Vec::new(),
            feature_bindings: AiFeatureBindings::default(),
            enable_mascot_chat: true,
            enable_peq_assistant: true,
            enable_diagnostics: true,
        }
    }
}

impl AiConfig {
    /// 规范化全部配置项、激活指针与分场景绑定。
    pub fn normalize(&mut self) {
        self.active_profile_id = normalize_optional_id(self.active_profile_id.take());
        self.feature_bindings.normalize();
        for profile in &mut self.profiles {
            profile.normalize();
        }
    }

    pub fn profile_by_id(&self, id: &str) -> Option<&AiModelProfile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn profile_by_id_mut(&mut self, id: &str) -> Option<&mut AiModelProfile> {
        self.profiles.iter_mut().find(|p| p.id == id)
    }

    /// 返回当前全局激活的远端模型配置（若总开关关闭或未选中则返回 `None`，即运行离线规则引擎）。
    pub fn active_profile(&self) -> Option<&AiModelProfile> {
        if !self.enabled {
            return None;
        }
        let id = self.active_profile_id.as_deref()?;
        self.profile_by_id(id)
    }

    /// 按业务场景解析应路由的远端模型配置（优先分场景绑定，未指定时跟随全局主模型）。
    pub fn profile_for_feature(&self, feature: AiFeatureKind) -> Option<&AiModelProfile> {
        if !self.enabled {
            return None;
        }
        if let Some(bound_id) = self.feature_bindings.profile_id_for(feature)
            && let Some(bound) = self.profile_by_id(bound_id)
        {
            return Some(bound);
        }
        self.active_profile()
    }

    /// 校验多模型配置库一致性与边界约束。
    pub fn validate_for_save(&self) -> Result<(), AiError> {
        if self.profiles.len() > MAX_AI_PROFILES {
            return Err(AiError::InvalidConfig {
                field: "profiles",
                reason: format!("最多支持保存 {MAX_AI_PROFILES} 条模型配置"),
            });
        }

        let mut seen_ids = HashSet::with_capacity(self.profiles.len());
        for profile in &self.profiles {
            profile.validate_for_save()?;
            if !seen_ids.insert(profile.id.as_str()) {
                return Err(AiError::InvalidConfig {
                    field: "profiles",
                    reason: format!("存在重复的模型配置 ID：`{}`", profile.id),
                });
            }
        }

        if let Some(active_id) = self.active_profile_id.as_deref()
            && !seen_ids.contains(active_id)
        {
            return Err(AiError::InvalidConfig {
                field: "active_profile_id",
                reason: format!("激活配置 ID `{active_id}` 不存在"),
            });
        }

        for (field, maybe_id) in [
            (
                "feature_bindings.peq_assistant_profile_id",
                self.feature_bindings.peq_assistant_profile_id.as_deref(),
            ),
            (
                "feature_bindings.mascot_chat_profile_id",
                self.feature_bindings.mascot_chat_profile_id.as_deref(),
            ),
            (
                "feature_bindings.diagnostics_profile_id",
                self.feature_bindings.diagnostics_profile_id.as_deref(),
            ),
        ] {
            if let Some(id) = maybe_id
                && !seen_ids.contains(id)
            {
                return Err(AiError::InvalidConfig {
                    field,
                    reason: format!("分场景绑定引用的配置 ID `{id}` 不存在"),
                });
            }
        }

        Ok(())
    }

    /// 导出不含任何明文密钥的只读状态摘要（供 UI 与 IPC 直接返回）。
    pub fn to_status_summary(&self) -> AiConfigStatus {
        let (active_provider_kind, active_model) = match self.active_profile() {
            Some(profile) => (
                profile.provider_kind,
                if profile.model.is_empty() {
                    OFFLINE_RULE_MODEL_ID.to_owned()
                } else {
                    profile.model.clone()
                },
            ),
            None => (
                AiProviderKind::OfflineRule,
                OFFLINE_RULE_MODEL_ID.to_owned(),
            ),
        };

        AiConfigStatus {
            schema_version: AI_CONFIG_SCHEMA_VERSION,
            enabled: self.enabled,
            active_profile_id: self.active_profile_id.clone(),
            active_provider_kind,
            active_model,
            profiles: self
                .profiles
                .iter()
                .map(AiModelProfile::to_summary)
                .collect(),
            feature_bindings: self.feature_bindings.clone(),
            enable_mascot_chat: self.enable_mascot_chat,
            enable_peq_assistant: self.enable_peq_assistant,
            enable_diagnostics: self.enable_diagnostics,
            secret_storage_backend: AiSecretStorageBackend::IsolatedFile,
            provider_presets: builtin_provider_presets(),
        }
    }

    /// 导出严格脱敏的多模型配置包（绝不含任何 API Key）。
    pub fn export_profiles_bundle(&self) -> AiProfileExportBundle {
        AiProfileExportBundle {
            schema_version: AI_CONFIG_SCHEMA_VERSION,
            profiles: self
                .profiles
                .iter()
                .map(AiModelProfile::to_exported)
                .collect(),
        }
    }

    /// 校验并合并导入的 JSON 配置包，自动去重并保留现有配置与密钥不受破坏。
    pub fn import_profiles_bundle(
        &mut self,
        bundle: AiProfileExportBundle,
    ) -> Result<(usize, usize), AiError> {
        if bundle.schema_version != AI_CONFIG_SCHEMA_VERSION {
            return Err(AiError::InvalidConfig {
                field: "schema_version",
                reason: format!(
                    "不支持的配置包版本 {}（期望 {AI_CONFIG_SCHEMA_VERSION}）",
                    bundle.schema_version
                ),
            });
        }
        if bundle.profiles.is_empty() {
            return Err(AiError::InvalidConfig {
                field: "profiles",
                reason: "配置包中不包含任何可导入的模型配置".to_owned(),
            });
        }

        let mut existing_ids: HashSet<String> =
            self.profiles.iter().map(|p| p.id.clone()).collect();
        let mut existing_signatures: HashSet<(AiProviderKind, String, String, String)> =
            self.profiles.iter().map(profile_dedup_signature).collect();

        let mut imported = 0_usize;
        let mut skipped = 0_usize;

        for raw in bundle.profiles {
            let mut candidate = AiModelProfile {
                id: raw.id,
                name: raw.name,
                provider_kind: raw.provider_kind,
                base_url: raw.base_url,
                model: raw.model,
                available_models: raw.available_models,
                api_key: AiSecretKey::default(),
                timeout_ms: raw.timeout_ms,
                last_test_ok: None,
                last_latency_ms: None,
            };
            if candidate.id.trim().is_empty() {
                candidate.id = generate_unique_profile_id(&candidate.name, &existing_ids);
            }
            candidate.normalize();
            candidate.validate_for_save()?;

            let sig = profile_dedup_signature(&candidate);
            if existing_signatures.contains(&sig) {
                skipped += 1;
                continue;
            }
            if existing_ids.contains(&candidate.id) {
                candidate.id = generate_unique_profile_id(&candidate.name, &existing_ids);
            }
            if self.profiles.len() >= MAX_AI_PROFILES {
                return Err(AiError::InvalidConfig {
                    field: "profiles",
                    reason: format!("导入后配置总数超出上限（最多 {MAX_AI_PROFILES} 条）"),
                });
            }

            existing_ids.insert(candidate.id.clone());
            existing_signatures.insert(sig);
            self.profiles.push(candidate);
            imported += 1;
        }

        self.validate_for_save()?;
        Ok((imported, skipped))
    }

    /// 为新配置生成可读且不冲突的唯一 ID。
    pub fn next_unique_profile_id(&self, hint: &str) -> String {
        let existing: HashSet<String> = self.profiles.iter().map(|p| p.id.clone()).collect();
        generate_unique_profile_id(hint, &existing)
    }
}

/// 面向前端与 IPC 的只读多模型中心状态摘要（绝对不含明文密钥）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiConfigStatus {
    pub schema_version: u32,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile_id: Option<String>,
    pub active_provider_kind: AiProviderKind,
    pub active_model: String,
    pub profiles: Vec<AiModelProfileSummary>,
    pub feature_bindings: AiFeatureBindings,
    pub enable_mascot_chat: bool,
    pub enable_peq_assistant: bool,
    pub enable_diagnostics: bool,
    #[serde(default)]
    pub secret_storage_backend: AiSecretStorageBackend,
    pub provider_presets: Vec<AiProviderPreset>,
}

fn default_timeout_ms() -> u64 {
    DEFAULT_AI_TIMEOUT_MS
}

fn normalize_optional_id(value: Option<String>) -> Option<String> {
    value.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn profile_dedup_signature(profile: &AiModelProfile) -> (AiProviderKind, String, String, String) {
    (
        profile.provider_kind,
        profile
            .base_url
            .trim()
            .trim_end_matches('/')
            .to_ascii_lowercase(),
        profile.model.trim().to_owned(),
        profile.name.trim().to_owned(),
    )
}

pub(crate) fn validate_base_url(trimmed_url: &str) -> Result<(), AiError> {
    if trimmed_url.is_empty() {
        return Ok(());
    }
    let lower = trimmed_url.to_ascii_lowercase();
    let rest = if lower.starts_with("http://") {
        trimmed_url.get(7..).unwrap_or_default()
    } else if lower.starts_with("https://") {
        trimmed_url.get(8..).unwrap_or_default()
    } else {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址必须以 http:// 或 https:// 开头".to_owned(),
        });
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.contains('@') {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址不允许包含内嵌凭据（userinfo `@`），请改用受限密钥输入框".to_owned(),
        });
    }
    if lower.contains("?key=") || lower.contains("&key=") || lower.contains("api_key=") {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "禁止在服务地址查询参数中拼接 API Key，请改用受限密钥输入框".to_owned(),
        });
    }
    Ok(())
}

/// 判断给定 URL 的目标主机是否为本机回环地址（仅限 `localhost`、`127.0.0.1`、`[::1]`）。
///
/// 若 URL 含 userinfo（如 `http://localhost@evil.com`），只校验 `@` 之后的真实主机名，防绕过。
pub fn is_loopback_base_url(trimmed_url: &str) -> bool {
    let Some(rest) = trimmed_url
        .strip_prefix("http://")
        .or_else(|| trimmed_url.strip_prefix("https://"))
        .or_else(|| {
            let lower = trimmed_url.to_ascii_lowercase();
            if lower.starts_with("http://") {
                trimmed_url.get(7..)
            } else if lower.starts_with("https://") {
                trimmed_url.get(8..)
            } else {
                None
            }
        })
    else {
        return false;
    };

    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return false;
    }

    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);

    if host_port.starts_with('[') {
        let Some(close_idx) = host_port.find(']') else {
            return false;
        };
        let ipv6_bracketed = &host_port[..=close_idx];
        let after_bracket = &host_port[close_idx + 1..];
        let port_valid = after_bracket.is_empty()
            || after_bracket
                .strip_prefix(':')
                .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        return port_valid && ipv6_bracketed.eq_ignore_ascii_case("[::1]");
    }

    let (host, port_valid) = match host_port.split_once(':') {
        Some((h, p)) => (h, !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())),
        None => (host_port, true),
    };
    if !port_valid {
        return false;
    }

    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1"
}

/// 强制要求携带真实 API Key 的非本机回环端点必须使用 `https://`，防止明文 HTTP 泄漏密钥。
pub fn validate_remote_transport_security(
    trimmed_url: &str,
    has_api_key: bool,
) -> Result<(), AiError> {
    if !has_api_key || trimmed_url.is_empty() {
        return Ok(());
    }
    let lower = trimmed_url.to_ascii_lowercase();
    if lower.starts_with("http://") && !is_loopback_base_url(trimmed_url) {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "携带 API 密钥访问非本机服务时必须使用 https:// 加密连接，禁止通过明文 http:// 发送密钥".to_owned(),
        });
    }
    Ok(())
}

pub(crate) fn validate_model_id(model: &str) -> Result<(), AiError> {
    if model.len() > 160 {
        return Err(AiError::InvalidConfig {
            field: "model",
            reason: "模型标识长度不能超过 160 个字符".to_owned(),
        });
    }
    if model
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '?' | '#'))
    {
        return Err(AiError::InvalidConfig {
            field: "model",
            reason: "模型标识不能包含空白字符、查询符号或控制字符".to_owned(),
        });
    }
    Ok(())
}

fn generate_unique_profile_id(hint: &str, existing: &HashSet<String>) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in hint.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
        if slug.len() >= 24 {
            break;
        }
    }
    let base_slug = slug.trim_matches('-');
    let prefix = if base_slug.is_empty() {
        "model"
    } else {
        base_slug
    };

    let first_candidate = format!("ai-{prefix}");
    if !existing.contains(&first_candidate) {
        return first_candidate;
    }
    for idx in 2_usize..=10_000 {
        let candidate = format!("ai-{prefix}-{idx}");
        if !existing.contains(&candidate) {
            return candidate;
        }
    }
    format!("ai-{prefix}-extra")
}
