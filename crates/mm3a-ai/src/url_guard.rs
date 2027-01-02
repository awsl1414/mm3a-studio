//! 远端 AI 服务地址同源比对、回环判定与模型标识路径安全校验（基于 WHATWG `url::Url` 与 `reqwest` 严格对齐）。

use url::{Host, Url};

use crate::error::AiError;

/// 从 `http://` 或 `https://` URL 中解析归一化源站元组 `(scheme, host, effective_port)`。
///
/// 借助 `url::Url` 与 `reqwest` 保持严格 WHATWG 语义一致，同时前置拒绝反斜杠、
/// 空白/控制字符、空主机、内嵌 userinfo（`@`）及非法端口，杜绝跨源凭据泄漏或回环绕过。
pub(crate) fn parse_url_origin(raw: &str) -> Option<(String, String, u16)> {
    let parsed = parse_strict_http_url(raw, false)?;
    let host = canonical_host_string(&parsed.host()?)?;
    let port = parsed.port_or_known_default()?;
    Some((parsed.scheme().to_owned(), host, port))
}

/// 判断两个 URL 是否严格同源（归一化 `(scheme, host, effective_port)` 全等）。
///
/// 任一 URL 无法解析时返回 `false`（Fail-Closed，禁止跨源或明文 HTTP 降级继承密钥）。
pub(crate) fn same_url_origin(a: &str, b: &str) -> bool {
    matches!(
        (parse_url_origin(a), parse_url_origin(b)),
        (Some(oa), Some(ob)) if oa == ob
    )
}

pub(crate) fn validate_base_url(trimmed_url: &str) -> Result<(), AiError> {
    if trimmed_url.is_empty() {
        return Ok(());
    }
    if trimmed_url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址不能包含空白字符或控制字符".to_owned(),
        });
    }
    if trimmed_url.contains('\\') {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址不允许包含反斜杠 `\\`".to_owned(),
        });
    }

    let lower = trimmed_url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址必须以 http:// 或 https:// 开头".to_owned(),
        });
    }

    let rest = if lower.starts_with("https://") {
        &trimmed_url[8..]
    } else {
        &trimmed_url[7..]
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.contains('@') {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址不允许包含内嵌凭据（userinfo `@`），请改用受限密钥输入框".to_owned(),
        });
    }

    if lower.contains("?key=") || lower.contains("&key=") || lower.contains("api_key=") {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "禁止在服务地址查询参数中拼接 API Key，请改用受限密钥输入框".to_owned(),
        });
    }
    if trimmed_url.contains('?') || trimmed_url.contains('#') {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址不能包含查询参数（`?`）或片段（`#`）".to_owned(),
        });
    }

    let parsed =
        parse_strict_http_url(trimmed_url, false).ok_or_else(|| AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址缺少有效主机名或端口格式非法".to_owned(),
        })?;
    if parsed.port() == Some(0) {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址端口不能为 0".to_owned(),
        });
    }
    Ok(())
}

/// 判断给定 URL 的目标主机是否为本机回环地址（`localhost`、`127.0.0.1`、规范化 `[::1]`）。
///
/// 严禁反斜杠 `\` 绕过；若 URL 含 userinfo（如 `http://localhost@evil.com`），只校验真实目标主机名。
pub fn is_loopback_base_url(trimmed_url: &str) -> bool {
    let Some(parsed) = parse_strict_http_url(trimmed_url, true) else {
        return false;
    };
    if parsed.port() == Some(0) {
        return false;
    }
    match parsed.host() {
        Some(Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip == std::net::Ipv4Addr::LOCALHOST,
        Some(Host::Ipv6(ip)) => ip == std::net::Ipv6Addr::LOCALHOST,
        None => false,
    }
}

/// 校验远端 AI 服务端传输地址安全性：
/// - 允许显式配置 `http://` 与 `https://`（兼容本机、局域网自建网关与自定义 HTTP 中转）；
/// - 严格拦截非 `http`/`https` 协议、反斜杠、空主机、查询参数/片段、内嵌 userinfo（`@`）及查询参数拼接 API Key。
pub fn validate_remote_transport_security(
    trimmed_url: &str,
    _has_api_key: bool,
) -> Result<(), AiError> {
    if trimmed_url.is_empty() {
        return Ok(());
    }
    validate_base_url(trimmed_url)
}

pub(crate) fn validate_model_id(model: &str) -> Result<(), AiError> {
    if model.len() > 160 {
        return Err(AiError::InvalidConfig {
            field: "model",
            reason: "模型标识长度不能超过 160 个字符".to_owned(),
        });
    }
    if model
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '?' | '#' | '\\' | '%'))
    {
        return Err(AiError::InvalidConfig {
            field: "model",
            reason: "模型标识不能包含空白字符、路径转义符（`\\`/`%`）、查询符号或控制字符"
                .to_owned(),
        });
    }
    if model.contains("..")
        || model.starts_with('/')
        || model.ends_with('/')
        || model.contains("//")
    {
        return Err(AiError::InvalidConfig {
            field: "model",
            reason: "模型标识不允许包含路径穿越片段（`..`）、首尾 `/` 或连续 `//`".to_owned(),
        });
    }
    Ok(())
}

/// 校验剥离 `models/` 前缀后的 Gemini 模型段，杜绝通过 `/` 或 `:` 穿越 `/v1beta/models/`。
#[cfg(feature = "client")]
pub(crate) fn validate_gemini_model_id(model: &str) -> Result<(), AiError> {
    if model.is_empty() {
        return Err(AiError::InvalidConfig {
            field: "model",
            reason: "Gemini 模型标识不能为空".to_owned(),
        });
    }
    validate_model_id(model)?;
    if model.contains('/') || model.contains(':') {
        return Err(AiError::InvalidConfig {
            field: "model",
            reason: "Gemini 模型标识（去除 models/ 前缀后）不能包含 `/` 或 `:`".to_owned(),
        });
    }
    Ok(())
}

fn parse_strict_http_url(raw: &str, allow_userinfo: bool) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else if lower.starts_with("http://") {
        &trimmed[7..]
    } else {
        return None;
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host_port = if allow_userinfo {
        authority.rsplit_once('@').map_or(authority, |(_, h)| h)
    } else {
        if authority.contains('@') {
            return None;
        }
        authority
    };
    if host_port.is_empty()
        || host_port
            .bytes()
            .any(|b| matches!(b, b'%' | b';' | b'<' | b'>' | b'"' | b'\'' | b'`'))
    {
        return None;
    }

    let parsed = Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    if !allow_userinfo && (!parsed.username().is_empty() || parsed.password().is_some()) {
        return None;
    }
    if parsed.port() == Some(0) {
        return None;
    }
    let host = parsed.host()?;
    if let Host::Domain(domain) = &host
        && domain.is_empty()
    {
        return None;
    }
    Some(parsed)
}

fn canonical_host_string(host: &Host<&str>) -> Option<String> {
    match host {
        Host::Domain(d) => (!d.is_empty()).then(|| d.to_ascii_lowercase()),
        Host::Ipv4(ip) => Some(ip.to_string()),
        Host::Ipv6(ip) => Some(format!("[{ip}]")),
    }
}
