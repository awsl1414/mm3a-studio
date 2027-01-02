//! `OpenAI` 新协议 Responses API（`POST {base}/responses`, `GET {base}/models`）。

use serde_json::Value;

use crate::error::AiError;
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
    openai_chat::parse_openai_models_list,
    prompts::{build_diagnostic_prompts, build_mascot_prompts, build_peq_prompts},
    types::{AiProvider, BoxFuture},
};

fn parse_openai_responses_detailed(body: &Value) -> Result<ParsedProviderText, AiError> {
    let model_echo = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    if let Some(direct) = body
        .get("output_text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(ParsedProviderText::Content {
            text: direct.to_owned(),
            model_echo,
        });
    }

    let is_incomplete_max_tokens = body.get("status").and_then(Value::as_str) == Some("incomplete")
        && body
            .get("incomplete_details")
            .and_then(|details| details.get("reason"))
            .and_then(Value::as_str)
            == Some("max_output_tokens");
    let usage_reasoning_tokens = body
        .get("usage")
        .and_then(|u| u.get("output_tokens_details"))
        .and_then(|d| d.get("reasoning_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let Some(output_items) = body.get("output").and_then(Value::as_array) else {
        if is_incomplete_max_tokens || usage_reasoning_tokens > 0 {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "OpenAI Responses 响应缺少 output_text 与 output 数组".to_owned(),
        });
    };

    let mut joined = String::new();
    let mut has_reasoning_item = usage_reasoning_tokens > 0;
    for item in output_items {
        if item.get("type").and_then(Value::as_str) == Some("reasoning") {
            has_reasoning_item = true;
            continue;
        }
        if let Some(parts) = item.get("content").and_then(Value::as_array) {
            for part in parts {
                let part_type = part.get("type").and_then(Value::as_str);
                if matches!(part_type, Some("reasoning" | "thinking")) {
                    has_reasoning_item = true;
                    continue;
                }
                let is_text_part = matches!(part_type, None | Some("output_text" | "text"));
                if is_text_part
                    && let Some(text) = part.get("text").and_then(Value::as_str)
                    && !text.trim().is_empty()
                {
                    if !joined.is_empty() {
                        joined.push('\n');
                    }
                    joined.push_str(text);
                }
            }
        } else if let Some(text) = item.get("text").and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            if !joined.is_empty() {
                joined.push('\n');
            }
            joined.push_str(text);
        }
    }

    if joined.trim().is_empty() {
        if has_reasoning_item || is_incomplete_max_tokens {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "OpenAI Responses 响应未包含非空输出文本".to_owned(),
        });
    }

    Ok(ParsedProviderText::Content {
        text: joined,
        model_echo,
    })
}

/// 从 `OpenAI` 新协议 `POST {base}/responses` JSON 响应中提取文本内容与回显模型名。
///
/// 同时支持顶层快捷字段 `output_text` 与标准 `output[].content[].text` 数组提取。
pub fn parse_openai_responses_content(body: &Value) -> Result<(String, Option<String>), AiError> {
    parse_openai_responses_detailed(body)?.into_content_result()
}

/// 构造 `OpenAI Responses API` 请求体（供单测与 HTTP 客户端共享）。
pub fn build_openai_responses_payload(
    model: &str,
    system: &str,
    user: &str,
    max_tokens: u32,
    temperature: f32,
    enforce_json_format: bool,
) -> Value {
    if enforce_json_format {
        serde_json::json!({
            "model": model,
            "instructions": system,
            "input": user,
            "temperature": temperature,
            "max_output_tokens": max_tokens,
            "text": { "format": { "type": "json_object" } }
        })
    } else {
        serde_json::json!({
            "model": model,
            "instructions": system,
            "input": user,
            "max_output_tokens": max_tokens
        })
    }
}

/// 1. `OpenAI` 新协议 Responses API Provider（`POST {base}/responses`, `GET {base}/models`）。
#[cfg(feature = "client")]
pub struct OpenAiResponsesProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
    timeout_ms: u64,
    api_key: AiSecretKey,
}

#[cfg(feature = "client")]
impl std::fmt::Debug for OpenAiResponsesProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiResponsesProvider")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "client")]
impl OpenAiResponsesProvider {
    pub fn from_profile(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_remote_call()?;
        Self::new_unchecked(profile)
    }

    pub fn from_profile_for_discovery(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_model_discovery()?;
        Self::new_unchecked(profile)
    }

    fn new_unchecked(profile: &AiModelProfile) -> Result<Self, AiError> {
        let client = shared_http_client()?;
        Ok(Self {
            client,
            base_url: profile.base_url.trim().trim_end_matches('/').to_owned(),
            model: profile.model.trim().to_owned(),
            timeout_ms: profile.timeout_ms,
            api_key: profile.api_key.clone(),
        })
    }

    fn responses_url(&self) -> String {
        if self.base_url.ends_with("/responses") {
            self.base_url.clone()
        } else {
            format!("{}/responses", self.base_url)
        }
    }

    fn models_url(&self) -> String {
        let root = self
            .base_url
            .strip_suffix("/responses")
            .unwrap_or(&self.base_url);
        format!("{root}/models")
    }

    async fn complete_json_detailed(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<ParsedProviderText, AiError> {
        let url = self.responses_url();
        let body_with_format = build_openai_responses_payload(
            &self.model,
            system,
            user,
            max_tokens,
            temperature,
            true,
        );

        match self.post_json(&url, &body_with_format).await {
            Ok(val) => parse_openai_responses_detailed(&val),
            Err(AiError::HttpStatus {
                status: 400,
                ref body_preview,
            }) if body_preview.to_ascii_lowercase().contains("format")
                || body_preview.to_ascii_lowercase().contains("temperature") =>
            {
                let body_plain = build_openai_responses_payload(
                    &self.model,
                    system,
                    user,
                    max_tokens,
                    temperature,
                    false,
                );
                let val = self.post_json(&url, &body_plain).await?;
                parse_openai_responses_detailed(&val)
            }
            Err(err) => Err(err),
        }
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

    async fn post_json(&self, url: &str, payload: &Value) -> Result<Value, AiError> {
        let mut req = self.client.post(url).json(payload);
        if !self.api_key.is_empty() {
            req = req.bearer_auth(self.api_key.expose());
        }
        send_and_decode_json(req, self.timeout_ms, &self.api_key).await
    }
}

#[cfg(feature = "client")]
impl AiProvider for OpenAiResponsesProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::OpenAiResponses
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
                "OpenAI Responses 服务连接正常。",
                "OpenAI Responses 服务连接正常（检测到思考型模型响应）。",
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
                req = req.bearer_auth(self.api_key.expose());
            }
            let val = send_and_decode_json(req, self.timeout_ms, &self.api_key).await?;
            let models = parse_openai_models_list(&val)?;
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::OpenAiResponses,
                base_url: self.base_url.clone(),
                models,
            })
        })
    }
}
