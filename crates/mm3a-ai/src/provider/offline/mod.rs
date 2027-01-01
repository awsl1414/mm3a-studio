//! 纯本地确定性规则引擎：不开 AI、断网或远端超时时提供 100% 离线可用体验。

mod diagnostic;
mod mascot;
mod peq;

use crate::config::AiProviderKind;
use crate::error::AiError;
use crate::models::{
    AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiDiscoveredModel,
    AiMascotReply, AiMascotRequest, AiModelDiscoveryResult, AiPeqRequest, AiPeqSuggestion,
};

use super::types::{AiProvider, BoxFuture, OFFLINE_RULE_MODEL_ID};

/// 纯本地确定性规则引擎：不开 AI、断网或远端超时时提供 100% 离线可用体验。
#[derive(Debug, Default, Clone, Copy)]
pub struct OfflineRuleProvider;

impl OfflineRuleProvider {
    pub const fn new() -> Self {
        Self
    }

    /// 同步生成桌宠互动台词与推荐姿态（零 I/O）。
    pub fn generate_mascot_reply(req: &AiMascotRequest) -> AiMascotReply {
        mascot::generate_mascot_reply(req)
    }

    /// 同步根据自然语言听感关键词生成 8 段 PEQ 建议（零 I/O，经 `AiPeqGuard` 严格钳位）。
    pub fn generate_peq_suggestion(req: &AiPeqRequest) -> Result<AiPeqSuggestion, AiError> {
        peq::generate_peq_suggestion(req)
    }

    /// 同步生成消费级只读设备状态诊断建议（零 I/O）。
    pub fn generate_diagnostic_advice(req: &AiDiagnosticRequest) -> AiDiagnosticAdvice {
        diagnostic::generate_diagnostic_advice(req)
    }
}

impl AiProvider for OfflineRuleProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::OfflineRule
    }

    fn mascot_interact<'a>(
        &'a self,
        req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>> {
        let reply = Self::generate_mascot_reply(req);
        Box::pin(async move { Ok(reply) })
    }

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>> {
        let res = Self::generate_peq_suggestion(req);
        Box::pin(async move { res })
    }

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>> {
        let advice = Self::generate_diagnostic_advice(req);
        Box::pin(async move { Ok(advice) })
    }

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>> {
        Box::pin(async {
            Ok(AiConnectionTestResult {
                ok: true,
                latency_ms: 0,
                model_echo: Some(OFFLINE_RULE_MODEL_ID.to_owned()),
                message: "本地确定性规则引擎就绪，离线模式无需网络连接。".to_owned(),
            })
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>> {
        Box::pin(async {
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::OfflineRule,
                base_url: String::new(),
                models: vec![AiDiscoveredModel {
                    id: OFFLINE_RULE_MODEL_ID.to_owned(),
                    display_name: Some("Built-in Acoustic Rule Engine".to_owned()),
                    owned_by: Some("local".to_owned()),
                }],
            })
        })
    }
}

pub(super) fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}
