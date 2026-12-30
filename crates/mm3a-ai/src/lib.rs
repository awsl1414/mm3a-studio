//! MM3A Studio 可扩展 AI 基座：多服务商协议、离线确定性引擎与硬件安全防火墙。
//!
//! 设计红线：
//! - 严禁依赖任何硬件传输/写入 Crate（无 `mm3a-transport`/`mm3a-core`/`mm3a-daemon` 依赖）；
//! - 所有输出均为只读建议载荷，且必经 `AiPeqGuard` 安全钳位与消费级文案清洗；
//! - 默认启用 `client` + `schemars` feature，同时支持 `--no-default-features` 纯离线编译。

pub mod config;
pub mod error;
pub mod guard;
pub mod models;
pub mod provider;
pub mod service;

pub use config::{
    AiConfig, AiConfigStatus, AiProviderKind, AiProviderPreset, AiSecretKey, DEFAULT_AI_TIMEOUT_MS,
    MAX_AI_TIMEOUT_MS, MIN_AI_TIMEOUT_MS, REDACTED_API_KEY, builtin_provider_presets,
};
pub use error::AiError;
pub use guard::{
    AI_PEQ_GAIN_MAX_DB, AI_PEQ_GAIN_MIN_DB, AI_PEQ_Q_MAX, AI_PEQ_Q_MIN, AiPeqGuard,
    DIAGNOSTIC_MAX_STEPS, MASCOT_REPLY_MAX_CHARS, sanitize_consumer_text,
    sanitize_diagnostic_advice, sanitize_mascot_reply, sanitize_peq_suggestion,
};
pub use models::{
    AiAcousticContext, AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest,
    AiMascotInteractionKind, AiMascotMood, AiMascotPose, AiMascotReply, AiMascotRequest,
    AiPeqBandProposal, AiPeqRequest, AiPeqSuggestion, AiReplySource,
};
pub use provider::{
    AiProvider, BoxFuture, OFFLINE_RULE_MODEL_ID, OfflineRuleProvider, extract_json_object,
    parse_anthropic_messages_content, parse_diagnostic_json, parse_filter_type_loose,
    parse_mascot_json, parse_openai_chat_content, parse_peq_json,
};
#[cfg(feature = "client")]
pub use provider::{AnthropicProvider, OpenAiCompatibleProvider};
pub use service::AiOrchestrator;
