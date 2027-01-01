//! 参考频响曲线目录、头像安全代理与 TSV 目标曲线拉取接口。

use reqwest::{Method, Url};
use serde_json::Value;

use crate::error::CommunityError;
use crate::models::{FrequencyResponseCurve, ReferenceCurveCatalogItem, SpeakerTargetCurveId};
use crate::region::resolve_cdn_url;

use super::CommunityClient;
use super::http::{
    MAX_AVATAR_BYTES, MAX_FR_TSV_BYTES, decode_envelope_or_direct_list,
    read_bounded_response_bytes, validate_media_url_host, validate_relative_path,
};

impl CommunityClient {
    /// 获取官方与社区参考/目标频响曲线列表（`GET /api/v2/refresponse/list`）。
    pub async fn list_reference_responses(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/refresponse/list";
        let url = self.community_url("v2", "refresponse/list");
        self.send_for_value(self.api_http.get(url), label).await
    }

    /// 获取强类型参考频响曲线目录（`GET /api/v2/refresponse/list`）。
    pub async fn list_reference_curve_items(
        &self,
    ) -> Result<Vec<ReferenceCurveCatalogItem>, CommunityError> {
        let label = "GET api/v2/refresponse/list";
        let url = self.community_url("v2", "refresponse/list");
        let resp = self
            .send_json_request(self.api_http.get(url), label)
            .await?;
        decode_envelope_or_direct_list(resp, label).await
    }

    /// 经 SSRF 白名单、512 KiB 体积上限与图片魔数检测代理拉取社区头像，并编码为 `data:<mime>;base64,...`。
    ///
    /// 仅识别 PNG / JPEG / WebP / GIF 二进制魔数，坚决拒绝 HTML / SVG 等可能携带脚本的内容。
    pub async fn fetch_avatar_data_url(&self, path_or_url: &str) -> Result<String, CommunityError> {
        let label = "GET cdn/avatar";
        let allowed_bases = [
            self.cdn_base.as_str(),
            self.mitsukiai_base.as_str(),
            self.catalog_service_base.as_str(),
        ];
        let target_url =
            validate_and_resolve_media_url(&self.cdn_base, &allowed_bases, path_or_url, "avatar")?;
        let resp = self
            .send_json_request(self.media_http.get(target_url), label)
            .await?;
        // 重定向防绕过：二次校验最终落地 URL 主机与协议仍在白名单内。
        validate_media_url_host(resp.url(), &allowed_bases, "avatar")?;
        let bytes = read_bounded_response_bytes(resp, MAX_AVATAR_BYTES, label).await?;
        let mime = detect_safe_image_mime(&bytes).ok_or_else(|| CommunityError::Decode {
            endpoint: label.to_owned(),
            message: "头像资源未通过 PNG/JPEG/WebP/GIF 图片魔数校验".to_owned(),
        })?;
        let encoded = encode_base64(&bytes);
        Ok(format!("data:{mime};base64,{encoded}"))
    }

    /// 获取我的参考曲线（`GET /api/v2/refresponse/mine`）。
    pub async fn list_my_reference_responses(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/refresponse/mine";
        let url = self.community_url("v2", "refresponse/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        self.send_for_value(builder, label).await
    }

    /// 获取全部频响库索引（`GET /api/v1/responselib/all`）。
    pub async fn list_response_library(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v1/responselib/all";
        let url = self.community_url("v1", "responselib/all");
        self.send_for_value(self.api_http.get(url), label).await
    }

    /// 获取我的测量频响列表（`GET /api/v2/freq-response/mine`）。
    pub async fn list_my_freq_responses(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/freq-response/mine";
        let url = self.community_url("v2", "freq-response/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        self.send_for_value(builder, label).await
    }

    /// 从 CDN 或完整 URL 拉取官方频响文本文件并安全解析为 [`FrequencyResponseCurve`]。
    pub async fn fetch_frequency_response_tsv(
        &self,
        url_or_path: &str,
        name: impl Into<String>,
        product_uuid: Option<String>,
    ) -> Result<FrequencyResponseCurve, CommunityError> {
        let label = "GET frequency-response-tsv";
        let allowed_bases = [
            self.cdn_base.as_str(),
            self.mitsukiai_base.as_str(),
            self.catalog_service_base.as_str(),
        ];
        let url =
            validate_and_resolve_media_url(&self.cdn_base, &allowed_bases, url_or_path, "file")?;
        let resp = self
            .send_json_request(self.media_http.get(url), label)
            .await?;
        validate_media_url_host(resp.url(), &allowed_bases, "file")?;
        let bytes = read_bounded_response_bytes(resp, MAX_FR_TSV_BYTES, label).await?;
        let text = std::str::from_utf8(&bytes).map_err(|err| CommunityError::Decode {
            endpoint: label.to_owned(),
            message: format!("频响曲线文件非合法 UTF-8 文本：{err}"),
        })?;
        FrequencyResponseCurve::parse_tsv(name, product_uuid, text)
    }

    /// 按官方 4 组音箱校准目标曲线标识（`hifi` / `monitor` / `movie` / `vocal`）拉取并解析 TSV 曲线。
    pub async fn fetch_official_target_curve(
        &self,
        curve_id: SpeakerTargetCurveId,
        base_path: &str,
    ) -> Result<FrequencyResponseCurve, CommunityError> {
        let meta = curve_id.meta();
        let relative = format!("{}/{}", base_path.trim_end_matches('/'), meta.file_name);
        self.fetch_frequency_response_tsv(&relative, meta.display_name_en, None)
            .await
    }
}

/// 校验并解析静态媒体资源路径（头像 / 频响曲线），强制 SSRF 白名单与路径穿越拦截。
fn validate_and_resolve_media_url(
    cdn_base: &str,
    allowed_bases: &[&str],
    path_or_url: &str,
    param: &'static str,
) -> Result<Url, CommunityError> {
    let trimmed = path_or_url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.starts_with("//")
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || trimmed.chars().any(char::is_control)
    {
        return Err(CommunityError::InvalidPathSegment {
            param,
            reason: "静态资源路径为空或包含非法字符/路径穿越片段".to_owned(),
        });
    }

    if lower.starts_with("http://") || lower.starts_with("https://") {
        let parsed = Url::parse(trimmed).map_err(|_| CommunityError::InvalidPathSegment {
            param,
            reason: "静态资源 URL 格式非法".to_owned(),
        })?;
        validate_media_url_host(&parsed, allowed_bases, param)?;
        return Ok(parsed);
    }

    let path_without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    validate_relative_path(path_without_query, param)?;
    let resolved = resolve_cdn_url(cdn_base, trimmed.trim_start_matches('/'));
    let parsed = Url::parse(&resolved).map_err(|_| CommunityError::InvalidPathSegment {
        param,
        reason: "无法解析拼接后的静态资源 URL".to_owned(),
    })?;
    validate_media_url_host(&parsed, allowed_bases, param)?;
    Ok(parsed)
}

/// 仅通过二进制文件头魔数识别安全位图格式（坚决拒绝 SVG / HTML 防止 XSS）。
fn detect_safe_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.len() >= 3 && bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Some("image/gif");
    }
    None
}

/// 零依赖纯 Rust 标准 RFC 4648 Base64 编码器（无 `unsafe`）。
fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from(TABLE[((triple >> 18) & 0x3F) as usize]));
        out.push(char::from(TABLE[((triple >> 12) & 0x3F) as usize]));
        out.push(if chunk.len() > 1 {
            char::from(TABLE[((triple >> 6) & 0x3F) as usize])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(TABLE[(triple & 0x3F) as usize])
        } else {
            '='
        });
    }
    out
}
