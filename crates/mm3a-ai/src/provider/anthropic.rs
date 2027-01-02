//! Anthropic Claude Messages API（`POST {base}/messages`, `GET {base}/models`）。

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

#[cfg(feature = "client")]
const ANTHROPIC_API_VERSION: &str = "2023-06-01";

fn parse_anthropic_messages_detailed(body: &Value) -> Result<ParsedProviderText, AiError> {
    let model_echo = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let blocks = body
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "Anthropic 响应缺少 content 数组".to_owned(),
        })?;

    let mut joined = String::new();
    let mut has_thinking_block = false;
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(text) = block.get("text").and_then(Value::as_str) {
                    if !joined.is_empty() {
                        joined.push('\n');
                    }
                    joined.push_str(text);
                }
            }
            Some("thinking" | "redacted_thinking") => {
                has_thinking_block = true;
            }
            _ => {}
        }
    }

    if joined.trim().is_empty() {
        let hit_max_tokens = body.get("stop_reason").and_then(Value::as_str) == Some("max_tokens");
        if has_thinking_block || hit_max_tokens {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "Anthropic 响应未包含非空 text 块".to_owned(),
        });
    }

    Ok(ParsedProviderText::Content {
        text: joined,
        model_echo,
    })
}

/// 从 Anthropic `POST {base}/messages` JSON 响应中提取文本内容与回显模型名。
pub fn parse_anthropic_messages_content(body: &Value) -> Result<(String, Option<String>), AiError> {
    parse_anthropic_messages_detailed(body)?.into_content_result()
}

/// 从 Anthropic `GET {base}/models` 响应解析可用模型列表。
pub fn parse_anthropic_models_list(body: &Value) -> Result<Vec<AiDiscoveredModel>, AiError> {
    let items =
        body.get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| AiError::ProtocolDecode {
                message: "Anthropic 模型列表响应缺少 data 数组".to_owned(),
            })?;

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let Some(raw_id) = item
            .get("id")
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
        out.push(AiDiscoveredModel {
            id: raw_id.to_owned(),
            display_name,
            owned_by: Some("anthropic".to_owned()),
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// 3. Anthropic Claude Messages API Provider（`POST {base}/messages`, `GET {base}/models`）。
#[cfg(feature = "client")]
pub struct AnthropicMessagesProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
    timeout_ms: u64,
    api_key: AiSecretKey,
}

#[cfg(feature = "client")]
impl std::fmt::Debug for AnthropicMessagesProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnthropicMessagesProvider")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "client")]
impl AnthropicMessagesProvider {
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

    fn messages_url(&self) -> String {
        if self.base_url.ends_with("/messages") {
            self.base_url.clone()
        } else if self.base_url.ends_with("/v1") {
            format!("{}/messages", self.base_url)
        } else {
            format!("{}/v1/messages", self.base_url)
        }
    }

    fn models_url(&self) -> String {
        if let Some(root) = self.base_url.strip_suffix("/messages") {
            format!("{root}/models")
        } else if self.base_url.ends_with("/v1") {
            format!("{}/models", self.base_url)
        } else {
            format!("{}/v1/models", self.base_url)
        }
    }

    async fn complete_json_detailed(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<ParsedProviderText, AiError> {
        let url = self.messages_url();
        let payload = serde_json::json!({
            "model": self.model,
            "max_tokens": max_tokens,
            "temperature": temperature,
            "system": system,
            "messages": [
                { "role": "user", "content": user }
            ]
        });

        let mut req = self
            .client
            .post(&url)
            .header("anthropic-version", ANTHROPIC_API_VERSION)
            .json(&payload);
        if !self.api_key.is_empty() {
            req = req.header("x-api-key", self.api_key.expose());
        }

        let val = send_and_decode_json(req, self.timeout_ms, &self.api_key).await?;
        parse_anthropic_messages_detailed(&val)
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
impl AiProvider for AnthropicMessagesProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::AnthropicMessages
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
                "Anthropic 服务连接正常。",
                "Anthropic 服务连接正常（检测到思考型模型响应）。",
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
            let mut req = self
                .client
                .get(&url)
                .header("anthropic-version", ANTHROPIC_API_VERSION);
            if !self.api_key.is_empty() {
                req = req.header("x-api-key", self.api_key.expose());
            }
            let val = send_and_decode_json(req, self.timeout_ms, &self.api_key).await?;
            let models = parse_anthropic_models_list(&val)?;
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::AnthropicMessages,
                base_url: self.base_url.clone(),
                models,
            })
        })
    }
}
