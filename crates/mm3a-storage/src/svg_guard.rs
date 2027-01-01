//! 安全 SVG 静态内容校验模块。
//!
//! 按 XML 元素与属性的 `localName`（剥离任意命名空间前缀如 `x:script`、`l:href`）
//! 拦截可执行标签、内联事件属性与伪协议/字符实体混淆链接，避免绕过。

use crate::error::{StorageError, StorageResult};

/// 判断 UTF-8 文本是否以 `<svg` 根元素开头（允许前置 BOM、XML 声明与注释）。
pub(crate) fn is_svg_document(text: &str) -> bool {
    let mut s = text.trim_start_matches('\u{FEFF}').trim_start();
    loop {
        if let Some(rest) = s.strip_prefix("<?xml")
            && let Some(end) = rest.find("?>")
        {
            s = rest[end + 2..].trim_start();
            continue;
        }
        if let Some(rest) = s.strip_prefix("<!--")
            && let Some(end) = rest.find("-->")
        {
            s = rest[end + 3..].trim_start();
            continue;
        }
        break;
    }

    let lower_prefix: String = s.chars().take(5).collect::<String>().to_ascii_lowercase();
    if !lower_prefix.starts_with("<svg") {
        return false;
    }
    let after = s.as_bytes().get(4).copied();
    matches!(after, Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/'))
}

/// 校验 SVG 文档不含脚本、危险嵌入元素、内联事件或混淆伪协议。
pub(crate) fn validate_safe_svg(text: &str) -> StorageResult<()> {
    let lower = text.to_ascii_lowercase();

    for (needle, reason) in [
        ("<!entity", "SVG 禁止包含 <!ENTITY 声明"),
        ("javascript:", "SVG 禁止包含 javascript: 伪协议"),
        ("vbscript:", "SVG 禁止包含 vbscript: 伪协议"),
        ("data:text/html", "SVG 禁止包含 data:text/html 内嵌文档"),
    ] {
        if lower.contains(needle) {
            return Err(StorageError::InvalidMime {
                reason: reason.to_owned(),
            });
        }
    }

    validate_svg_elements_and_attributes(&lower)
}

fn xml_local_name(raw: &str) -> &str {
    raw.rsplit_once(':').map_or(raw, |(_, local)| local)
}

fn is_forbidden_svg_tag(local_name: &str) -> Option<&'static str> {
    match local_name {
        "script" => Some("SVG 禁止包含 <script 标签"),
        "foreignobject" => Some("SVG 禁止包含 <foreignObject 嵌入标签"),
        "iframe" => Some("SVG 禁止包含 <iframe 标签"),
        "object" => Some("SVG 禁止包含 <object 标签"),
        "embed" => Some("SVG 禁止包含 <embed 标签"),
        _ => None,
    }
}

/// 扫描 `<...>` 元素标签名与属性：剥离命名空间前缀后按 `localName` 拦截危险标签、
/// 内联事件属性 `on[a-z]+=` 以及任意命名空间 `*:href` 混淆脚本协议。
fn validate_svg_elements_and_attributes(lower_svg: &str) -> StorageResult<()> {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        i += 1;
        if i >= len {
            break;
        }

        if let Some(next_i) = skip_non_element_markup(lower_svg, i) {
            i = next_i;
            continue;
        }

        let tag_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
            i += 1;
        }
        let tag_name = &lower_svg[tag_start..i];
        if let Some(reason) = is_forbidden_svg_tag(xml_local_name(tag_name)) {
            return Err(StorageError::InvalidMime {
                reason: reason.to_owned(),
            });
        }

        while i < len {
            while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
                i += 1;
            }
            if i >= len {
                break;
            }
            if bytes[i] == b'>' {
                i += 1;
                break;
            }

            let attr_start = i;
            while i < len
                && !bytes[i].is_ascii_whitespace()
                && bytes[i] != b'='
                && bytes[i] != b'>'
                && bytes[i] != b'/'
            {
                i += 1;
            }
            let attr_name = &lower_svg[attr_start..i];
            if attr_name.is_empty() {
                i += 1;
                continue;
            }

            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= len || bytes[i] != b'=' {
                continue;
            }
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }

            let val_str = parse_svg_attr_value(lower_svg, &mut i);
            validate_svg_attribute(attr_name, val_str)?;
        }
    }

    Ok(())
}

fn skip_non_element_markup(lower_svg: &str, i: usize) -> Option<usize> {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    if bytes[i] == b'?' {
        return Some(lower_svg[i..].find("?>").map_or(len, |end| i + end + 2));
    }
    if lower_svg[i..].starts_with("!--") {
        return Some(
            lower_svg[i + 3..]
                .find("-->")
                .map_or(len, |end| i + 3 + end + 3),
        );
    }
    if bytes[i] == b'!' || bytes[i] == b'/' {
        let mut cursor = i;
        while cursor < len && bytes[cursor] != b'>' {
            cursor += 1;
        }
        return Some(if cursor < len { cursor + 1 } else { len });
    }
    None
}

fn parse_svg_attr_value<'a>(lower_svg: &'a str, i: &mut usize) -> &'a str {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    if *i < len && (bytes[*i] == b'"' || bytes[*i] == b'\'') {
        let quote = bytes[*i];
        *i += 1;
        let val_start = *i;
        while *i < len && bytes[*i] != quote {
            *i += 1;
        }
        let slice = &lower_svg[val_start..*i];
        if *i < len {
            *i += 1;
        }
        slice
    } else {
        let val_start = *i;
        while *i < len && !bytes[*i].is_ascii_whitespace() && bytes[*i] != b'>' && bytes[*i] != b'/'
        {
            *i += 1;
        }
        &lower_svg[val_start..*i]
    }
}

fn validate_svg_attribute(attr_name: &str, val_str: &str) -> StorageResult<()> {
    let local_name = xml_local_name(attr_name);
    if local_name.len() >= 3
        && local_name.starts_with("on")
        && local_name.as_bytes()[2..]
            .iter()
            .all(u8::is_ascii_alphabetic)
    {
        return Err(StorageError::InvalidMime {
            reason: "SVG 禁止包含内联事件处理属性（on*=）".to_owned(),
        });
    }

    if local_name == "href" {
        let compact: String = val_str
            .chars()
            .filter(|c| !c.is_ascii_whitespace() && !c.is_ascii_control())
            .collect();
        if compact.starts_with("javascript:")
            || compact.starts_with("vbscript:")
            || compact.starts_with("data:text/html")
            || compact.contains("&#")
        {
            return Err(StorageError::InvalidMime {
                reason: "SVG 禁止在 href/xlink:href 中包含伪协议或字符实体混淆脚本".to_owned(),
            });
        }
    }

    Ok(())
}
