//! 对象安全 AI Provider 核心 Trait、异步返回类型与公共文本解析结果。

use std::future::Future;
use std::pin::Pin;

use crate::config::AiProviderKind;
use crate::error::AiError;
use crate::models::{
    AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiMascotReply,
    AiMascotRequest, AiModelDiscoveryResult, AiPeqRequest, AiPeqSuggestion,
};

/// 对象安全异步返回类型别名（对齐 `mm3a-transport::BoxFuture`）。
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 离线规则引擎模型标识。
pub const OFFLINE_RULE_MODEL_ID: &str = "mm3a-rule-v1";

pub(super) const REASONING_BUDGET_EXHAUSTED_MESSAGE: &str =
    "模型思考过程耗尽输出预算，未能生成最终回复，请换用更快的非思考模型或重试";

/// 对象安全的 AI 推理服务商抽象（支持 `Arc<dyn AiProvider>`）。
pub trait AiProvider: Send + Sync {
    fn kind(&self) -> AiProviderKind;

    fn mascot_interact<'a>(
        &'a self,
        req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>>;

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>>;

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>>;

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>>;

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>>;
}

pub(super) enum ParsedProviderText {
    Content {
        text: String,
        model_echo: Option<String>,
    },
    ReasoningBudgetExhausted {
        #[cfg_attr(not(feature = "client"), allow(dead_code))]
        model_echo: Option<String>,
    },
}

impl ParsedProviderText {
    pub(super) fn into_content_result(self) -> Result<(String, Option<String>), AiError> {
        match self {
            Self::Content { text, model_echo } => Ok((text, model_echo)),
            Self::ReasoningBudgetExhausted { .. } => Err(AiError::ProtocolDecode {
                message: REASONING_BUDGET_EXHAUSTED_MESSAGE.to_owned(),
            }),
        }
    }
}
