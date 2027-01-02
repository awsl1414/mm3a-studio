//! `OpenAI` 经典协议 Chat Completions（`POST {base}/chat/completions`, `GET {base}/models`）。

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

fn parse_openai_chat_detailed(body: &Value) -> Result<ParsedProviderText, AiError> {
    let model_echo = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let choice = body
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "OpenAI Chat 响应缺少 choices[0].message 字段".to_owned(),
        })?;
    let message = choice
        .get("message")
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "OpenAI Chat 响应缺少 choices[0].message 字段".to_owned(),
        })?;
    let finish_reason = choice.get("finish_reason").and_then(Value::as_str);

    let mut content_has_reasoning = false;
    let (content, has_content_field) = match message.get("content") {
        Some(Value::String(s)) => (s.clone(), true),
        Some(Value::Array(parts)) => {
            let mut joined = String::new();
            for part in parts {
                let part_type = part.get("type").and_then(Value::as_str);
                if matches!(part_type, Some("reasoning" | "thinking")) {
                    let has_text = part
                        .get("text")
                        .or_else(|| part.get("thinking"))
                        .or_else(|| part.get("reasoning"))
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty());
                    if has_text {
                        content_has_reasoning = true;
                    }
                    continue;
                }
                if let Some(text) = part.get("text").and_then(Value::as_str) {
                    if !joined.is_empty() {
                        joined.push('\n');
                    }
                    joined.push_str(text);
                }
            }
            (joined, true)
        }
        None | Some(Value::Null) => (String::new(), false),
        _ => {
            return Err(AiError::ProtocolDecode {
                message: "OpenAI Chat 响应缺少文本内容".to_owned(),
            });
        }
    };

    let has_reasoning_field = message
        .get("reasoning_content")
        .or_else(|| message.get("reasoning"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());
    let usage_reasoning_tokens = body
        .get("usage")
        .and_then(|u| u.get("completion_tokens_details"))
        .and_then(|d| d.get("reasoning_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let has_reasoning = content_has_reasoning || has_reasoning_field || usage_reasoning_tokens > 0;

    if content.trim().is_empty() {
        if has_reasoning || finish_reason == Some("length") {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        if !has_content_field {
            return Err(AiError::ProtocolDecode {
                message: "OpenAI Chat 响应缺少文本内容".to_owned(),
            });
        }
        return Err(AiError::ProtocolDecode {
            message: "OpenAI Chat 响应返回空内容".to_owned(),
        });
    }

    Ok(ParsedProviderText::Content {
        text: content,
        model_echo,
    })
}

/// 从 `OpenAI` 经典协议 `POST {base}/chat/completions` JSON 响应中提取文本内容与回显模型名。
pub fn parse_openai_chat_content(body: &Value) -> Result<(String, Option<String>), AiError> {
    parse_openai_chat_detailed(body)?.into_content_result()
}

/// 从 `OpenAI` 兼容 `GET {base}/models` 响应解析可用模型列表。
pub fn parse_openai_models_list(body: &Value) -> Result<Vec<AiDiscoveredModel>, AiError> {
    let items = body
        .get("data")
        .or_else(|| body.get("models"))
        .and_then(Value::as_array)
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "OpenAI 模型列表响应缺少 data 数组".to_owned(),
        })?;

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let Some(raw_id) = item
            .get("id")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if !seen.insert(raw_id.to_owned()) {
            continue;
        }
        let display_name = item
            .get("display_name")
            .or_else(|| item.get("displayName"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let owned_by = item
            .get("owned_by")
            .or_else(|| item.get("ownedBy"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        out.push(AiDiscoveredModel {
            id: raw_id.to_owned(),
            display_name,
            owned_by,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// 2. `OpenAI` 经典协议 Chat Completions Provider（`POST {base}/chat/completions`, `GET {base}/models`）。
#[cfg(feature = "client")]
pub struct OpenAiChatCompletionsProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
    timeout_ms: u64,
    api_key: AiSecretKey,
}

#[cfg(feature = "client")]
impl std::fmt::Debug for OpenAiChatCompletionsProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiChatCompletionsProvider")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "client")]
impl OpenAiChatCompletionsProvider {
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

    fn chat_url(&self) -> String {
        if self.base_url.ends_with("/chat/completions") {
            self.base_url.clone()
        } else {
            format!("{}/chat/completions", self.base_url)
        }
    }

    fn models_url(&self) -> String {
        let root = self
            .base_url
            .strip_suffix("/chat/completions")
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
        let url = self.chat_url();
        let body_with_format = serde_json::json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user }
            ],
            "temperature": temperature,
            "max_tokens": max_tokens,
            "response_format": { "type": "json_object" }
        });

        match self.post_chat(&url, &body_with_format).await {
            Ok(val) => parse_openai_chat_detailed(&val),
            Err(AiError::HttpStatus {
                status: 400,
                ref body_preview,
            }) => {
                let lower = body_preview.to_ascii_lowercase();
                let mentions_format = lower.contains("response_format");
                let mentions_temp = lower.contains("temperature");
                let mentions_max_completion =
                    lower.contains("max_completion_tokens") || lower.contains("max_tokens");
                if !(mentions_format || mentions_temp || mentions_max_completion) {
                    return Err(AiError::HttpStatus {
                        status: 400,
                        body_preview: body_preview.clone(),
                    });
                }

                // 兼容推理模型（o1/o3/gpt-5）与严格代理：移除 response_format 与不支持的 temperature，
                // 并在服务端提示时改用 max_completion_tokens。
                let mut body_plain = serde_json::json!({
                    "model": self.model,
                    "messages": [
                        { "role": "system", "content": system },
                        { "role": "user", "content": user }
                    ]
                });
                if let Some(obj) = body_plain.as_object_mut() {
                    if !mentions_temp {
                        obj.insert("temperature".to_owned(), serde_json::json!(temperature));
                    }
                    if mentions_max_completion {
                        obj.insert(
                            "max_completion_tokens".to_owned(),
                            serde_json::json!(max_tokens),
                        );
                    } else {
                        obj.insert("max_tokens".to_owned(), serde_json::json!(max_tokens));
                    }
                }
                let val = self.post_chat(&url, &body_plain).await?;
                parse_openai_chat_detailed(&val)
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

    async fn post_chat(&self, url: &str, payload: &Value) -> Result<Value, AiError> {
        let mut req = self.client.post(url).json(payload);
        if !self.api_key.is_empty() {
            req = req.bearer_auth(self.api_key.expose());
        }
        send_and_decode_json(req, self.timeout_ms, &self.api_key).await
    }
}

#[cfg(feature = "client")]
impl AiProvider for OpenAiChatCompletionsProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::OpenAiChatCompletions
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
                "OpenAI Chat 兼容服务连接正常。",
                "OpenAI Chat 兼容服务连接正常（检测到思考型模型响应）。",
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
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: self.base_url.clone(),
                models,
            })
        })
    }
}
