//! Google Gemini API（`POST {base}/models/{model}:generateContent`, `GET {base}/models`）。
//!
//! 安全红线：API Key 严格通过 `x-goog-api-key` HTTP Header 发送，绝不拼入 URL query string。

use std::collections::HashSet;

use serde_json::Value;

use crate::error::AiError;
use crate::models::AiDiscoveredModel;
#[cfg(feature = "client")]
use crate::{
    config::{AiModelProfile, AiProviderKind, AiSecretKey},
    models::{
        AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiMascotReply,
        AiMascotRequest, AiModelDiscoveryResult, AiPeqRequest, AiPeqSuggestion, AiReplySource,
    },
};

use super::types::ParsedProviderText;
#[cfg(feature = "client")]
use super::{
    http::{
        MAX_TOKENS_DIAGNOSE_ISSUE, MAX_TOKENS_MASCOT_INTERACT, MAX_TOKENS_SUGGEST_PEQ,
        run_connection_test, send_and_decode_json, shared_http_client,
    },
    json_extract::{parse_diagnostic_json, parse_mascot_json, parse_peq_json_with_limit},
    prompts::{build_diagnostic_prompts, build_mascot_prompts, build_peq_prompts},
    types::{AiProvider, BoxFuture},
};

fn parse_google_gemini_detailed(body: &Value) -> Result<ParsedProviderText, AiError> {
    let model_echo = body
        .get("modelVersion")
        .or_else(|| body.get("model"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.strip_prefix("models/").unwrap_or(s).to_owned());

    let candidate = body
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "Google Gemini 响应缺少 candidates[0].content.parts 字段".to_owned(),
        })?;
    let finish_reason = candidate.get("finishReason").and_then(Value::as_str);
    let thoughts_token_count = body
        .get("usageMetadata")
        .and_then(|u| u.get("thoughtsTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let Some(parts) = candidate
        .get("content")
        .and_then(|content| content.get("parts"))
        .and_then(Value::as_array)
    else {
        if finish_reason == Some("MAX_TOKENS") || thoughts_token_count > 0 {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "Google Gemini 响应缺少 candidates[0].content.parts 字段".to_owned(),
        });
    };

    let mut answer_parts = String::new();
    let mut has_thought_parts = thoughts_token_count > 0;
    for part in parts {
        if let Some(text) = part.get("text").and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            if part.get("thought").and_then(Value::as_bool) == Some(true) {
                has_thought_parts = true;
            } else {
                if !answer_parts.is_empty() {
                    answer_parts.push('\n');
                }
                answer_parts.push_str(text);
            }
        }
    }

    if answer_parts.trim().is_empty() {
        if has_thought_parts || finish_reason == Some("MAX_TOKENS") {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "Google Gemini 响应未包含非空文本内容".to_owned(),
        });
    }

    Ok(ParsedProviderText::Content {
        text: answer_parts,
        model_echo,
    })
}

/// 从 Google Gemini `POST {base}/models/{model}:generateContent` JSON 响应中提取文本内容与模型版本。
pub fn parse_google_gemini_content(body: &Value) -> Result<(String, Option<String>), AiError> {
    parse_google_gemini_detailed(body)?.into_content_result()
}

/// 从 Google Gemini `GET {base}/models` 响应解析可用模型列表：
/// 严格过滤 `supportedGenerationMethods` 包含 `generateContent` 的条目并剥离 `models/` 前缀。
pub fn parse_google_gemini_models_list(body: &Value) -> Result<Vec<AiDiscoveredModel>, AiError> {
    let items = body
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "Google Gemini 模型列表响应缺少 models 数组".to_owned(),
        })?;

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let supports_generate = item
            .get("supportedGenerationMethods")
            .and_then(Value::as_array)
            .is_some_and(|methods| {
                methods
                    .iter()
                    .any(|m| m.as_str() == Some("generateContent"))
            });
        if !supports_generate {
            continue;
        }
        let Some(raw_name) = item
            .get("name")
            .or_else(|| item.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let stripped = raw_name.strip_prefix("models/").unwrap_or(raw_name).trim();
        if stripped.is_empty() || !seen.insert(stripped.to_owned()) {
            continue;
        }
        let display_name = item
            .get("displayName")
            .or_else(|| item.get("display_name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        out.push(AiDiscoveredModel {
            id: stripped.to_owned(),
            display_name,
            owned_by: Some("google".to_owned()),
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// 构造 `Google Gemini` `generateContent` 请求体（供单测与 HTTP 客户端共享）。
pub fn build_google_gemini_payload(
    system: &str,
    user: &str,
    max_tokens: u32,
    temperature: f32,
) -> Value {
    serde_json::json!({
        "systemInstruction": {
            "parts": [{ "text": system }]
        },
        "contents": [
            {
                "role": "user",
                "parts": [{ "text": user }]
            }
        ],
        "generationConfig": {
            "temperature": temperature,
            "maxOutputTokens": max_tokens,
            "responseMimeType": "application/json"
        }
    })
}

/// 4. Google Gemini API Provider（`POST {base}/models/{model}:generateContent`, `GET {base}/models`）。
#[cfg(feature = "client")]
pub struct GoogleGeminiProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
    timeout_ms: u64,
    api_key: AiSecretKey,
}

#[cfg(feature = "client")]
impl std::fmt::Debug for GoogleGeminiProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleGeminiProvider")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "client")]
impl GoogleGeminiProvider {
    pub fn from_profile(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_remote_call()?;
        Self::new_unchecked(profile)
    }

    pub fn from_profile_for_discovery(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_model_discovery()?;
        Self::new_unchecked(profile)
    }

    fn new_unchecked(profile: &AiModelProfile) -> Result<Self, AiError> {
        let model = profile
            .model
            .trim()
            .strip_prefix("models/")
            .unwrap_or(profile.model.trim())
            .to_owned();
        if !model.is_empty() {
            crate::url_guard::validate_gemini_model_id(&model)?;
        }
        let client = shared_http_client()?;
        Ok(Self {
            client,
            base_url: profile.base_url.trim().trim_end_matches('/').to_owned(),
            model,
            timeout_ms: profile.timeout_ms,
            api_key: profile.api_key.clone(),
        })
    }

    fn generate_content_url(&self) -> String {
        let root = self
            .base_url
            .strip_suffix("/models")
            .unwrap_or(&self.base_url);
        format!("{root}/models/{}:generateContent", self.model)
    }

    fn models_url(&self) -> String {
        if self.base_url.ends_with("/models") {
            self.base_url.clone()
        } else {
            format!("{}/models", self.base_url)
        }
    }

    async fn complete_json_detailed(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<ParsedProviderText, AiError> {
        let url = self.generate_content_url();
        let payload = build_google_gemini_payload(system, user, max_tokens, temperature);
        let mut req = self.client.post(&url).json(&payload);
        if !self.api_key.is_empty() {
            // 严禁把 API Key 放入 query string，防止代理/服务端访问日志泄漏密钥。
            req = req.header("x-goog-api-key", self.api_key.expose());
        }
        let val = send_and_decode_json(req, self.timeout_ms, &self.api_key).await?;
        parse_google_gemini_detailed(&val)
    }

    async fn complete_json(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<(String, Option<String>), AiError> {
        self.complete_json_detailed(system, user, max_tokens, temperature)
            .await?
            .into_content_result()
    }
}

#[cfg(feature = "client")]
impl AiProvider for GoogleGeminiProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::GoogleGemini
    }

    fn mascot_interact<'a>(
        &'a self,
        req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>> {
        Box::pin(async move {
            let (system, user) = build_mascot_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_MASCOT_INTERACT, 0.7)
                .await?;
            parse_mascot_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>> {
        Box::pin(async move {
            let (system, user) = build_peq_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_SUGGEST_PEQ, 0.35)
                .await?;
            parse_peq_json_with_limit(
                &content,
                AiReplySource::RemoteLlm,
                req.context.resolved_max_peq_bands(),
            )
        })
    }

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>> {
        Box::pin(async move {
            let (system, user) = build_diagnostic_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_DIAGNOSE_ISSUE, 0.2)
                .await?;
            parse_diagnostic_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>> {
        Box::pin(async move {
            run_connection_test(
                &self.model,
                "Google Gemini 服务连接正常。",
                "Google Gemini 服务连接正常（检测到思考型模型响应）。",
                |max_tokens| {
                    self.complete_json_detailed(
                        "Return strictly JSON {\"ok\":true}.",
                        "ping",
                        max_tokens,
                        0.0,
                    )
                },
            )
            .await
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>> {
        Box::pin(async move {
            let url = self.models_url();
            let mut req = self.client.get(&url);
            if !self.api_key.is_empty() {
                req = req.header("x-goog-api-key", self.api_key.expose());
            }
            let val = send_and_decode_json(req, self.timeout_ms, &self.api_key).await?;
            let models = parse_google_gemini_models_list(&val)?;
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::GoogleGemini,
                base_url: self.base_url.clone(),
                models,
            })
        })
    }
}
