//! MM3A Studio 可扩展 AI 多协议多模型中心：4 大远端协议、离线确定性引擎与硬件安全防火墙。
//!
//! 设计红线：
//! - 严禁依赖任何硬件传输/写入 Crate（无 `mm3a-transport`/`mm3a-core`/`mm3a-daemon` 依赖）；
//! - 所有输出均为只读建议载荷，且必经 `AiPeqGuard` 安全钳位与消费级文案清洗；
//! - 默认仅启用 `client` feature（`schemars` 为可选 feature），同时支持 `--no-default-features` 纯离线编译。

pub mod config;
pub mod error;
pub mod guard;
pub mod models;
pub mod provider;
mod redact;
pub mod service;
mod url_guard;

pub use config::{
    AI_CONFIG_SCHEMA_VERSION, AiConfig, AiConfigStatus, AiExportedProfile, AiFeatureBindings,
    AiFeatureKind, AiModelProfile, AiModelProfileSummary, AiProfileExportBundle, AiProviderKind,
    AiProviderPreset, AiSecretKey, AiSecretStorageBackend, DEFAULT_AI_TIMEOUT_MS, MAX_AI_PROFILES,
    MAX_AI_TIMEOUT_MS, MAX_AVAILABLE_MODELS_PER_PROFILE, MIN_AI_TIMEOUT_MS, REDACTED_API_KEY,
    builtin_provider_presets, is_loopback_base_url, validate_remote_transport_security,
};
pub use error::AiError;
pub use guard::{
    AI_PEQ_GAIN_MAX_DB, AI_PEQ_GAIN_MIN_DB, AI_PEQ_Q_MAX, AI_PEQ_Q_MIN, AiPeqGuard,
    DIAGNOSTIC_MAX_STEPS, MASCOT_REPLY_MAX_CHARS, sanitize_consumer_text,
    sanitize_diagnostic_advice, sanitize_mascot_reply, sanitize_peq_suggestion,
    sanitize_peq_suggestion_with_limit,
};
pub use models::{
    AiAcousticContext, AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest,
    AiDiscoveredModel, AiImportProfilesResult, AiMascotInteractionKind, AiMascotMood, AiMascotPose,
    AiMascotReply, AiMascotRequest, AiModelDiscoveryResult, AiPeqBandProposal, AiPeqRequest,
    AiPeqSuggestion, AiProfileDraft, AiReplySource, FetchAiModelsRequest, SaveAiConfigRequest,
    TestAiConnectionRequest, UpsertAiProfileRequest,
};
pub use provider::{
    AiProvider, BoxFuture, OFFLINE_RULE_MODEL_ID, OfflineRuleProvider, build_google_gemini_payload,
    build_openai_responses_payload, extract_json_object, parse_anthropic_messages_content,
    parse_anthropic_models_list, parse_diagnostic_json, parse_filter_type_loose,
    parse_google_gemini_content, parse_google_gemini_models_list, parse_mascot_json,
    parse_openai_chat_content, parse_openai_models_list, parse_openai_responses_content,
    parse_peq_json, parse_peq_json_with_limit,
};
#[cfg(feature = "client")]
pub use provider::{
    AnthropicMessagesProvider, GoogleGeminiProvider, OpenAiChatCompletionsProvider,
    OpenAiResponsesProvider,
};
pub use service::AiOrchestrator;
