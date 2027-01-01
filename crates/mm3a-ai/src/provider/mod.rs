//! 对象安全 AI Provider 抽象、确定性离线规则引擎与 4 大远端 HTTP 协议正交注册入口。
//!
//! 扩展新协议只需 2 步：
//! 1. 在 `provider/` 下新增协议模块实现 [`AiProvider`]；
//! 2. 在本文件 `build_provider` 分发矩阵中增加 1 行注册。
//!
//! 安全不变量：
//! - `OfflineRuleProvider` 零网络依赖、零外部 I/O，支持 `--no-default-features` 纯离线编译；
//! - 4 大远端协议仅在启用 `client` feature 时编译，使用 `reqwest` + `rustls`；
//! - 整个 `mm3a-ai` crate 不依赖任何硬件传输/写入层。

mod anthropic;
mod gemini;
#[cfg(feature = "client")]
mod http;
mod json_extract;
mod offline;
mod openai_chat;
mod openai_responses;
#[cfg(feature = "client")]
mod prompts;
mod types;

use std::sync::Arc;

use crate::config::{AiModelProfile, AiProviderKind};
use crate::error::AiError;

#[cfg(feature = "client")]
pub use anthropic::AnthropicMessagesProvider;
pub use anthropic::{parse_anthropic_messages_content, parse_anthropic_models_list};
#[cfg(feature = "client")]
pub use gemini::GoogleGeminiProvider;
pub use gemini::{
    build_google_gemini_payload, parse_google_gemini_content, parse_google_gemini_models_list,
};
pub use json_extract::{
    extract_json_object, parse_diagnostic_json, parse_filter_type_loose, parse_mascot_json,
    parse_peq_json, parse_peq_json_with_limit,
};
pub use offline::OfflineRuleProvider;
#[cfg(feature = "client")]
pub use openai_chat::OpenAiChatCompletionsProvider;
pub use openai_chat::{parse_openai_chat_content, parse_openai_models_list};
#[cfg(feature = "client")]
pub use openai_responses::OpenAiResponsesProvider;
pub use openai_responses::{build_openai_responses_payload, parse_openai_responses_content};
pub use types::{AiProvider, BoxFuture, OFFLINE_RULE_MODEL_ID};

/// 统一按协议类型构建远端或离线 [`AiProvider`] 实例。
///
/// 新增协议只需在 `provider/` 添加实现文件并在此处补充 1 个分支。
pub(crate) fn build_provider(
    profile: &AiModelProfile,
    for_discovery: bool,
) -> Result<Arc<dyn AiProvider>, AiError> {
    match profile.provider_kind {
        AiProviderKind::OfflineRule => Ok(Arc::new(OfflineRuleProvider::new())),
        AiProviderKind::OpenAiResponses => {
            build_client_provider!(OpenAiResponsesProvider, profile, for_discovery)
        }
        AiProviderKind::OpenAiChatCompletions => {
            build_client_provider!(OpenAiChatCompletionsProvider, profile, for_discovery)
        }
        AiProviderKind::AnthropicMessages => {
            build_client_provider!(AnthropicMessagesProvider, profile, for_discovery)
        }
        AiProviderKind::GoogleGemini => {
            build_client_provider!(GoogleGeminiProvider, profile, for_discovery)
        }
    }
}

macro_rules! build_client_provider {
    ($provider:ty, $profile:expr, $for_discovery:expr) => {{
        #[cfg(feature = "client")]
        {
            let instance = if $for_discovery {
                <$provider>::from_profile_for_discovery($profile)?
            } else {
                <$provider>::from_profile($profile)?
            };
            Ok(Arc::new(instance))
        }
        #[cfg(not(feature = "client"))]
        {
            let _ = ($profile, $for_discovery);
            Err(AiError::ClientFeatureDisabled)
        }
    }};
}
use build_client_provider;
