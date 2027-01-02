//! `AiOrchestrator` 多模型编排门面：配置库 CRUD、分场景路由、独立连通性测试、远端模型发现与安全防火墙。
//!
//! 硬件安全隔离不变量：
//! - `AiOrchestrator` 不持有任何硬件传输句柄、HID/BLE 控制器或 OTA 状态机；
//! - 每次输出（无论来自 4 大远端协议或离线规则引擎）一律经过 `AiPeqGuard` 清洗与钳位；
//! - 测试指定配置或未保存草稿绝不覆盖当前正在使用的主配置；
//! - 远端失败时绝不静默吞错：若 `allow_fallback == false` 则直接透传 `AiError`，
//!   若 `allow_fallback == true` 则显式返回 `source = LocalRuleFallback` 并标注 `fallback_reason`。

use std::sync::{Arc, RwLock};

use mm3a_protocol::constants::AUTOEQ_DEFAULT_SAMPLE_RATE_HZ;

use crate::config::{
    AiConfig, AiConfigStatus, AiFeatureKind, AiModelProfile, AiProfileExportBundle, AiSecretKey,
    DEFAULT_AI_TIMEOUT_MS,
};
use crate::error::AiError;
use crate::guard::{
    AiPeqGuard, sanitize_consumer_text, sanitize_diagnostic_advice, sanitize_mascot_reply,
};
use crate::models::{
    AiAcousticContext, AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest,
    AiImportProfilesResult, AiMascotReply, AiMascotRequest, AiModelDiscoveryResult, AiPeqRequest,
    AiPeqSuggestion, AiProfileDraft, AiReplySource, FetchAiModelsRequest, SaveAiConfigRequest,
    TestAiConnectionRequest, UpsertAiProfileRequest,
};
use crate::provider::{AiProvider, OfflineRuleProvider, build_provider};
use crate::redact::redact_secrets_in_text;

/// 调音提示词最大字符数上限（防超长粘贴导致远端 Token 暴涨或 HTTP 413）。
const MAX_AI_PROMPT_CHARS: usize = 2_000;
/// 诊断问题描述最大字符数上限。
const MAX_AI_SYMPTOM_CHARS: usize = 2_000;
/// 当前 PEQ 摘要最大字符数上限。
const MAX_AI_CURRENT_PEQ_SUMMARY_CHARS: usize = 2_000;
/// 桌宠互动用户输入最大字符数上限。
const MAX_AI_MASCOT_USER_MESSAGE_CHARS: usize = 1_000;
/// 桌宠互动上下文保留的最近台词最大条数。
const MAX_AI_MASCOT_RECENT_LINES: usize = 16;
/// 桌宠单条最近台词最大字符数上限。
const MAX_AI_MASCOT_RECENT_LINE_CHARS: usize = 200;

/// 多模型 AI 基座统一编排服务。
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
    pub fn new(mut config: AiConfig) -> Self {
        config.normalize();
        Self {
            config: RwLock::new(config),
            custom_provider: None,
        }
    }

    /// 注入自定义 `AiProvider`（供离线单元测试与契约仿真使用）。
    pub fn with_custom_provider(mut config: AiConfig, provider: Arc<dyn AiProvider>) -> Self {
        config.normalize();
        Self {
            config: RwLock::new(config),
            custom_provider: Some(provider),
        }
    }

    /// 读取当前配置副本（所有 `api_key` 仍由 `AiSecretKey` 脱敏封装）。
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

    /// 校验并替换完整运行时配置。
    pub fn update_config(&self, mut next: AiConfig) -> Result<AiConfigStatus, AiError> {
        next.normalize();
        next.validate_for_save()?;
        let summary = next.to_status_summary();
        let mut guard = self
            .config
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = next;
        Ok(summary)
    }

    /// 在单次写锁内完成读取-克隆-修改-校验-提交，杜绝并发写丢失更新（纯内存操作 < 50 µs）。
    fn mutate_config<R, F>(&self, mutator: F) -> Result<(AiConfigStatus, R), AiError>
    where
        F: FnOnce(&mut AiConfig) -> Result<R, AiError>,
    {
        let mut guard = self
            .config
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut next = guard.clone();
        let extra = mutator(&mut next)?;
        next.normalize();
        next.validate_for_save()?;
        let summary = next.to_status_summary();
        *guard = next;
        Ok((summary, extra))
    }

    /// 更新全局启用状态、主配置指针、分场景绑定与功能开关。
    pub fn save_hub_settings(&self, req: SaveAiConfigRequest) -> Result<AiConfigStatus, AiError> {
        let (status, ()) = self.mutate_config(|next| {
            next.enabled = req.enabled;
            next.active_profile_id = req.active_profile_id;
            next.feature_bindings = req.feature_bindings;
            next.enable_mascot_chat = req.enable_mascot_chat;
            next.enable_peq_assistant = req.enable_peq_assistant;
            next.enable_diagnostics = req.enable_diagnostics;
            if next.enabled
                && next.active_profile_id.is_none()
                && let Some(first) = next.profiles.first()
            {
                next.active_profile_id = Some(first.id.clone());
            }
            Ok(())
        })?;
        Ok(status)
    }

    /// 新增或更新单条模型配置（更新时未传新密钥且未勾选清除则保留原密钥）。
    pub fn upsert_profile(&self, req: UpsertAiProfileRequest) -> Result<AiConfigStatus, AiError> {
        let (status, ()) = self.mutate_config(|next| {
            let requested_id = req
                .id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);

            let existing_idx = requested_id
                .as_deref()
                .and_then(|id| next.profiles.iter().position(|p| p.id == id));

            let (resolved_id, existing_origin, prev_key, prev_test_ok, prev_latency_ms) =
                if let Some(idx) = existing_idx {
                    let existing = &next.profiles[idx];
                    (
                        existing.id.clone(),
                        Some(existing.base_url.clone()),
                        existing.api_key.clone(),
                        existing.last_test_ok,
                        existing.last_latency_ms,
                    )
                } else {
                    let id = requested_id.unwrap_or_else(|| next.next_unique_profile_id(&req.name));
                    (id, None, AiSecretKey::default(), None, None)
                };

            let candidate_base_url = req.base_url.trim().trim_end_matches('/');
            let can_inherit_key = existing_origin.as_deref().is_some_and(|old_url| {
                crate::url_guard::same_url_origin(old_url, candidate_base_url)
            });

            let next_api_key = if req.clear_api_key {
                AiSecretKey::default()
            } else if let Some(raw_key) = req.api_key {
                let trimmed = raw_key.trim();
                if trimmed.is_empty() {
                    if can_inherit_key {
                        prev_key
                    } else {
                        AiSecretKey::default()
                    }
                } else {
                    AiSecretKey::new(trimmed)
                }
            } else if can_inherit_key {
                prev_key
            } else {
                AiSecretKey::default()
            };

            let mut profile = AiModelProfile {
                id: resolved_id.clone(),
                name: req.name,
                provider_kind: req.provider_kind,
                base_url: req.base_url,
                model: req.model,
                available_models: req.available_models,
                api_key: next_api_key,
                timeout_ms: req.timeout_ms,
                last_test_ok: prev_test_ok,
                last_latency_ms: prev_latency_ms,
            };
            profile.normalize();
            profile.validate_for_save()?;

            if let Some(idx) = existing_idx {
                let changed_endpoint = next.profiles[idx].provider_kind != profile.provider_kind
                    || next.profiles[idx].base_url != profile.base_url
                    || next.profiles[idx].model != profile.model;
                if changed_endpoint {
                    profile.last_test_ok = None;
                    profile.last_latency_ms = None;
                }
                next.profiles[idx] = profile;
            } else {
                next.profiles.push(profile);
            }

            if req.set_active {
                next.enabled = true;
                next.active_profile_id = Some(resolved_id);
            }
            Ok(())
        })?;
        Ok(status)
    }

    /// 删除指定模型配置，并自动清理激活指针与分场景绑定引用。
    pub fn delete_profile(&self, profile_id: &str) -> Result<AiConfigStatus, AiError> {
        let trimmed = profile_id.trim();
        let (status, ()) = self.mutate_config(|next| {
            let Some(pos) = next.profiles.iter().position(|p| p.id == trimmed) else {
                return Err(AiError::InvalidConfig {
                    field: "profile_id",
                    reason: format!("未找到模型配置 `{trimmed}`"),
                });
            };
            next.profiles.remove(pos);
            next.feature_bindings.clear_references_to(trimmed);
            if next.active_profile_id.as_deref() == Some(trimmed) {
                if let Some(first) = next.profiles.first() {
                    next.active_profile_id = Some(first.id.clone());
                } else {
                    next.active_profile_id = None;
                    next.enabled = false;
                }
            }
            Ok(())
        })?;
        Ok(status)
    }

    /// 复制指定模型配置（保留协议、地址、模型列表与密钥，方便快速派生同账号不同模型方案）。
    pub fn duplicate_profile(&self, profile_id: &str) -> Result<AiConfigStatus, AiError> {
        let trimmed = profile_id.trim();
        let (status, ()) = self.mutate_config(|next| {
            let Some(source) = next.profile_by_id(trimmed).cloned() else {
                return Err(AiError::InvalidConfig {
                    field: "profile_id",
                    reason: format!("未找到待复制的模型配置 `{trimmed}`"),
                });
            };

            let copy_name = build_copy_name(&source.name);
            let copy_id = next.next_unique_profile_id(&copy_name);
            let mut duplicated = AiModelProfile {
                id: copy_id,
                name: copy_name,
                provider_kind: source.provider_kind,
                base_url: source.base_url,
                model: source.model,
                available_models: source.available_models,
                api_key: source.api_key,
                timeout_ms: source.timeout_ms,
                last_test_ok: None,
                last_latency_ms: None,
            };
            duplicated.normalize();
            next.profiles.push(duplicated);
            Ok(())
        })?;
        Ok(status)
    }

    /// 一键切换当前激活配置与模型（传入 `profile_id = None` 即秒切内置离线规则引擎）。
    pub fn activate_profile(
        &self,
        profile_id: Option<&str>,
        model: Option<&str>,
    ) -> Result<AiConfigStatus, AiError> {
        let target_id = profile_id.map(str::trim).filter(|s| !s.is_empty());
        let next_model = model.map(str::trim).filter(|s| !s.is_empty());
        let (status, ()) = self.mutate_config(|next| {
            let Some(id) = target_id else {
                next.enabled = false;
                next.active_profile_id = None;
                return Ok(());
            };

            let Some(profile) = next.profile_by_id_mut(id) else {
                return Err(AiError::InvalidConfig {
                    field: "profile_id",
                    reason: format!("未找到模型配置 `{id}`"),
                });
            };
            if let Some(m) = next_model {
                m.clone_into(&mut profile.model);
                profile.normalize();
            }
            next.enabled = true;
            next.active_profile_id = Some(id.to_owned());
            Ok(())
        })?;
        Ok(status)
    }

    /// 导出严格脱敏的 JSON 配置包字符串（绝不含明文 API Key）。
    pub fn export_profiles_json(&self) -> Result<String, AiError> {
        let bundle = self.config().export_profiles_bundle();
        serde_json::to_string_pretty(&bundle).map_err(|err| AiError::ProtocolDecode {
            message: format!("序列化导出配置包失败：{err}"),
        })
    }

    /// 校验并导入脱敏 JSON 配置包，自动去重。
    pub fn import_profiles_json(&self, json_text: &str) -> Result<AiImportProfilesResult, AiError> {
        let bundle: AiProfileExportBundle =
            serde_json::from_str(json_text).map_err(|err| AiError::InvalidConfig {
                field: "json_text",
                reason: format!("配置包 JSON 格式无效：{err}"),
            })?;
        let (status, (imported_count, skipped_count)) =
            self.mutate_config(|next| next.import_profiles_bundle(bundle))?;
        Ok(AiImportProfilesResult {
            imported_count,
            skipped_count,
            status,
        })
    }

    /// 独立连通性测试：支持测试当前激活配置、指定已存配置或未保存草稿，绝不覆写当前主配置。
    /// 若测试目标为已保存配置，成功后同步记录该配置的 `last_test_ok` 与 `last_latency_ms`。
    pub async fn test_connection_with(
        &self,
        req: Option<&TestAiConnectionRequest>,
    ) -> Result<(AiConnectionTestResult, Option<AiConfigStatus>), AiError> {
        let cfg = self.config();

        if let Some(draft) = req.and_then(|r| r.draft.as_ref()) {
            let profile = resolve_draft_profile(&cfg, draft);
            let provider = self.resolve_provider_for_profile(&profile)?;
            let res = provider.test_connection().await?;
            return Ok((res, None));
        }

        let target_profile_id = req
            .and_then(|r| r.profile_id.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let (target_profile, record_profile_id) = if let Some(pid) = target_profile_id {
            let profile =
                cfg.profile_by_id(pid)
                    .cloned()
                    .ok_or_else(|| AiError::InvalidConfig {
                        field: "profile_id",
                        reason: format!("未找到模型配置 `{pid}`"),
                    })?;
            (Some(profile), Some(pid.to_owned()))
        } else {
            let active = cfg.active_profile().cloned();
            let active_id = active.as_ref().map(|p| p.id.clone());
            (active, active_id)
        };

        let Some(profile) = target_profile else {
            let res = OfflineRuleProvider::new().test_connection().await?;
            return Ok((res, None));
        };

        let provider = self.resolve_provider_for_profile(&profile)?;
        match provider.test_connection().await {
            Ok(result) => {
                let updated_status = record_profile_id.as_deref().and_then(|pid| {
                    self.record_profile_test_outcome(pid, result.ok, Some(result.latency_ms))
                });
                Ok((result, updated_status))
            }
            Err(err) => {
                if let Some(pid) = record_profile_id.as_deref() {
                    let _ = self.record_profile_test_outcome(pid, false, None);
                }
                Err(err)
            }
        }
    }

    /// 快捷测试当前激活配置（保持简洁调用体验）。
    pub async fn test_connection(&self) -> Result<AiConnectionTestResult, AiError> {
        let (res, _) = self.test_connection_with(None).await?;
        Ok(res)
    }

    /// 一键从远端服务端发现/拉取模型列表（支持已存配置 ID 或编辑中临时参数）。
    pub async fn fetch_provider_models(
        &self,
        req: &FetchAiModelsRequest,
    ) -> Result<AiModelDiscoveryResult, AiError> {
        let cfg = self.config();
        let profile = resolve_discovery_profile(&cfg, req)?;
        if let Some(custom) = &self.custom_provider {
            return custom.list_models().await;
        }
        let provider = build_provider(&profile, true)?;
        provider.list_models().await
    }

    /// 桌宠智能互动：按 `AiFeatureKind::MascotChat` 路由至绑定模型或主模型；
    /// 未开启远端 AI 或无有效配置时走离线确定性引擎。
    pub async fn mascot_interact(&self, req: &AiMascotRequest) -> Result<AiMascotReply, AiError> {
        let cfg = self.config();
        if !cfg.enable_mascot_chat {
            return Err(AiError::Disabled {
                capability: "mascot_chat",
            });
        }
        let bounded = bound_mascot_request(req);
        let Some(profile) = cfg.profile_for_feature(AiFeatureKind::MascotChat).cloned() else {
            return Ok(OfflineRuleProvider::generate_mascot_reply(&bounded));
        };

        match self.resolve_provider_for_profile(&profile) {
            Ok(provider) => match provider.mascot_interact(&bounded).await {
                Ok(reply) => Ok(sanitize_mascot_reply(reply)),
                Err(err) if bounded.allow_fallback => {
                    let mut fallback = OfflineRuleProvider::generate_mascot_reply(&bounded);
                    fallback.source = AiReplySource::LocalRuleFallback;
                    fallback.fallback_reason = Some(format_fallback_reason(&err, &profile.api_key));
                    Ok(sanitize_mascot_reply(fallback))
                }
                Err(err) => Err(err),
            },
            Err(err) if bounded.allow_fallback => {
                let mut fallback = OfflineRuleProvider::generate_mascot_reply(&bounded);
                fallback.source = AiReplySource::LocalRuleFallback;
                fallback.fallback_reason = Some(format_fallback_reason(&err, &profile.api_key));
                Ok(sanitize_mascot_reply(fallback))
            }
            Err(err) => Err(err),
        }
    }

    /// 自然语言 8 段 PEQ 调音建议（按 `AiFeatureKind::PeqAssistant` 路由，输出必经 `AiPeqGuard` 安全钳位）。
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
        let bounded = bound_peq_request(req);
        let Some(profile) = cfg
            .profile_for_feature(AiFeatureKind::PeqAssistant)
            .cloned()
        else {
            return OfflineRuleProvider::generate_peq_suggestion(&bounded);
        };

        let max_bands = bounded.context.resolved_max_peq_bands();
        match self.resolve_provider_for_profile(&profile) {
            Ok(provider) => match provider.suggest_peq(&bounded).await {
                Ok(suggestion) => AiPeqGuard::sanitize_peq_suggestion_with_limit(
                    suggestion,
                    AUTOEQ_DEFAULT_SAMPLE_RATE_HZ,
                    max_bands,
                ),
                Err(err) if bounded.allow_fallback => {
                    let mut fallback = OfflineRuleProvider::generate_peq_suggestion(&bounded)?;
                    fallback.source = AiReplySource::LocalRuleFallback;
                    fallback.fallback_reason = Some(format_fallback_reason(&err, &profile.api_key));
                    AiPeqGuard::sanitize_peq_suggestion_with_limit(
                        fallback,
                        AUTOEQ_DEFAULT_SAMPLE_RATE_HZ,
                        max_bands,
                    )
                }
                Err(err) => Err(err),
            },
            Err(err) if bounded.allow_fallback => {
                let mut fallback = OfflineRuleProvider::generate_peq_suggestion(&bounded)?;
                fallback.source = AiReplySource::LocalRuleFallback;
                fallback.fallback_reason = Some(format_fallback_reason(&err, &profile.api_key));
                AiPeqGuard::sanitize_peq_suggestion_with_limit(
                    fallback,
                    AUTOEQ_DEFAULT_SAMPLE_RATE_HZ,
                    max_bands,
                )
            }
            Err(err) => Err(err),
        }
    }

    /// 只读硬件与声学状态诊断解读（按 `AiFeatureKind::Diagnostics` 路由）。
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
        if req.symptom.trim().is_empty() {
            return Err(AiError::InvalidConfig {
                field: "symptom",
                reason: "请描述遇到的异常现象或排查问题".to_owned(),
            });
        }
        let bounded = bound_diagnostic_request(req);
        let Some(profile) = cfg.profile_for_feature(AiFeatureKind::Diagnostics).cloned() else {
            return Ok(OfflineRuleProvider::generate_diagnostic_advice(&bounded));
        };

        match self.resolve_provider_for_profile(&profile) {
            Ok(provider) => match provider.diagnose_issue(&bounded).await {
                Ok(advice) => Ok(sanitize_diagnostic_advice(advice)),
                Err(err) if bounded.allow_fallback => {
                    let mut fallback = OfflineRuleProvider::generate_diagnostic_advice(&bounded);
                    fallback.source = AiReplySource::LocalRuleFallback;
                    fallback.fallback_reason = Some(format_fallback_reason(&err, &profile.api_key));
                    Ok(sanitize_diagnostic_advice(fallback))
                }
                Err(err) => Err(err),
            },
            Err(err) if bounded.allow_fallback => {
                let mut fallback = OfflineRuleProvider::generate_diagnostic_advice(&bounded);
                fallback.source = AiReplySource::LocalRuleFallback;
                fallback.fallback_reason = Some(format_fallback_reason(&err, &profile.api_key));
                Ok(sanitize_diagnostic_advice(fallback))
            }
            Err(err) => Err(err),
        }
    }

    fn record_profile_test_outcome(
        &self,
        profile_id: &str,
        ok: bool,
        latency_ms: Option<u64>,
    ) -> Option<AiConfigStatus> {
        let mut guard = self
            .config
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let profile = guard.profile_by_id_mut(profile_id)?;
        profile.last_test_ok = Some(ok);
        profile.last_latency_ms = latency_ms;
        Some(guard.to_status_summary())
    }

    fn resolve_provider_for_profile(
        &self,
        profile: &AiModelProfile,
    ) -> Result<Arc<dyn AiProvider>, AiError> {
        if let Some(custom) = &self.custom_provider {
            return Ok(Arc::clone(custom));
        }
        build_provider(profile, false)
    }
}

fn resolve_draft_profile(cfg: &AiConfig, draft: &AiProfileDraft) -> AiModelProfile {
    let candidate_base_url = draft.base_url.trim().trim_end_matches('/');
    let inherited_key = draft
        .inherit_key_from_profile_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|id| cfg.profile_by_id(id))
        .filter(|p| crate::url_guard::same_url_origin(&p.base_url, candidate_base_url))
        .map_or_default(|p| p.api_key.clone());

    let api_key = draft
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or(inherited_key, AiSecretKey::new);

    let mut profile = AiModelProfile {
        id: "draft".to_owned(),
        name: "Draft".to_owned(),
        provider_kind: draft.provider_kind,
        base_url: draft.base_url.clone(),
        model: draft.model.clone(),
        available_models: Vec::new(),
        api_key,
        timeout_ms: draft.timeout_ms,
        last_test_ok: None,
        last_latency_ms: None,
    };
    profile.normalize();
    profile
}

fn resolve_discovery_profile(
    cfg: &AiConfig,
    req: &FetchAiModelsRequest,
) -> Result<AiModelProfile, AiError> {
    let existing = req
        .profile_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|id| {
            cfg.profile_by_id(id)
                .cloned()
                .ok_or_else(|| AiError::InvalidConfig {
                    field: "profile_id",
                    reason: format!("未找到模型配置 `{id}`"),
                })
        })
        .transpose()?;

    let provider_kind = req
        .provider_kind
        .or_else(|| existing.as_ref().map(|p| p.provider_kind))
        .ok_or_else(|| AiError::InvalidConfig {
            field: "provider_kind",
            reason: "拉取远端模型列表前请指定协议类型或已保存配置".to_owned(),
        })?;

    let base_url = req
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| existing.as_ref().map(|p| p.base_url.clone()))
        .unwrap_or_default();

    let timeout_ms = req
        .timeout_ms
        .or_else(|| existing.as_ref().map(|p| p.timeout_ms))
        .unwrap_or(DEFAULT_AI_TIMEOUT_MS);

    let candidate_base_url = base_url.trim().trim_end_matches('/');
    let api_key = req
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(
            || {
                existing
                    .as_ref()
                    .filter(|p| crate::url_guard::same_url_origin(&p.base_url, candidate_base_url))
                    .map_or_else(AiSecretKey::default, |p| p.api_key.clone())
            },
            AiSecretKey::new,
        );

    let mut profile = AiModelProfile {
        id: "discovery".to_owned(),
        name: "Discovery".to_owned(),
        provider_kind,
        base_url,
        model: String::new(),
        available_models: Vec::new(),
        api_key,
        timeout_ms,
        last_test_ok: None,
        last_latency_ms: None,
    };
    profile.normalize();
    profile.validate_for_model_discovery()?;
    Ok(profile)
}

fn format_fallback_reason(err: &AiError, api_key: &AiSecretKey) -> String {
    let scrubbed = redact_secrets_in_text(&err.to_string(), Some(api_key));
    sanitize_consumer_text(&scrubbed, 160)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

fn bound_context(ctx: &AiAcousticContext) -> AiAcousticContext {
    let mut out = ctx.clone();
    out.current_peq_summary = out
        .current_peq_summary
        .as_deref()
        .map(|s| truncate_chars(s.trim(), MAX_AI_CURRENT_PEQ_SUMMARY_CHARS))
        .filter(|s| !s.is_empty());
    out
}

fn bound_mascot_request(req: &AiMascotRequest) -> AiMascotRequest {
    let skip = req
        .recent_lines
        .len()
        .saturating_sub(MAX_AI_MASCOT_RECENT_LINES);
    let recent_lines = req
        .recent_lines
        .iter()
        .skip(skip)
        .map(|line| truncate_chars(line.trim(), MAX_AI_MASCOT_RECENT_LINE_CHARS))
        .filter(|line| !line.is_empty())
        .collect();
    AiMascotRequest {
        interaction: req.interaction,
        user_message: req
            .user_message
            .as_deref()
            .map(|s| truncate_chars(s.trim(), MAX_AI_MASCOT_USER_MESSAGE_CHARS))
            .filter(|s| !s.is_empty()),
        recent_lines,
        context: bound_context(&req.context),
        allow_fallback: req.allow_fallback,
    }
}

fn bound_peq_request(req: &AiPeqRequest) -> AiPeqRequest {
    AiPeqRequest {
        prompt: truncate_chars(req.prompt.trim(), MAX_AI_PROMPT_CHARS),
        context: bound_context(&req.context),
        allow_fallback: req.allow_fallback,
    }
}

fn bound_diagnostic_request(req: &AiDiagnosticRequest) -> AiDiagnosticRequest {
    AiDiagnosticRequest {
        symptom: truncate_chars(req.symptom.trim(), MAX_AI_SYMPTOM_CHARS),
        context: bound_context(&req.context),
        allow_fallback: req.allow_fallback,
    }
}

fn build_copy_name(original: &str) -> String {
    let suffix = " (Copy)";
    let max_base_chars = 64_usize.saturating_sub(suffix.chars().count());
    let base: String = original.trim().chars().take(max_base_chars).collect();
    format!("{base}{suffix}")
}
