//! 远端 AI HTTP 客户端构建、平台 TLS 绑定与统一响应解码。

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::config::AiSecretKey;
use crate::error::AiError;
use crate::guard::sanitize_consumer_text;
use crate::models::AiConnectionTestResult;
use crate::redact::redact_secrets_in_text;

use super::types::ParsedProviderText;

const DEFAULT_USER_AGENT: &str = concat!("mm3a-studio-ai/", env!("CARGO_PKG_VERSION"));
const MAX_ERROR_BODY_PREVIEW_CHARS: usize = 240;
const MAX_SUCCESS_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;

pub(super) const MAX_TOKENS_TEST_CONNECTION: u32 = 256;
pub(super) const MAX_TOKENS_TEST_CONNECTION_RETRY: u32 = 1024;
pub(super) const MAX_TOKENS_MASCOT_INTERACT: u32 = 768;
pub(super) const MAX_TOKENS_DIAGNOSE_ISSUE: u32 = 1536;
pub(super) const MAX_TOKENS_SUGGEST_PEQ: u32 = 4096;

#[cfg(any(target_os = "android", test))]
fn build_webpki_rustls_config() -> Result<rustls::ClientConfig, AiError> {
    let provider = rustls::crypto::CryptoProvider::get_default()
        .cloned()
        .unwrap_or_else(|| std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| AiError::ClientBuild {
            message: format!("初始化 rustls TLS 协议版本失败：{err}"),
        })?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.enable_sni = true;
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(tls)
}

#[cfg(target_os = "android")]
fn configure_platform_tls(
    builder: reqwest::ClientBuilder,
) -> Result<reqwest::ClientBuilder, AiError> {
    let tls = build_webpki_rustls_config()?;
    Ok(builder.tls_backend_preconfigured(tls))
}

#[cfg(not(target_os = "android"))]
#[allow(clippy::unnecessary_wraps)]
fn configure_platform_tls(
    builder: reqwest::ClientBuilder,
) -> Result<reqwest::ClientBuilder, AiError> {
    Ok(builder)
}

const SHARED_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

static SHARED_AI_HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn build_shared_http_client() -> Result<reqwest::Client, AiError> {
    // 禁止自动跟随 HTTP 重定向，防止 `Authorization` / `x-api-key` / `x-goog-api-key` 跨主机泄漏；
    // Android 端经 `configure_platform_tls` 绑定 `webpki-roots` 根证书避免 `rustls-platform-verifier` 未初始化 panic。
    configure_platform_tls(
        reqwest::Client::builder()
            .connect_timeout(SHARED_CONNECT_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(DEFAULT_USER_AGENT),
    )?
    .build()
    .map_err(|err| AiError::ClientBuild {
        message: err.to_string(),
    })
}

/// 复用进程级懒加载 `reqwest::Client`（共享 TLS 会话、系统根证书与 HTTP/2 连接池），
/// 避免每次 AI 请求都在 Tokio 工作线程上重建 TLS `RootCertStore` 与系统代理配置。
pub(super) fn shared_http_client() -> Result<reqwest::Client, AiError> {
    if let Some(client) = SHARED_AI_HTTP_CLIENT.get() {
        return Ok(client.clone());
    }
    let built = build_shared_http_client()?;
    Ok(SHARED_AI_HTTP_CLIENT.get_or_init(|| built).clone())
}

pub(super) async fn send_and_decode_json(
    req: reqwest::RequestBuilder,
    timeout_ms: u64,
    api_key: &AiSecretKey,
) -> Result<Value, AiError> {
    let response = req
        .timeout(Duration::from_millis(timeout_ms))
        .send()
        .await
        .map_err(|err| {
            if err.is_timeout() {
                AiError::Timeout { timeout_ms }
            } else {
                AiError::Transport {
                    message: redact_secrets_in_text(&err.without_url().to_string(), Some(api_key)),
                }
            }
        })?;

    let status = response.status();
    let max_bytes = if status.is_success() {
        MAX_SUCCESS_BODY_BYTES
    } else {
        MAX_ERROR_BODY_BYTES
    };
    let body_text = read_bounded_body_text(response, max_bytes, timeout_ms, api_key).await?;

    if !status.is_success() {
        let scrubbed = redact_secrets_in_text(&body_text, Some(api_key));
        let preview = sanitize_consumer_text(&scrubbed, MAX_ERROR_BODY_PREVIEW_CHARS);
        return Err(AiError::HttpStatus {
            status: status.as_u16(),
            body_preview: preview,
        });
    }

    serde_json::from_str::<Value>(&body_text).map_err(|err| AiError::ProtocolDecode {
        message: format!("响应体不是合法 JSON：{err}"),
    })
}

async fn read_bounded_body_text(
    mut response: reqwest::Response,
    max_bytes: usize,
    timeout_ms: u64,
    api_key: &AiSecretKey,
) -> Result<String, AiError> {
    if let Some(len) = response.content_length()
        && usize::try_from(len).is_ok_and(|n| n > max_bytes)
    {
        return Err(AiError::ProtocolDecode {
            message: format!("响应体超出上限（{max_bytes} 字节）"),
        });
    }

    let mut buf = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|err| {
        if err.is_timeout() {
            AiError::Timeout { timeout_ms }
        } else {
            AiError::Transport {
                message: redact_secrets_in_text(&err.without_url().to_string(), Some(api_key)),
            }
        }
    })? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(AiError::ProtocolDecode {
                message: format!("响应体超出上限（{max_bytes} 字节）"),
            });
        }
        buf.extend_from_slice(&chunk);
    }

    String::from_utf8(buf).map_err(|_| AiError::ProtocolDecode {
        message: "响应体不是合法 UTF-8 文本".to_owned(),
    })
}

/// 统一执行连通性探活，并在检测到思考型模型耗尽预算时自动升档重试一次。
pub(super) async fn run_connection_test<F, Fut>(
    fallback_model: &str,
    ok_message: &str,
    reasoning_message: &str,
    complete: F,
) -> Result<AiConnectionTestResult, AiError>
where
    F: Fn(u32) -> Fut,
    Fut: std::future::Future<Output = Result<ParsedProviderText, AiError>>,
{
    let started = Instant::now();
    let (model_echo, reasoning_model) = match complete(MAX_TOKENS_TEST_CONNECTION).await? {
        ParsedProviderText::Content { model_echo, .. } => (model_echo, false),
        ParsedProviderText::ReasoningBudgetExhausted { model_echo } => {
            match complete(MAX_TOKENS_TEST_CONNECTION_RETRY).await {
                Ok(ParsedProviderText::Content {
                    model_echo: retry_echo,
                    ..
                }) => (retry_echo.or(model_echo), false),
                Ok(ParsedProviderText::ReasoningBudgetExhausted {
                    model_echo: retry_echo,
                }) => (retry_echo.or(model_echo), true),
                Err(_) => (model_echo, true),
            }
        }
    };
    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(AiConnectionTestResult {
        ok: true,
        latency_ms,
        model_echo: model_echo.or_else(|| Some(fallback_model.to_owned())),
        message: if reasoning_model {
            reasoning_message.to_owned()
        } else {
            ok_message.to_owned()
        },
    })
}

#[cfg(test)]
mod android_tls_tests {
    use super::*;

    #[test]
    fn webpki_android_tls_config_builds_ai_http_client_cleanly() {
        let tls =
            build_webpki_rustls_config().expect("构建 AI Android webpki-roots TLS 配置不应失败");
        assert!(tls.enable_sni, "应启用 TLS SNI");
        assert_eq!(
            tls.alpn_protocols,
            vec![b"h2".to_vec(), b"http/1.1".to_vec()],
            "应保留 HTTP/2 与 HTTP/1.1 ALPN 协商"
        );
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(DEFAULT_USER_AGENT)
            .tls_backend_preconfigured(tls)
            .build();
        assert!(
            client.is_ok(),
            "预配置 webpki-roots rustls 后端应无 panic 且成功构建 AI reqwest::Client"
        );
    }
}
