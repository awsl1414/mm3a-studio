//! `AiOrchestrator` 统一门面：配置管理、按开关路由、安全防火墙校验与透明回退标注。
//!
//! 硬件安全隔离不变量：
//! - `AiOrchestrator` 不持有任何硬件传输句柄、HID/BLE 控制器或 OTA 状态机；
//! - 每次输出（无论来自远端模型或离线规则引擎）一律经过 `AiPeqGuard` 清洗与钳位；
//! - 远端失败时绝不静默吞错：若请求未开启回退则直接透传 `AiError`；
//!   若请求允许回退，则显式返回 `source = LocalRuleFallback` 且在 `fallback_reason` 标注失败原因。

use std::sync::{Arc, RwLock};

use mm3a_protocol::constants::AUTOEQ_DEFAULT_SAMPLE_RATE_HZ;

use crate::config::{AiConfig, AiConfigStatus, AiProviderKind};
use crate::error::AiError;
use crate::guard::{
    AiPeqGuard, sanitize_consumer_text, sanitize_diagnostic_advice, sanitize_mascot_reply,
};
use crate::models::{
    AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiMascotReply,
    AiMascotRequest, AiPeqRequest, AiPeqSuggestion, AiReplySource,
};
use crate::provider::{AiProvider, OfflineRuleProvider};
#[cfg(feature = "client")]
use crate::provider::{AnthropicProvider, OpenAiCompatibleProvider};

/// AI 基座统一编排服务。
pub struct AiOrchestrator {
    config: RwLock<AiConfig>,
    custom_provider: Option<Arc<dyn AiProvider>>,
}

impl std::fmt::Debug for AiOrchestrator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cfg = self.config();
        f.debug_struct("AiOrchestrator")
            .field("config", &cfg)
            .field("has_custom_provider", &self.custom_provider.is_some())
            .finish()
    }
}

impl Default for AiOrchestrator {
    fn default() -> Self {
        Self::new(AiConfig::default())
    }
}

impl AiOrchestrator {
    pub fn new(config: AiConfig) -> Self {
        Self {
            config: RwLock::new(config),
            custom_provider: None,
        }
    }

    /// 注入自定义 `AiProvider`（供离线单元测试与契约仿真使用）。
    pub fn with_custom_provider(config: AiConfig, provider: Arc<dyn AiProvider>) -> Self {
        Self {
            config: RwLock::new(config),
            custom_provider: Some(provider),
        }
    }

    /// 读取当前配置副本（`api_key` 仍由 `AiSecretKey` 脱敏封装）。
    pub fn config(&self) -> AiConfig {
        self.config
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 返回面向 UI 的只读状态摘要（绝对不含明文 API Key）。
    pub fn status(&self) -> AiConfigStatus {
        self.config().to_status_summary()
    }

    /// 校验并更新运行时配置。
    pub fn update_config(&self, next: AiConfig) -> Result<AiConfigStatus, AiError> {
        next.validate_for_save()?;
        let summary = next.to_status_summary();
        let mut guard = self
            .config
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = next;
        Ok(summary)
    }

    /// 测试当前已配置服务商的连通性（远端启用时严格返回真实连通结果，绝不假冒离线成功）。
    pub async fn test_connection(&self) -> Result<AiConnectionTestResult, AiError> {
        let cfg = self.config();
        if !cfg.enabled || cfg.provider_kind == AiProviderKind::OfflineRule {
            return OfflineRuleProvider::new().test_connection().await;
        }
        let provider = self.resolve_remote_provider(&cfg)?;
        provider.test_connection().await
    }

    /// 桌宠智能互动：未开启远端 AI 或设为离线规则时走本地确定性引擎；
    /// 远端开启时按 `req.allow_fallback` 决定透明透传错误或显式标注回退。
    pub async fn mascot_interact(&self, req: &AiMascotRequest) -> Result<AiMascotReply, AiError> {
        let cfg = self.config();
        if !cfg.enable_mascot_chat {
            return Err(AiError::Disabled {
                capability: "mascot_chat",
            });
        }
        if !cfg.enabled || cfg.provider_kind == AiProviderKind::OfflineRule {
            return Ok(OfflineRuleProvider::generate_mascot_reply(req));
        }

        match self.resolve_remote_provider(&cfg) {
            Ok(provider) => match provider.mascot_interact(req).await {
                Ok(reply) => Ok(sanitize_mascot_reply(reply)),
                Err(err) if req.allow_fallback => {
                    let mut fallback = OfflineRuleProvider::generate_mascot_reply(req);
                    fallback.source = AiReplySource::LocalRuleFallback;
                    fallback.fallback_reason = Some(sanitize_consumer_text(&err.to_string(), 160));
                    Ok(sanitize_mascot_reply(fallback))
                }
                Err(err) => Err(err),
            },
            Err(err) if req.allow_fallback => {
                let mut fallback = OfflineRuleProvider::generate_mascot_reply(req);
                fallback.source = AiReplySource::LocalRuleFallback;
                fallback.fallback_reason = Some(sanitize_consumer_text(&err.to_string(), 160));
                Ok(sanitize_mascot_reply(fallback))
            }
            Err(err) => Err(err),
        }
    }

    /// 自然语言 8 段 PEQ 调音建议（输出必经 `AiPeqGuard` 安全钳位）。
    pub async fn suggest_peq(&self, req: &AiPeqRequest) -> Result<AiPeqSuggestion, AiError> {
        let cfg = self.config();
        if !cfg.enable_peq_assistant {
            return Err(AiError::Disabled {
                capability: "peq_assistant",
            });
        }
        if req.prompt.trim().is_empty() {
            return Err(AiError::InvalidConfig {
                field: "prompt",
                reason: "请输入想调整的听感描述".to_owned(),
            });
        }
        if !cfg.enabled || cfg.provider_kind == AiProviderKind::OfflineRule {
            return OfflineRuleProvider::generate_peq_suggestion(req);
        }

        match self.resolve_remote_provider(&cfg) {
            Ok(provider) => match provider.suggest_peq(req).await {
                Ok(suggestion) => {
                    AiPeqGuard::sanitize_peq_suggestion(suggestion, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ)
                }
                Err(err) if req.allow_fallback => {
                    let mut fallback = OfflineRuleProvider::generate_peq_suggestion(req)?;
                    fallback.source = AiReplySource::LocalRuleFallback;
                    fallback.fallback_reason = Some(sanitize_consumer_text(&err.to_string(), 160));
                    AiPeqGuard::sanitize_peq_suggestion(fallback, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ)
                }
                Err(err) => Err(err),
            },
            Err(err) if req.allow_fallback => {
                let mut fallback = OfflineRuleProvider::generate_peq_suggestion(req)?;
                fallback.source = AiReplySource::LocalRuleFallback;
                fallback.fallback_reason = Some(sanitize_consumer_text(&err.to_string(), 160));
                AiPeqGuard::sanitize_peq_suggestion(fallback, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ)
            }
            Err(err) => Err(err),
        }
    }

    /// 只读硬件与声学状态诊断解读。
    pub async fn diagnose_issue(
        &self,
        req: &AiDiagnosticRequest,
    ) -> Result<AiDiagnosticAdvice, AiError> {
        let cfg = self.config();
        if !cfg.enable_diagnostics {
            return Err(AiError::Disabled {
                capability: "diagnostics",
            });
        }
        if !cfg.enabled || cfg.provider_kind == AiProviderKind::OfflineRule {
            return Ok(OfflineRuleProvider::generate_diagnostic_advice(req));
        }

        match self.resolve_remote_provider(&cfg) {
            Ok(provider) => match provider.diagnose_issue(req).await {
                Ok(advice) => Ok(sanitize_diagnostic_advice(advice)),
                Err(err) if req.allow_fallback => {
                    let mut fallback = OfflineRuleProvider::generate_diagnostic_advice(req);
                    fallback.source = AiReplySource::LocalRuleFallback;
                    fallback.fallback_reason = Some(sanitize_consumer_text(&err.to_string(), 160));
                    Ok(sanitize_diagnostic_advice(fallback))
                }
                Err(err) => Err(err),
            },
            Err(err) if req.allow_fallback => {
                let mut fallback = OfflineRuleProvider::generate_diagnostic_advice(req);
                fallback.source = AiReplySource::LocalRuleFallback;
                fallback.fallback_reason = Some(sanitize_consumer_text(&err.to_string(), 160));
                Ok(sanitize_diagnostic_advice(fallback))
            }
            Err(err) => Err(err),
        }
    }

    fn resolve_remote_provider(&self, cfg: &AiConfig) -> Result<Arc<dyn AiProvider>, AiError> {
        if let Some(custom) = &self.custom_provider {
            return Ok(Arc::clone(custom));
        }
        match cfg.provider_kind {
            AiProviderKind::OfflineRule => Ok(Arc::new(OfflineRuleProvider::new())),
            AiProviderKind::OpenAiCompatible => {
                #[cfg(feature = "client")]
                {
                    Ok(Arc::new(OpenAiCompatibleProvider::from_config(cfg)?))
                }
                #[cfg(not(feature = "client"))]
                {
                    Err(AiError::ClientFeatureDisabled)
                }
            }
            AiProviderKind::Anthropic => {
                #[cfg(feature = "client")]
                {
                    Ok(Arc::new(AnthropicProvider::from_config(cfg)?))
                }
                #[cfg(not(feature = "client"))]
                {
                    Err(AiError::ClientFeatureDisabled)
                }
            }
        }
    }
}
