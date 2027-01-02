//! 内置 9 大 AI 服务商快捷模板元数据（单一归口）。

use serde::{Deserialize, Serialize};

use super::{AiProviderKind, default_timeout_ms};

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
