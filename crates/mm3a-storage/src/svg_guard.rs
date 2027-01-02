//! 安全 SVG 静态内容校验模块。
//!
//! 按 XML 元素与属性的 `localName`（剥离任意命名空间前缀如 `x:script`、`l:href`）
//! 拦截可执行标签、内联事件属性与伪协议/字符实体混淆链接，避免绕过。

use crate::error::{StorageError, StorageResult};

/// 判断 UTF-8 文本是否以 `<svg` 根元素开头（允许前置 BOM、单条 `<?xml ...?>` 声明与完整注释）。
pub(crate) fn is_svg_document(text: &str) -> bool {
    let mut s = text.trim_start_matches('\u{FEFF}').trim_start();
    let mut seen_xml_decl = false;
    loop {
        if !seen_xml_decl
            && let Some(rest) = s.strip_prefix("<?xml")
            && rest.as_bytes().first().is_some_and(u8::is_ascii_whitespace)
            && let Some(end) = rest.find("?>")
        {
            seen_xml_decl = true;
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

/// 校验 SVG 文档不含脚本、动画注入、外链引用、畸形标记、内联事件或混淆伪协议（Fail-Closed）。
pub(crate) fn validate_safe_svg(text: &str) -> StorageResult<()> {
    let lower = text.trim_start_matches('\u{FEFF}').to_ascii_lowercase();

    for (needle, reason) in [
        ("<!entity", "SVG 禁止包含 <!ENTITY 声明"),
        ("<!doctype", "SVG 禁止包含 <!DOCTYPE 声明"),
        ("<![cdata[", "SVG 禁止包含 <![CDATA[ 片段"),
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
        "set" | "animate" | "animatemotion" | "animatetransform" | "animatecolor" | "mpath"
        | "discard" => Some("SVG 禁止包含 SMIL 动画元素"),
        "style" => Some("SVG 禁止包含 <style 样式表标签"),
        "handler" | "listener" => Some("SVG 禁止包含事件处理器标签"),
        "use" => Some("SVG 禁止包含 <use 外部/循环引用标签"),
        "feimage" | "image" => Some("SVG 禁止包含外部图像引用标签（<image>/<feImage>）"),
        "audio" | "video" | "canvas" | "applet" | "link" | "meta" | "base" | "form" => {
            Some("SVG 禁止包含非静态矢量嵌入标签")
        }
        _ => None,
    }
}

/// 扫描 `<...>` 元素标签名与属性：剥离命名空间前缀后按 `localName` 拦截危险标签、
/// 未闭合注释/处理指令、内联事件属性 `on[a-z]+=` 以及非本地片段 `*:href`/外部 `url(...)`。
fn validate_svg_elements_and_attributes(lower_svg: &str) -> StorageResult<()> {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut seen_xml_decl = false;
    let mut seen_element = false;
    let mut seen_svg_root = false;

    while i < len {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        i += 1;
        if i >= len {
            return Err(StorageError::InvalidMime {
                reason: "SVG 包含未闭合的 `<` 标签标记".to_owned(),
            });
        }

        if let Some(next_i) =
            skip_non_element_markup(lower_svg, i, &mut seen_xml_decl, seen_element)?
        {
            i = next_i;
            continue;
        }

        let tag_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
            i += 1;
        }
        let tag_name = &lower_svg[tag_start..i];
        let local_tag = xml_local_name(tag_name);
        if local_tag.is_empty() {
            return Err(StorageError::InvalidMime {
                reason: "SVG 包含空标签名".to_owned(),
            });
        }
        if let Some(reason) = is_forbidden_svg_tag(local_tag) {
            return Err(StorageError::InvalidMime {
                reason: reason.to_owned(),
            });
        }
        if !seen_element && local_tag == "svg" {
            seen_svg_root = true;
        }
        seen_element = true;

        let mut tag_closed = false;
        while i < len {
            while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
                i += 1;
            }
            if i >= len {
                break;
            }
            if bytes[i] == b'>' {
                i += 1;
                tag_closed = true;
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
                validate_svg_attribute(attr_name, "")?;
                continue;
            }
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }

            let val_str = parse_svg_attr_value(lower_svg, &mut i)?;
            validate_svg_attribute(attr_name, val_str)?;
        }

        if !tag_closed {
            return Err(StorageError::InvalidMime {
                reason: "SVG 包含未闭合的元素起始标签".to_owned(),
            });
        }
    }

    if !seen_svg_root {
        return Err(StorageError::InvalidMime {
            reason: "SVG 文档缺少合法的 <svg> 根元素".to_owned(),
        });
    }

    Ok(())
}

fn skip_non_element_markup(
    lower_svg: &str,
    i: usize,
    seen_xml_decl: &mut bool,
    seen_element: bool,
) -> StorageResult<Option<usize>> {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    if bytes[i] == b'?' {
        let Some(end) = lower_svg[i..].find("?>") else {
            return Err(StorageError::InvalidMime {
                reason: "SVG 包含未闭合的处理指令（<?...?>）".to_owned(),
            });
        };
        let pi_body = &lower_svg[i + 1..i + end];
        let is_leading_xml_decl = !seen_element
            && !*seen_xml_decl
            && pi_body
                .strip_prefix("xml")
                .is_some_and(|rest| rest.as_bytes().first().is_some_and(u8::is_ascii_whitespace));
        if !is_leading_xml_decl || pi_body.contains("&#") {
            return Err(StorageError::InvalidMime {
                reason: "SVG 仅允许文件开头单条标准 <?xml ...?> 声明，禁止其他处理指令".to_owned(),
            });
        }
        *seen_xml_decl = true;
        return Ok(Some(i + end + 2));
    }
    if lower_svg[i..].starts_with("!--") {
        let Some(end) = lower_svg[i + 3..].find("-->") else {
            return Err(StorageError::InvalidMime {
                reason: "SVG 禁止包含未闭合的 XML 注释".to_owned(),
            });
        };
        return Ok(Some(i + 3 + end + 3));
    }
    if bytes[i] == b'!' {
        return Err(StorageError::InvalidMime {
            reason: "SVG 禁止包含 <!DOCTYPE / <!ENTITY / <![CDATA[ 等 XML 声明".to_owned(),
        });
    }
    if bytes[i] == b'/' {
        let mut cursor = i + 1;
        while cursor < len && bytes[cursor] != b'>' {
            cursor += 1;
        }
        if cursor >= len {
            return Err(StorageError::InvalidMime {
                reason: "SVG 包含未闭合的结束标签".to_owned(),
            });
        }
        let closing_tag = lower_svg[i + 1..cursor].trim();
        if let Some(reason) = is_forbidden_svg_tag(xml_local_name(closing_tag)) {
            return Err(StorageError::InvalidMime {
                reason: reason.to_owned(),
            });
        }
        return Ok(Some(cursor + 1));
    }
    Ok(None)
}

fn parse_svg_attr_value<'a>(lower_svg: &'a str, i: &mut usize) -> StorageResult<&'a str> {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    if *i < len && (bytes[*i] == b'"' || bytes[*i] == b'\'') {
        let quote = bytes[*i];
        *i += 1;
        let val_start = *i;
        while *i < len && bytes[*i] != quote {
            *i += 1;
        }
        if *i >= len {
            return Err(StorageError::InvalidMime {
                reason: "SVG 属性值引号未闭合".to_owned(),
            });
        }
        let slice = &lower_svg[val_start..*i];
        *i += 1;
        Ok(slice)
    } else {
        let val_start = *i;
        while *i < len && !bytes[*i].is_ascii_whitespace() && bytes[*i] != b'>' && bytes[*i] != b'/'
        {
            *i += 1;
        }
        Ok(&lower_svg[val_start..*i])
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

    if matches!(local_name, "src" | "action" | "formaction") {
        return Err(StorageError::InvalidMime {
            reason: format!("SVG 禁止包含外部资源或提交属性（{local_name}）"),
        });
    }

    let compact: String = val_str
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_ascii_control())
        .collect();

    if local_name == "href" {
        if val_str.contains('&') || val_str.chars().any(|c| c.is_ascii_control()) {
            return Err(StorageError::InvalidMime {
                reason: "SVG 禁止在 href/xlink:href 中使用实体编码或控制字符".to_owned(),
            });
        }
        let trimmed = val_str.trim();
        if !trimmed.starts_with('#') || trimmed.chars().any(|c| c.is_ascii_whitespace()) {
            return Err(StorageError::InvalidMime {
                reason: "SVG 的 href/xlink:href 仅允许本地片段引用（#id），禁止外链与伪协议"
                    .to_owned(),
            });
        }
        return Ok(());
    }

    if compact.contains("javascript:")
        || compact.contains("vbscript:")
        || compact.contains("data:text/")
        || compact.contains("data:image/svg")
        || compact.contains("data:application/")
    {
        return Err(StorageError::InvalidMime {
            reason: "SVG 属性值禁止包含可执行伪协议或内嵌文档 URI".to_owned(),
        });
    }

    if local_name == "style" || compact.contains("url(") || compact.contains("@import") {
        validate_svg_style_or_url_value(val_str, &compact)?;
    }

    Ok(())
}

fn validate_svg_style_or_url_value(raw_val: &str, compact: &str) -> StorageResult<()> {
    if raw_val.contains('&')
        || compact.contains("@import")
        || compact.contains("expression(")
        || compact.contains("data:")
    {
        return Err(StorageError::InvalidMime {
            reason: "SVG 样式或 url() 引用禁止包含 @import、实体混淆或外部数据 URI".to_owned(),
        });
    }
    let mut rest = compact;
    while let Some(pos) = rest.find("url(") {
        let after = &rest[pos + 4..];
        let Some(end) = after.find(')') else {
            return Err(StorageError::InvalidMime {
                reason: "SVG 包含未闭合的 url(...) 引用".to_owned(),
            });
        };
        let target = after[..end].trim_matches(|c| c == '"' || c == '\'');
        if !target.starts_with('#') {
            return Err(StorageError::InvalidMime {
                reason: "SVG 的 url(...) 仅允许本地片段引用（url(#id)）".to_owned(),
            });
        }
        rest = &after[end + 1..];
    }
    Ok(())
}
