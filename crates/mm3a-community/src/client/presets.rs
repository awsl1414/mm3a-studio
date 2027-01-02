//! 社区 PEQ 浏览、详情、静态文件下载与点赞/收藏/下载计数接口。

use reqwest::{Method, Response, Url};
use serde_json::Value;

use crate::error::CommunityError;
use crate::models::{
    CommunityFileType, CommunityPeqBand, CommunityPeqConfig, PeqConfigPageResponse, PeqListQuery,
    parse_peq_file_json,
};
use crate::region::resolve_cdn_url;
use crate::sanitizer::{SanitizedPeq, sanitize_community_peq_for_mm3a};

use super::CommunityClient;
use super::http::{
    MAX_PEQ_FILE_BYTES, append_query_params, decode_envelope_or_direct, decode_json,
    extract_envelope_payload, is_loopback_host, read_bounded_response_bytes, validate_path_segment,
    validate_relative_path,
};

/// 允许直接下载静态 PEQ / OTA `.fot` 文件的官方 CDN 域名白名单（防 SSRF）。
pub(super) const ALLOWED_OFFICIAL_CDN_HOSTS: [&str; 2] =
    ["cdn.moondroplab.tech", "kaigai.cdn.moondroplab.tech"];

impl CommunityClient {
    /// 分页浏览或搜索社区 PEQ 配置（`GET /api/v2/peq-configs/all`）。
    ///
    /// 严格按线上契约发送 `pageIndex`、`pageSize`、驼峰 `productUuid`、`title`、`tagUuid`、
    /// `orderType`、`isDesc` 与 `type`，
    /// 并同时兼容信封格式 `{"code":0,"desc":"success","data":{"list":[...],"total":...}}`
    /// 与直接 `{"list":[...],"total":...}` 响应。
    pub async fn list_peq_configs(
        &self,
        query: &PeqListQuery,
    ) -> Result<PeqConfigPageResponse, CommunityError> {
        let label = "GET api/v2/peq-configs/all";
        let mut params = Vec::new();
        if let Some(page) = query.page {
            if page < 1 {
                return Err(CommunityError::InvalidPathSegment {
                    param: "page",
                    reason: format!("页码 page 必须 >= 1，当前为 {page}"),
                });
            }
            params.push(("pageIndex", page.to_string()));
        }
        if let Some(page_size) = query.page_size {
            if !(1..=100).contains(&page_size) {
                return Err(CommunityError::InvalidPathSegment {
                    param: "page_size",
                    reason: format!("每页数量 page_size 必须在 1..=100 范围内，当前为 {page_size}"),
                });
            }
            params.push(("pageSize", page_size.to_string()));
        }
        if let Some(product_uuid) = query.resolved_product_uuid() {
            params.push(("productUuid", product_uuid));
        }
        if let Some(keyword) = query
            .keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            params.push(("title", keyword.to_owned()));
        }
        if let Some(tag_uuid) = query
            .tag_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            params.push(("tagUuid", tag_uuid.to_owned()));
        }
        if let Some(order_type) = query.order_type {
            params.push(("orderType", order_type.as_query_str().to_owned()));
            let desc = query.is_desc.unwrap_or(true);
            params.push(("isDesc", if desc { "true" } else { "false" }.to_owned()));
        } else if let Some(desc) = query.is_desc {
            params.push(("isDesc", if desc { "true" } else { "false" }.to_owned()));
        }
        if let Some(config_type) = query.config_type {
            params.push(("type", config_type.as_query_str().to_owned()));
        }
        let url = append_query_params(&self.community_configs_all_url(), &params);
        let resp = self
            .send_json_request(self.api_http.get(url), label)
            .await?;
        decode_peq_page_response(resp, label).await
    }

    /// 从静态 CDN 安全下载并解析社区 PEQ 配置文件（如 `peq-config-file/<id>.txt`）。
    ///
    /// 安全门禁：
    /// - 拒绝空路径、控制字符、查询串/片段、反斜杠、`..` 路径穿越与百分号编码绕过；
    /// - 若传入完整 URL，仅放行官方 CDN 域名（`cdn.moondroplab.tech` / `kaigai.cdn.moondroplab.tech`）
    ///   或与当前客户端 `cdn_base` 严格同源的地址（防 SSRF）；
    /// - 限制单文件大小上限 256 KiB。
    pub async fn fetch_peq_file(
        &self,
        file_path: &str,
    ) -> Result<Vec<CommunityPeqBand>, CommunityError> {
        let label = "GET cdn/peq-config-file";
        let url = validate_and_resolve_cdn_file_url(&self.cdn_base, file_path)?;
        let resp = self
            .send_json_request(self.cdn_http.get(url), label)
            .await?;
        // 防御重定向绕过：二次校验最终落地 URL 仍严格指向官方静态 CDN 或同源 cdn_base。
        validate_official_cdn_parsed_url(resp.url(), &self.cdn_base, "file")?;
        let bytes = read_bounded_response_bytes(resp, MAX_PEQ_FILE_BYTES, "peq_file").await?;
        let text = std::str::from_utf8(&bytes).map_err(|err| CommunityError::Decode {
            endpoint: label.to_owned(),
            message: format!("PEQ 配置文件非合法 UTF-8 文本：{err}"),
        })?;
        parse_peq_file_json(text)
    }

    /// 获取单条社区 PEQ 详情（`GET /api/v2/peq-configs/{id}`），兼容信封与直出格式。
    pub async fn get_peq_config(&self, id: &str) -> Result<CommunityPeqConfig, CommunityError> {
        let id = validate_path_segment("id", id)?;
        let label = "GET api/v2/peq-configs/{id}";
        let resp = self
            .send_json_request(
                self.api_http.get(self.community_config_detail_url(id)),
                label,
            )
            .await?;
        decode_envelope_or_direct(resp, label).await
    }

    /// 一键拉取社区 PEQ 详情（若未内联 `bands` 且存在 `file` 则自动下载静态 CDN 文件）
    /// 并立即经 [`sanitize_community_peq_for_mm3a`] 执行勘误 E-07 安全钳位转换。
    pub async fn fetch_and_sanitize_peq_config(
        &self,
        id: &str,
    ) -> Result<(CommunityPeqConfig, SanitizedPeq), CommunityError> {
        let mut config = self.get_peq_config(id).await?;
        if config.bands.is_empty()
            && let Some(file_path) = config.file.clone()
        {
            config.bands = self.fetch_peq_file(&file_path).await?;
        }
        let sanitized = sanitize_community_peq_for_mm3a(&config)?;
        Ok((config, sanitized))
    }

    /// 获取当前用户上传的 PEQ 列表（`GET /api/v2/peq-configs/mine`）。
    pub async fn list_my_peq_configs(&self) -> Result<PeqConfigPageResponse, CommunityError> {
        let label = "GET api/v2/peq-configs/mine";
        let url = self.community_url("v2", "peq-configs/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        let resp = self.send_json_request(builder, label).await?;
        decode_peq_page_response(resp, label).await
    }

    /// 上传并发布新社区 PEQ 配置（`POST /api/v2/peq-configs`）。
    pub async fn create_peq_config(
        &self,
        config: &CommunityPeqConfig,
    ) -> Result<Value, CommunityError> {
        let label = "POST api/v2/peq-configs";
        let url = self.community_url("v2", "peq-configs");
        let builder = self.auth_request(Method::POST, url).await?.json(config);
        self.send_for_value(builder, label).await
    }

    /// 删除我发布的社区 PEQ 配置（`DELETE /api/v2/peq-configs/{id}`）。
    pub async fn delete_peq_config(&self, id: &str) -> Result<Value, CommunityError> {
        let id = validate_path_segment("id", id)?;
        let label = "DELETE api/v2/peq-configs/{id}";
        let url = self.community_config_detail_url(id);
        let builder = self.auth_request(Method::DELETE, url).await?;
        self.send_for_value(builder, label).await
    }

    /// 为社区 PEQ 点赞（`PATCH /api/v2/peq-configs/{id}/addLike`）。
    pub async fn add_peq_like(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "addLike", true).await
    }

    /// 取消社区 PEQ 点赞（`PATCH /api/v2/peq-configs/{id}/cancelLike`）。
    pub async fn cancel_peq_like(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "cancelLike", true).await
    }

    /// 收藏社区 PEQ（`PATCH /api/v2/peq-configs/{id}/addFavorite`）。
    pub async fn add_peq_favorite(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "addFavorite", true).await
    }

    /// 取消收藏社区 PEQ（`PATCH /api/v2/peq-configs/{id}/cancelFavorite`）。
    pub async fn cancel_peq_favorite(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "cancelFavorite", true).await
    }

    /// 递增社区 PEQ 下载/应用次数（`PATCH /api/v2/peq-configs/{id}/addDownloadCount`）。
    pub async fn add_peq_download_count(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "addDownloadCount", false).await
    }

    async fn patch_peq_action(
        &self,
        id: &str,
        action: &str,
        auth_required: bool,
    ) -> Result<Value, CommunityError> {
        let id = validate_path_segment("id", id)?;
        let label = format!("PATCH api/v2/peq-configs/{{id}}/{action}");
        let url = self.community_url("v2", &format!("peq-configs/{id}/{action}"));
        let builder = if auth_required {
            self.auth_request(Method::PATCH, url).await?
        } else {
            self.api_http.patch(url)
        };
        self.send_for_value(builder, &label).await
    }

    /// 获取当前用户收藏的社区 PEQ 列表（`GET /api/v2/peq-config-favorites/list`）。
    pub async fn list_peq_favorites(&self) -> Result<PeqConfigPageResponse, CommunityError> {
        let label = "GET api/v2/peq-config-favorites/list";
        let url = self.community_url("v2", "peq-config-favorites/list");
        let builder = self.auth_request(Method::GET, url).await?;
        let resp = self.send_json_request(builder, label).await?;
        decode_peq_page_response(resp, label).await
    }

    /// 构造文件上传端点 URL（`POST /api/v2/file/{type}`）。
    pub fn file_upload_url(&self, file_type: CommunityFileType) -> String {
        self.community_url("v2", &format!("file/{}", file_type.as_path_segment()))
    }
}

/// 解码兼容线上分页信封 `{ code, desc, data: { list, total } }`、列表信封 `{ code, data: [...] }`
/// 与直接 `{ list, total }` 的 PEQ 分页响应。
async fn decode_peq_page_response(
    resp: Response,
    endpoint: &str,
) -> Result<PeqConfigPageResponse, CommunityError> {
    let val: Value = decode_json(resp, endpoint).await?;
    let payload: Value = extract_envelope_payload(val, endpoint)?;
    if payload.is_array() {
        let list: Vec<CommunityPeqConfig> =
            serde_json::from_value(payload).map_err(|err| CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: err.to_string(),
            })?;
        let total = list.len() as u64;
        return Ok(PeqConfigPageResponse { list, total });
    }
    serde_json::from_value(payload).map_err(|err| CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: err.to_string(),
    })
}

/// 校验已解析的静态 CDN URL 仅指向官方静态 CDN 域名或当前配置的同源 `cdn_base`。
pub(super) fn validate_official_cdn_parsed_url(
    parsed: &Url,
    cdn_base: &str,
    param: &'static str,
) -> Result<(), CommunityError> {
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CommunityError::InvalidPathSegment {
            param,
            reason: "静态 CDN URL 不允许携带内嵌凭据".to_owned(),
        });
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| CommunityError::InvalidPathSegment {
            param,
            reason: "静态 CDN URL 缺少主机名".to_owned(),
        })?;
    let is_official_cdn = parsed.scheme() == "https"
        && (parsed.port().is_none() || parsed.port() == Some(443))
        && ALLOWED_OFFICIAL_CDN_HOSTS
            .iter()
            .any(|allowed| host.eq_ignore_ascii_case(allowed));
    let matches_configured_cdn = Url::parse(cdn_base).is_ok_and(|base| {
        let scheme_allowed =
            parsed.scheme() == "https" || (parsed.scheme() == "http" && is_loopback_host(host));
        scheme_allowed
            && base.scheme() == parsed.scheme()
            && base
                .host_str()
                .is_some_and(|bh| bh.eq_ignore_ascii_case(host))
            && base.port_or_known_default() == parsed.port_or_known_default()
    });
    if !is_official_cdn && !matches_configured_cdn {
        return Err(CommunityError::InvalidPathSegment {
            param,
            reason: format!("拒绝非官方 CDN 主机 `{host}`（防 SSRF）"),
        });
    }
    Ok(())
}

/// 校验并解析静态 CDN 文件路径（PEQ / OTA `.fot`），防御 SSRF 与路径穿越攻击。
pub(super) fn validate_and_resolve_cdn_file_url(
    cdn_base: &str,
    file_path: &str,
) -> Result<String, CommunityError> {
    let trimmed = file_path.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed != file_path
        || trimmed.starts_with("//")
        || trimmed.contains('\\')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.contains("..")
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(CommunityError::InvalidPathSegment {
            param: "file",
            reason: "静态 CDN 文件路径包含非法字符、空白或路径穿越片段".to_owned(),
        });
    }

    if lower.starts_with("http://") || lower.starts_with("https://") {
        let parsed = Url::parse(trimmed).map_err(|_| CommunityError::InvalidPathSegment {
            param: "file",
            reason: "静态 CDN 文件 URL 格式非法".to_owned(),
        })?;
        validate_official_cdn_parsed_url(&parsed, cdn_base, "file")?;
        return Ok(parsed.to_string());
    }

    validate_relative_path(trimmed, "file")?;
    Ok(resolve_cdn_url(cdn_base, trimmed.trim_start_matches('/')))
}
