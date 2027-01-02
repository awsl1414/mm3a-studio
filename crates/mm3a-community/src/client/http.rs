//! 内部 HTTP 发送、SSRF/路径白名单校验、有界流式读取、HTML/Schema 漂移容错解码与平台 TLS 配置。

use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::{Method, RequestBuilder, Response, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::CommunityError;
use crate::models::ApiEnvelopeResponse;

/// HTTP 非 JSON 报错响应体摘录最大字符数。
const MAX_ERROR_BODY_PREVIEW_CHARS: usize = 240;
/// HTTP 错误响应体读取上限（64 KiB，防止上游异常 HTML/代理错误页耗尽内存）。
const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;
/// 常规社区 JSON API 响应体读取上限（4 MiB，防止畸形/超大 HTML 页面耗尽内存）。
const MAX_JSON_BODY_BYTES: usize = 4 * 1024 * 1024;
/// 单个社区 PEQ `.txt` 配置文件下载字节上限（256 KiB）。
pub(super) const MAX_PEQ_FILE_BYTES: usize = 256 * 1024;
/// 单个社区头像图片下载字节上限（512 KiB）。
pub(super) const MAX_AVATAR_BYTES: usize = 512 * 1024;
/// 单个频响 TSV 文本下载字节上限（2 MiB）。
pub(super) const MAX_FR_TSV_BYTES: usize = 2 * 1024 * 1024;
/// 允许代理下载头像与频响静态资源的官方域名白名单（强制 HTTPS 默认端口 443，防 SSRF）。
const ALLOWED_OFFICIAL_MEDIA_HOSTS: [&str; 3] = [
    "cdn.moondroplab.tech",
    "kaigai.cdn.moondroplab.tech",
    "cdn-service.moondroplab.tech",
];
/// HTTP 重定向允许的最大跳数（配合逐跳白名单校验防 Blind SSRF 与重定向死循环）。
const MAX_REDIRECT_HOPS: usize = 5;
/// 社区接口信封表示业务成功的状态码集合（`0` 与 `200`）。
const API_SUCCESS_CODES: [i64; 2] = [0, 200];

impl super::CommunityClient {
    pub(super) async fn auth_request(
        &self,
        method: Method,
        url: String,
    ) -> Result<RequestBuilder, CommunityError> {
        let now = current_unix_sec();
        let token = self.ensure_valid_access_token(now).await?;
        let mut token_header = reqwest::header::HeaderValue::from_str(&token).map_err(|_| {
            CommunityError::InvalidAuthInput {
                field: "token",
                reason: "会话令牌包含非法 HTTP 请求头字符".to_owned(),
            }
        })?;
        token_header.set_sensitive(true);
        // 官方 cdn-service 使用 `token` 请求头鉴权，同时携带标准 `Authorization: Bearer`。
        Ok(self
            .api_http
            .request(method, url)
            .bearer_auth(&token)
            .header("token", token_header))
    }

    /// 若当前已登录且存在有效会话令牌则附带鉴权头，否则静默回退匿名请求（对齐官方 Web 客户端行为）。
    pub(super) async fn optional_auth_request(
        &self,
        method: Method,
        url: String,
    ) -> RequestBuilder {
        let now = current_unix_sec();
        if let Ok(token) = self.ensure_valid_access_token(now).await
            && let Ok(mut token_header) = reqwest::header::HeaderValue::from_str(&token)
        {
            token_header.set_sensitive(true);
            self.api_http
                .request(method, url)
                .bearer_auth(&token)
                .header("token", token_header)
        } else {
            self.api_http.request(method, url)
        }
    }

    pub(super) async fn send_for_value(
        &self,
        builder: RequestBuilder,
        endpoint: &str,
    ) -> Result<Value, CommunityError> {
        let resp = self.send_json_request(builder, endpoint).await?;
        let val: Value = decode_json(resp, endpoint).await?;
        if let Some(obj) = val.as_object() {
            check_envelope_error_code(obj, endpoint)?;
        }
        Ok(val)
    }

    pub(super) async fn send_json_request(
        &self,
        builder: RequestBuilder,
        endpoint: &str,
    ) -> Result<Response, CommunityError> {
        let resp = builder
            .send()
            .await
            .map_err(|err| map_reqwest_error(err, endpoint))?;

        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }

        let retry_after_secs = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());
        let content_type = header_content_type(&resp);

        // 错误体有界读取且吞并次生读取异常，防止代理/网关 502/429 被次级 IO 错误掩盖。
        let body_text = read_bounded_error_body_lossy(resp, MAX_ERROR_BODY_BYTES).await;
        let message = extract_error_message(&body_text, content_type.as_deref(), status);
        Err(map_status_error(
            status,
            endpoint,
            retry_after_secs,
            message,
        ))
    }
}

fn header_content_type(resp: &Response) -> Option<String> {
    resp.headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_ascii_lowercase)
}

fn is_html_response(content_type: Option<&str>, body: &str) -> bool {
    if content_type.is_some_and(|ct| ct.contains("text/html") || ct.contains("application/xhtml")) {
        return true;
    }
    let trimmed = body.trim_start();
    if !trimmed.starts_with('<') {
        return false;
    }
    let prefix: String = trimmed.chars().take(64).collect();
    let lower = prefix.to_ascii_lowercase();
    lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || lower.starts_with("<head")
        || lower.starts_with("<body")
}

fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start_idx = lower.find("<title")?;
    let after_open = html.get(start_idx..)?.find('>')?;
    let content_start = start_idx + after_open + 1;
    let rest_lower = lower.get(content_start..)?;
    let end_rel = rest_lower.find("</title>")?;
    let title = html
        .get(content_start..content_start + end_rel)?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if title.is_empty() {
        None
    } else {
        Some(title.chars().take(MAX_ERROR_BODY_PREVIEW_CHARS).collect())
    }
}

async fn read_bounded_error_body_lossy(mut resp: Response, max_bytes: usize) -> String {
    let mut out = Vec::new();
    while let Ok(Some(chunk)) = resp.chunk().await {
        let remaining = max_bytes.saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        out.extend_from_slice(&chunk[..take]);
        if take < chunk.len() {
            break;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 验证并拒绝包含路径分隔符、百分号编码、首尾/内部空白、控制字符或遍历片段的动态路径参数。
pub(super) fn validate_path_segment<'a>(
    param: &'static str,
    value: &'a str,
) -> Result<&'a str, CommunityError> {
    let trimmed = value.trim();
    if trimmed != value
        || trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.contains('%')
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(CommunityError::InvalidPathSegment {
            param,
            reason: "参数为空、含首尾空白或包含非法路径/编码字符".to_owned(),
        });
    }
    Ok(trimmed)
}

/// 按 RFC 3986 对查询参数键值进行百分号编码并拼接至 URL。
pub(super) fn append_query_params(base_url: &str, params: &[(&str, String)]) -> String {
    if params.is_empty() {
        return base_url.to_owned();
    }
    let sep = if base_url.contains('?') { '&' } else { '?' };
    let encoded = params
        .iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                encode_query_component(k),
                encode_query_component(v)
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    format!("{base_url}{sep}{encoded}")
}

fn encode_query_component(input: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub(super) fn current_unix_sec() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn map_reqwest_error(err: reqwest::Error, endpoint: &str) -> CommunityError {
    if err.is_timeout() {
        CommunityError::Timeout {
            endpoint: endpoint.to_owned(),
        }
    } else if err.is_decode() {
        CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message: err.without_url().to_string(),
        }
    } else if err.is_redirect() {
        let detail = if let Some(src) = std::error::Error::source(&err) {
            src.to_string()
        } else {
            err.without_url().to_string()
        };
        CommunityError::Transport {
            endpoint: endpoint.to_owned(),
            message: format!("重定向被安全策略拦截：{detail}"),
        }
    } else {
        CommunityError::Transport {
            endpoint: endpoint.to_owned(),
            message: err.without_url().to_string(),
        }
    }
}

fn map_status_error(
    status: StatusCode,
    endpoint: &str,
    retry_after_secs: Option<u64>,
    message: String,
) -> CommunityError {
    let ep = endpoint.to_owned();
    match status {
        StatusCode::UNAUTHORIZED => CommunityError::Unauthorized {
            endpoint: ep,
            message,
        },
        StatusCode::FORBIDDEN => CommunityError::Forbidden {
            endpoint: ep,
            message,
        },
        StatusCode::NOT_FOUND => CommunityError::NotFound {
            endpoint: ep,
            message,
        },
        StatusCode::TOO_MANY_REQUESTS => CommunityError::RateLimited {
            endpoint: ep,
            retry_after_secs,
            message,
        },
        s if s.is_server_error() => CommunityError::ServerError {
            endpoint: ep,
            status: s.as_u16(),
            message,
        },
        s => CommunityError::HttpStatus {
            endpoint: ep,
            status: s.as_u16(),
            message,
        },
    }
}

pub(super) fn validate_relative_path(
    path: &str,
    param: &'static str,
) -> Result<(), CommunityError> {
    let relative = path.trim_start_matches('/');
    if relative.is_empty() {
        return Err(CommunityError::InvalidPathSegment {
            param,
            reason: "静态资源相对路径不能为空".to_owned(),
        });
    }
    for (idx, seg) in relative.split('/').enumerate() {
        if seg.is_empty() || seg == "." || seg == ".." || (idx == 0 && seg.contains(':')) {
            return Err(CommunityError::InvalidPathSegment {
                param,
                reason: "静态资源相对路径包含非法路径段或协议前缀".to_owned(),
            });
        }
    }
    Ok(())
}

pub(super) fn is_loopback_host(host: &str) -> bool {
    let normalized = host.trim_matches(|ch| ch == '[' || ch == ']');
    normalized.eq_ignore_ascii_case("localhost") || normalized == "127.0.0.1" || normalized == "::1"
}

/// 校验客户端初始化基址：禁止内嵌 `userinfo`，且非本机回环主机强制使用 `https://`。
pub(super) fn validate_client_base_url(
    field: &'static str,
    raw: &str,
) -> Result<(), CommunityError> {
    let parsed = Url::parse(raw).map_err(|err| CommunityError::ClientBuild {
        message: format!("`{field}` 不是合法 URL：{err}"),
    })?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CommunityError::ClientBuild {
            message: format!("`{field}` 不允许包含内嵌凭据（userinfo）"),
        });
    }
    let Some(host) = parsed.host_str() else {
        return Err(CommunityError::ClientBuild {
            message: format!("`{field}` 缺少有效主机名"),
        });
    };
    match parsed.scheme() {
        "https" => Ok(()),
        "http" if is_loopback_host(host) => Ok(()),
        "http" => Err(CommunityError::ClientBuild {
            message: format!("`{field}` 指向非本机回环地址 `{host}` 时必须使用 https:// 加密连接"),
        }),
        other => Err(CommunityError::ClientBuild {
            message: format!("`{field}` 不支持协议 `{other}`，仅允许 https:// 或本机回环 http://"),
        }),
    }
}

/// 构造仅放行官方静态 CDN 主机或当前 `cdn_base` 同源的严格重定向策略（防 CDN→API Blind SSRF）。
pub(super) fn build_cdn_only_redirect_policy(cdn_base: &str) -> reqwest::redirect::Policy {
    let owned_cdn_base = cdn_base.to_owned();
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() > MAX_REDIRECT_HOPS {
            return attempt.error(format!(
                "HTTP 重定向次数超过安全上限（最多 {MAX_REDIRECT_HOPS} 跳）"
            ));
        }
        if let Err(err) =
            super::presets::validate_official_cdn_parsed_url(attempt.url(), &owned_cdn_base, "file")
        {
            return attempt.error(err.to_string());
        }
        attempt.follow()
    })
}

/// 构造逐跳校验白名单的 HTTP 重定向策略（防 Blind SSRF 与重定向死循环）。
pub(super) fn build_ssrf_safe_redirect_policy(allowed_bases: &[&str]) -> reqwest::redirect::Policy {
    let parsed_bases: Vec<Url> = allowed_bases
        .iter()
        .filter_map(|raw| Url::parse(raw).ok())
        .collect();
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() > MAX_REDIRECT_HOPS {
            return attempt.error(format!(
                "HTTP 重定向次数超过安全上限（最多 {MAX_REDIRECT_HOPS} 跳）"
            ));
        }
        if let Err(reason) = validate_parsed_url_against_whitelist(attempt.url(), &parsed_bases) {
            return attempt.error(reason);
        }
        attempt.follow()
    })
}

fn validate_parsed_url_against_whitelist(
    parsed: &Url,
    allowed_bases: &[Url],
) -> Result<(), String> {
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("静态资源 URL 不允许携带内嵌凭据".to_owned());
    }
    let Some(host) = parsed.host_str() else {
        return Err("静态资源 URL 缺少主机名".to_owned());
    };
    let scheme = parsed.scheme();
    if scheme != "https" && scheme != "http" {
        return Err(format!("拒绝非 HTTP(S) 协议 `{scheme}`"));
    }
    let is_official_https = scheme == "https"
        && (parsed.port().is_none() || parsed.port() == Some(443))
        && ALLOWED_OFFICIAL_MEDIA_HOSTS
            .iter()
            .any(|allowed| host.eq_ignore_ascii_case(allowed));
    let matches_configured_base = allowed_bases.iter().any(|base| {
        let scheme_allowed = scheme == "https" || (scheme == "http" && is_loopback_host(host));
        scheme_allowed
            && base.scheme() == scheme
            && base
                .host_str()
                .is_some_and(|bh| bh.eq_ignore_ascii_case(host))
            && base.port_or_known_default() == parsed.port_or_known_default()
    });
    if !is_official_https && !matches_configured_base {
        return Err(format!("拒绝非白名单主机或端口 `{host}`（防 SSRF）"));
    }
    Ok(())
}

pub(super) fn validate_media_url_host(
    parsed: &Url,
    allowed_bases: &[&str],
    param: &'static str,
) -> Result<(), CommunityError> {
    let parsed_bases: Vec<Url> = allowed_bases
        .iter()
        .filter_map(|raw| Url::parse(raw).ok())
        .collect();
    validate_parsed_url_against_whitelist(parsed, &parsed_bases)
        .map_err(|reason| CommunityError::InvalidPathSegment { param, reason })
}

/// 分块流式读取响应体并严格执行上限，避免恶意超大响应耗尽内存。
pub(super) async fn read_bounded_response_bytes(
    mut resp: Response,
    max_bytes: usize,
    endpoint: &str,
) -> Result<Vec<u8>, CommunityError> {
    if let Some(len) = resp.content_length()
        && len > max_bytes as u64
    {
        return Err(CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message: format!("响应体积 {len} B 超过安全上限 {max_bytes} B"),
        });
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|err| map_reqwest_error(err, endpoint))?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: format!("响应体积超过安全上限 {max_bytes} B"),
            });
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn extract_error_message(
    body_text: &str,
    content_type: Option<&str>,
    status: StatusCode,
) -> String {
    if let Ok(val) = serde_json::from_str::<Value>(body_text) {
        for key in ["message", "desc", "detail"] {
            if let Some(msg) = val.get(key).and_then(Value::as_str)
                && !msg.trim().is_empty()
            {
                return msg.to_owned();
            }
        }
    }
    if is_html_response(content_type, body_text) {
        return match extract_html_title(body_text) {
            Some(title) => format!("上游返回非预期 HTML 错误页（{title}）"),
            None => "上游返回非预期 HTML 错误页".to_owned(),
        };
    }
    let trimmed = body_text.trim();
    if trimmed.is_empty() {
        status
            .canonical_reason()
            .unwrap_or("未知 HTTP 错误")
            .to_owned()
    } else {
        trimmed.chars().take(MAX_ERROR_BODY_PREVIEW_CHARS).collect()
    }
}

pub(super) async fn decode_json<T: DeserializeOwned>(
    resp: Response,
    endpoint: &str,
) -> Result<T, CommunityError> {
    let content_type = header_content_type(&resp);
    let bytes = read_bounded_response_bytes(resp, MAX_JSON_BODY_BYTES, endpoint).await?;
    let text = std::str::from_utf8(&bytes).map_err(|err| CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: format!("响应体非合法 UTF-8 JSON：{err}"),
    })?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message: "上游返回空响应体，无法解码 JSON".to_owned(),
        });
    }
    if is_html_response(content_type.as_deref(), trimmed) {
        let message = match extract_html_title(trimmed) {
            Some(title) => format!("上游返回非预期 HTML 页面（{title}）"),
            None => "上游返回非预期 HTML 页面（可能遇到维护页、网关拦截或接口变更）".to_owned(),
        };
        return Err(CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message,
        });
    }
    serde_json::from_str::<T>(trimmed).map_err(|err| CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: format!("JSON 结构或语法与预期不符：{err}"),
    })
}

/// 解码兼容线上信封 `{ code, desc, data }` 与直接 JSON 对象的响应。
pub(super) async fn decode_envelope_or_direct<T: DeserializeOwned>(
    resp: Response,
    endpoint: &str,
) -> Result<T, CommunityError> {
    let val: Value = decode_json(resp, endpoint).await?;
    extract_envelope_payload(val, endpoint)
}

/// 解码兼容 `{ code, data: [...] }`、`{ code, data: { list|rows|records|items: [...] } }` 与直接 `[...]` 的列表响应。
pub(super) async fn decode_envelope_or_direct_list<T: DeserializeOwned>(
    resp: Response,
    endpoint: &str,
) -> Result<Vec<T>, CommunityError> {
    let val: Value = decode_json(resp, endpoint).await?;
    decode_list_value(val, endpoint)
}

pub(super) fn decode_list_value<T: DeserializeOwned>(
    val: Value,
    endpoint: &str,
) -> Result<Vec<T>, CommunityError> {
    let payload = extract_envelope_payload_allow_null(val, endpoint)?;
    if payload.is_null() {
        return Ok(Vec::new());
    }
    if payload.is_array() {
        return serde_json::from_value(payload).map_err(|err| CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message: err.to_string(),
        });
    }
    for key in ["list", "rows", "records", "items"] {
        if let Some(arr) = payload.get(key).filter(|v| v.is_array()).cloned() {
            return serde_json::from_value(arr).map_err(|err| CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: err.to_string(),
            });
        }
    }
    Err(CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: "响应载荷既非 JSON 数组也未包含 list/rows/records 数组".to_owned(),
    })
}

fn check_envelope_error_code(
    obj: &serde_json::Map<String, Value>,
    endpoint: &str,
) -> Result<(), CommunityError> {
    if let Some(code) = obj.get("code").and_then(Value::as_i64)
        && !API_SUCCESS_CODES.contains(&code)
    {
        let message = obj
            .get("message")
            .or_else(|| obj.get("desc"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("服务端返回业务错误")
            .to_owned();
        return Err(CommunityError::ApiError {
            endpoint: endpoint.to_owned(),
            code,
            message,
        });
    }
    Ok(())
}

pub(super) fn extract_envelope_payload_allow_null(
    val: Value,
    endpoint: &str,
) -> Result<Value, CommunityError> {
    if let Some(obj) = val.as_object() {
        check_envelope_error_code(obj, endpoint)?;
        if obj.contains_key("data")
            && (obj.contains_key("code") || obj.contains_key("desc") || obj.contains_key("message"))
        {
            return Ok(obj.get("data").cloned().unwrap_or(Value::Null));
        }
    }
    Ok(val)
}

pub(super) fn extract_envelope_payload<T: DeserializeOwned>(
    val: Value,
    endpoint: &str,
) -> Result<T, CommunityError> {
    if let Some(obj) = val.as_object() {
        check_envelope_error_code(obj, endpoint)?;
        if obj.contains_key("data")
            && (obj.contains_key("code") || obj.contains_key("desc") || obj.contains_key("message"))
        {
            let data = obj
                .get("data")
                .cloned()
                .filter(|v| !v.is_null())
                .ok_or_else(|| CommunityError::Decode {
                    endpoint: endpoint.to_owned(),
                    message: "响应信封缺少非空 data 字段".to_owned(),
                })?;
            return serde_json::from_value(data).map_err(|err| CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: err.to_string(),
            });
        }
    }

    serde_json::from_value(val).map_err(|err| CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: err.to_string(),
    })
}

pub(super) fn unwrap_envelope<T>(
    env: ApiEnvelopeResponse<T>,
    endpoint: &str,
) -> Result<T, CommunityError> {
    if let Some(code) = env.code
        && !API_SUCCESS_CODES.contains(&code)
    {
        let message = env
            .display_message()
            .unwrap_or("服务端返回业务错误")
            .to_owned();
        return Err(CommunityError::ApiError {
            endpoint: endpoint.to_owned(),
            code,
            message,
        });
    }
    env.data.ok_or_else(|| CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: "响应信封缺少 data 字段".to_owned(),
    })
}

pub(super) fn unwrap_envelope_allow_empty_data(
    env: ApiEnvelopeResponse<Value>,
    endpoint: &str,
) -> Result<Value, CommunityError> {
    if let Some(code) = env.code
        && !API_SUCCESS_CODES.contains(&code)
    {
        let message = env
            .display_message()
            .unwrap_or("服务端返回业务错误")
            .to_owned();
        return Err(CommunityError::ApiError {
            endpoint: endpoint.to_owned(),
            code,
            message,
        });
    }
    Ok(env.data.unwrap_or(Value::Null))
}
