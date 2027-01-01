//! 远端 AI 服务地址同源比对、回环判定与模型标识路径安全校验。

use crate::error::AiError;

/// 从 `http://` 或 `https://` URL 中解析归一化源站元组 `(scheme, host, effective_port)`。
///
/// 拒绝反斜杠、空白/控制字符、空主机、内嵌 userinfo（`@`）及非法端口，
/// 避免与 `reqwest`/WHATWG URL 解析器产生语义差异导致跨源凭据泄漏或回环绕过。
pub(crate) fn parse_url_origin(raw: &str) -> Option<(String, String, u16)> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }

    let (scheme, default_port, rest) = split_http_scheme(trimmed)?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return None;
    }

    let (host, port) = parse_host_and_port(authority, default_port)?;
    Some((scheme.to_owned(), host, port))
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
    let Some((_, default_port, rest)) = split_http_scheme(trimmed_url) else {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址必须以 http:// 或 https:// 开头".to_owned(),
        });
    };

    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.contains('@') {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址不允许包含内嵌凭据（userinfo `@`），请改用受限密钥输入框".to_owned(),
        });
    }
    if parse_host_and_port(authority, default_port).is_none() {
        return Err(AiError::InvalidConfig {
            field: "base_url",
            reason: "服务地址缺少有效主机名或端口格式非法".to_owned(),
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
    Ok(())
}

/// 判断给定 URL 的目标主机是否为本机回环地址（仅限 `localhost`、`127.0.0.1`、`[::1]`）。
///
/// 严禁反斜杠 `\` 绕过，并严格在 `['/', '\\', '?', '#']` 截断 authority；
/// 若 URL 含 userinfo（如 `http://localhost@evil.com`），只校验 `@` 之后的真实主机名。
pub fn is_loopback_base_url(trimmed_url: &str) -> bool {
    if trimmed_url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return false;
    }
    let Some((_, default_port, rest)) = split_http_scheme(trimmed_url) else {
        return false;
    };

    let authority_end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return false;
    }

    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);

    let Some((host, _port)) = parse_host_and_port(host_port, default_port) else {
        return false;
    };
    host == "localhost" || host == "127.0.0.1" || host == "[::1]"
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

fn split_http_scheme(url: &str) -> Option<(&'static str, u16, &str)> {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") {
        Some(("https", 443, url.get(8..)?))
    } else if lower.starts_with("http://") {
        Some(("http", 80, url.get(7..)?))
    } else {
        None
    }
}

fn parse_host_and_port(host_port: &str, default_port: u16) -> Option<(String, u16)> {
    if host_port.is_empty() {
        return None;
    }

    if host_port.starts_with('[') {
        let close_idx = host_port.find(']')?;
        let ipv6_inner = &host_port[1..close_idx];
        if ipv6_inner.is_empty()
            || !ipv6_inner
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        {
            return None;
        }
        let after_bracket = &host_port[close_idx + 1..];
        let port = if after_bracket.is_empty() {
            default_port
        } else {
            parse_port(after_bracket.strip_prefix(':')?)?
        };
        return Some((host_port[..=close_idx].to_ascii_lowercase(), port));
    }

    let (host, port) = match host_port.split_once(':') {
        Some((h, p)) => (h, parse_port(p)?),
        None => (host_port, default_port),
    };
    if host.is_empty() || host.contains(':') || host.contains('[') || host.contains(']') {
        return None;
    }
    Some((host.to_ascii_lowercase(), port))
}

fn parse_port(raw: &str) -> Option<u16> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port = raw.parse::<u16>().ok()?;
    (port > 0).then_some(port)
}
