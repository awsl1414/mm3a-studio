//! AI 服务商配置、脱敏 API Key 与内置预设单一真相源。
//!
//! 安全约束：
//! - `AiSecretKey` 永不在 `Debug` 输出或 JSON 序列化中暴露明文；
//! - 向前端暴露配置状态时仅返回 `has_api_key` 与末尾 4 位掩码（`api_key_mask`）。

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::AiError;

/// 脱敏输出占位符（与 `mm3a-community` 保持一致）。
pub const REDACTED_API_KEY: &str = "[REDACTED]";
/// 默认单次 AI 请求超时时长（毫秒）。
pub const DEFAULT_AI_TIMEOUT_MS: u64 = 15_000;
/// 允许配置的最小 AI 请求超时时长（毫秒）。
pub const MIN_AI_TIMEOUT_MS: u64 = 2_000;
/// 允许配置的最大 AI 请求超时时长（毫秒）。
pub const MAX_AI_TIMEOUT_MS: u64 = 120_000;

/// 支持的 AI 推理服务商协议类型。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum AiProviderKind {
    /// 覆盖 `OpenAI` / `DeepSeek` / `OpenRouter` / `SiliconFlow` / Ollama / LM Studio 等标准 `/v1/chat/completions` 兼容接口。
    #[serde(rename = "openai_compatible")]
    OpenAiCompatible,
    /// Anthropic Messages API（`/v1/messages`）。
    #[serde(rename = "anthropic")]
    Anthropic,
    /// 纯本地确定性规则引擎（零网络依赖、零凭据需求）。
    #[default]
    #[serde(rename = "offline_rule")]
    OfflineRule,
}

impl AiProviderKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "openai_compatible",
            Self::Anthropic => "anthropic",
            Self::OfflineRule => "offline_rule",
        }
    }
}

/// 脱敏封装的 AI API Key。
///
/// 不实现 `Serialize`/`Deserialize`，避免配置对象被意外透传至前端或日志流；
/// 宿主落盘需显式经 `expose()` 写入 `0o600` 权限隔离文件。
#[derive(Clone, Default, PartialEq, Eq)]
pub struct AiSecretKey {
    raw: String,
}

impl AiSecretKey {
    pub fn new(raw: impl Into<String>) -> Self {
        Self {
            raw: raw.into().trim().to_owned(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    /// 显式读取明文密钥（仅限构造受控鉴权请求头与写入 `0o600` 隔离凭据文件）。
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

/// 内置 AI 服务商快捷预设元数据（单一归口）。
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

/// 返回内置 AI 服务商快捷预设列表（含本地零云端 Ollama / LM Studio 与主流兼容端点）。
pub fn builtin_provider_presets() -> Vec<AiProviderPreset> {
    vec![
        AiProviderPreset {
            id: "offline_rule".to_owned(),
            label: "Offline Rule Engine".to_owned(),
            provider_kind: AiProviderKind::OfflineRule,
            default_base_url: String::new(),
            default_model: "mm3a-rule-v1".to_owned(),
            requires_api_key: false,
            is_local: true,
        },
        AiProviderPreset {
            id: "ollama".to_owned(),
            label: "Ollama (Local)".to_owned(),
            provider_kind: AiProviderKind::OpenAiCompatible,
            default_base_url: "http://127.0.0.1:11434/v1".to_owned(),
            default_model: "qwen2.5:7b".to_owned(),
            requires_api_key: false,
            is_local: true,
        },
        AiProviderPreset {
            id: "lm_studio".to_owned(),
            label: "LM Studio (Local)".to_owned(),
            provider_kind: AiProviderKind::OpenAiCompatible,
            default_base_url: "http://127.0.0.1:1234/v1".to_owned(),
            default_model: "local-model".to_owned(),
            requires_api_key: false,
            is_local: true,
        },
        AiProviderPreset {
            id: "openai".to_owned(),
            label: "OpenAI".to_owned(),
            provider_kind: AiProviderKind::OpenAiCompatible,
            default_base_url: "https://api.openai.com/v1".to_owned(),
            default_model: "gpt-4o-mini".to_owned(),
            requires_api_key: true,
            is_local: false,
        },
        AiProviderPreset {
            id: "deepseek".to_owned(),
            label: "DeepSeek".to_owned(),
            provider_kind: AiProviderKind::OpenAiCompatible,
            default_base_url: "https://api.deepseek.com/v1".to_owned(),
            default_model: "deepseek-chat".to_owned(),
            requires_api_key: true,
            is_local: false,
        },
        AiProviderPreset {
            id: "anthropic".to_owned(),
            label: "Anthropic Claude".to_owned(),
            provider_kind: AiProviderKind::Anthropic,
            default_base_url: "https://api.anthropic.com".to_owned(),
            default_model: "claude-3-5-haiku-latest".to_owned(),
            requires_api_key: true,
            is_local: false,
        },
        AiProviderPreset {
            id: "custom_openai".to_owned(),
            label: "Custom OpenAI-Compatible".to_owned(),
            provider_kind: AiProviderKind::OpenAiCompatible,
            default_base_url: String::new(),
            default_model: String::new(),
            requires_api_key: false,
            is_local: false,
        },
    ]
}

/// AI 基座完整运行时配置（`api_key` 不参与序列化且 `Debug` 自动脱敏）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiConfig {
    pub enabled: bool,
    pub provider_kind: AiProviderKind,
    pub base_url: String,
    pub model: String,
    pub timeout_ms: u64,
    pub enable_mascot_chat: bool,
    pub enable_peq_assistant: bool,
    pub enable_diagnostics: bool,
    #[serde(skip)]
    #[cfg_attr(feature = "schemars", schemars(skip))]
    pub api_key: AiSecretKey,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider_kind: AiProviderKind::OfflineRule,
            base_url: String::new(),
            model: "mm3a-rule-v1".to_owned(),
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            enable_mascot_chat: true,
            enable_peq_assistant: true,
            enable_diagnostics: true,
            api_key: AiSecretKey::default(),
        }
    }
}

impl fmt::Debug for AiConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AiConfig")
            .field("enabled", &self.enabled)
            .field("provider_kind", &self.provider_kind)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("enable_mascot_chat", &self.enable_mascot_chat)
            .field("enable_peq_assistant", &self.enable_peq_assistant)
            .field("enable_diagnostics", &self.enable_diagnostics)
            .field("api_key", &self.api_key)
            .finish()
    }
}

impl AiConfig {
    /// 返回是否已配置非空 API Key。
    pub fn has_api_key(&self) -> bool {
        !self.api_key.is_empty()
    }

    /// 返回脱敏掩码（如 `****9abc`），未配置时返回 `None`。
    pub fn api_key_mask(&self) -> Option<String> {
        self.api_key.masked()
    }

    /// 规范化字段空白并返回校验结果（供保存前检查，离线模式下允许空的 `base_url`）。
    pub fn validate_for_save(&self) -> Result<(), AiError> {
        if !(MIN_AI_TIMEOUT_MS..=MAX_AI_TIMEOUT_MS).contains(&self.timeout_ms) {
            return Err(AiError::InvalidConfig {
                field: "timeout_ms",
                reason: format!(
                    "超时需在 {MIN_AI_TIMEOUT_MS}..={MAX_AI_TIMEOUT_MS} ms 范围内，当前为 {}",
                    self.timeout_ms
                ),
            });
        }
        let trimmed_url = self.base_url.trim();
        if !trimmed_url.is_empty()
            && !trimmed_url.starts_with("http://")
            && !trimmed_url.starts_with("https://")
        {
            return Err(AiError::InvalidConfig {
                field: "base_url",
                reason: "服务地址必须以 http:// 或 https:// 开头".to_owned(),
            });
        }
        Ok(())
    }

    /// 发起远端请求前的严格参数校验。
    pub fn validate_for_remote_call(&self) -> Result<(), AiError> {
        self.validate_for_save()?;
        if self.provider_kind == AiProviderKind::OfflineRule {
            return Ok(());
        }
        let base_url = self.base_url.trim();
        if base_url.is_empty() {
            return Err(AiError::InvalidConfig {
                field: "base_url",
                reason: "远端或本地兼容服务必须填写有效的 Base URL".to_owned(),
            });
        }
        if self.model.trim().is_empty() {
            return Err(AiError::InvalidConfig {
                field: "model",
                reason: "必须指定模型名称".to_owned(),
            });
        }
        if self.requires_api_key_for_endpoint() && self.api_key.is_empty() {
            return Err(AiError::ApiKeyMissing {
                provider: self.provider_kind.as_str().to_owned(),
            });
        }
        Ok(())
    }

    /// 判断当前端点是否必须提供 API Key（Anthropic 与官方云端域名强要求，本地 Ollama/LM Studio 与自建代理免密放行）。
    pub fn requires_api_key_for_endpoint(&self) -> bool {
        match self.provider_kind {
            AiProviderKind::OfflineRule => false,
            AiProviderKind::Anthropic => true,
            AiProviderKind::OpenAiCompatible => {
                let lower = self.base_url.trim().to_ascii_lowercase();
                lower.contains("api.openai.com")
                    || lower.contains("api.deepseek.com")
                    || lower.contains("openrouter.ai")
                    || lower.contains("api.siliconflow.cn")
            }
        }
    }

    /// 导出不含明文密钥的只读配置状态摘要（供 UI 与 IPC 直接返回）。
    pub fn to_status_summary(&self) -> AiConfigStatus {
        AiConfigStatus {
            enabled: self.enabled,
            provider_kind: self.provider_kind,
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            timeout_ms: self.timeout_ms,
            enable_mascot_chat: self.enable_mascot_chat,
            enable_peq_assistant: self.enable_peq_assistant,
            enable_diagnostics: self.enable_diagnostics,
            has_api_key: self.has_api_key(),
            api_key_mask: self.api_key_mask(),
            provider_presets: builtin_provider_presets(),
        }
    }
}

/// 面向前端与 IPC 的只读 AI 状态摘要（绝对不含明文密钥）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiConfigStatus {
    pub enabled: bool,
    pub provider_kind: AiProviderKind,
    pub base_url: String,
    pub model: String,
    pub timeout_ms: u64,
    pub enable_mascot_chat: bool,
    pub enable_peq_assistant: bool,
    pub enable_diagnostics: bool,
    pub has_api_key: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_mask: Option<String>,
    pub provider_presets: Vec<AiProviderPreset>,
}
