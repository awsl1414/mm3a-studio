//! 上游错误响应与降级诊断文案中的敏感密钥/令牌脱敏器。
//!
//! 防止 `OpenAI` / Anthropic / Google Gemini / 各类中转代理（`OneAPI` / `LiteLLM` / 反向代理）
//! 在 HTTP 4xx/5xx 错误体中回显 API Key、`Authorization: Bearer` 或专有鉴权头，
//! 经 `AiError::HttpStatus` / `fallback_reason` 泄露至前端 UI 或命令跟踪日志。

use crate::config::{AiSecretKey, REDACTED_API_KEY};

/// 识别并抹除文本中的已知密钥明文、`Bearer` 令牌、鉴权头回显与主流云厂商密钥前缀。
pub(crate) fn redact_secrets_in_text(raw: &str, api_key: Option<&AiSecretKey>) -> String {
    let mut text = raw.to_owned();

    if let Some(secret) = api_key {
        let exposed = secret.expose();
        if !exposed.is_empty() {
            text = text.replace(exposed, REDACTED_API_KEY);
            let trimmed = exposed.trim();
            if !trimmed.is_empty() && trimmed != exposed {
                text = text.replace(trimmed, REDACTED_API_KEY);
            }
        }
    }

    text = scrub_labeled_secrets(&text);
    scrub_prefixed_keys(&text)
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+' | b'/' | b'=' | b':')
}

/// 抹除 `Bearer <tok>`、`x-api-key: <tok>`、`x-goog-api-key: <tok>`、`authorization: <tok>`、
/// `api_key=<tok>`、`key=<tok>` 等带标签的凭据回显（ASCII 大小写不敏感）。
fn scrub_labeled_secrets(input: &str) -> String {
    const LABELS: [&str; 6] = [
        "bearer ",
        "x-api-key:",
        "x-goog-api-key:",
        "authorization:",
        "api_key=",
        "key=",
    ];

    let lower = input.to_ascii_lowercase();
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0_usize;

    while cursor < input.len() {
        let rest_lower = &lower[cursor..];
        let matched = LABELS.iter().find_map(|label| {
            if !rest_lower.starts_with(label) {
                return None;
            }
            // 避免把 `monkey=`、`primary_key=` 等普通单词后缀误判为 `key=`。
            if (*label == "key=" || *label == "api_key=" || *label == "bearer ")
                && cursor > 0
                && (bytes[cursor - 1].is_ascii_alphanumeric() || bytes[cursor - 1] == b'_')
            {
                return None;
            }
            Some(*label)
        });

        let Some(label) = matched else {
            let Some(ch) = input[cursor..].chars().next() else {
                break;
            };
            out.push(ch);
            cursor += ch.len_utf8();
            continue;
        };

        let label_end = cursor + label.len();
        out.push_str(&input[cursor..label_end]);

        let mut val_start = label_end;
        while val_start < bytes.len()
            && matches!(bytes[val_start], b' ' | b'\t' | b'"' | b'\'' | b'`')
        {
            out.push(char::from(bytes[val_start]));
            val_start += 1;
        }

        // 若 `Authorization: Bearer <token>` 嵌套出现，保留 `Bearer ` 标签后再抹除令牌本体。
        if label == "authorization:" && lower[val_start..].starts_with("bearer ") {
            let bearer_end = val_start + "bearer ".len();
            out.push_str(&input[val_start..bearer_end]);
            val_start = bearer_end;
            while val_start < bytes.len() && matches!(bytes[val_start], b' ' | b'\t') {
                out.push(char::from(bytes[val_start]));
                val_start += 1;
            }
        }

        let mut val_end = val_start;
        while val_end < bytes.len() && is_token_char(bytes[val_end]) {
            val_end += 1;
        }

        if val_end > val_start {
            out.push_str(REDACTED_API_KEY);
            cursor = val_end;
        } else {
            cursor = val_start;
        }
    }

    out
}

/// 抹除无标签直接回显的主流云端密钥字面量（`sk-...` / `AIza...` / `gsk_...` / `xai-...` / `hf_...`）。
fn scrub_prefixed_keys(input: &str) -> String {
    const PREFIXES: [(&str, usize); 5] = [
        ("sk-", 10),
        ("AIza", 16),
        ("gsk_", 12),
        ("xai-", 12),
        ("hf_", 12),
    ];

    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0_usize;

    while cursor < input.len() {
        let rest = &input[cursor..];
        let matched = PREFIXES.iter().find_map(|(prefix, min_len)| {
            if !rest.starts_with(prefix) {
                return None;
            }
            if cursor > 0
                && (bytes[cursor - 1].is_ascii_alphanumeric() || bytes[cursor - 1] == b'_')
            {
                return None;
            }
            let mut end = cursor + prefix.len();
            while end < bytes.len() && is_key_literal_char(bytes[end]) {
                end += 1;
            }
            let total_len = end - cursor;
            (total_len >= *min_len).then_some(end)
        });

        if let Some(end) = matched {
            out.push_str(REDACTED_API_KEY);
            cursor = end;
        } else {
            let Some(ch) = rest.chars().next() else {
                break;
            };
            out.push(ch);
            cursor += ch.len_utf8();
        }
    }

    out
}

fn is_key_literal_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')
}
