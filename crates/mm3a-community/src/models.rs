//! 水月雨官方社区 API DTO、端点目录、E-10 固件过滤门禁与 `JSON Schema` 导出。

use std::collections::BTreeMap;

use mm3a_protocol::constants::{FOT_CONTAINER_SIZE, MM3A_PRODUCT_UUID};
use mm3a_protocol::{FilterType, PeqBand};
use serde::{Deserialize, Deserializer, Serialize};

use crate::error::CommunityError;
use crate::region::{
    CDN_SERVICE_BASE_URL, CDN_STATIC_BASE_URL, MITSUKIAI_BASE_URL, resolve_cdn_url,
};

/// 合法 MM3A Bluetrum `.fot` 固件容器的精确字节大小（`857,088 B`，勘误 E-10）。
pub const EXPECTED_MM3A_FOT_SIZE_BYTES: u64 = FOT_CONTAINER_SIZE as u64;
/// 官方目录误标的高通 `MM3A 1.2.2` 固件精确字节大小（`1,701,412 B`，勘误 E-10）。
pub const MISLABELED_122_SIZE_BYTES: u64 = 1_701_412;
/// 官方目录误标的高通 `MM3A 1.2.2` 记录 UUID（勘误 E-10）。
pub const MISLABELED_122_UUID: &str = "f671071c-2104-4352-86e4-96ced6f3a8f7";
/// 官方目录误标的高通 `MM3A 1.2.2` 文件名特征片段（勘误 E-10）。
pub const MISLABELED_122_FILE_MARKER: &str = "jkya4194v462druyi36f6";

/// MOONDROP Hub / CDN / `MitsukiAI` API 端点的机器可读描述符。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct EndpointDescriptor {
    pub id: String,
    pub method: String,
    pub base_url: String,
    pub path: String,
    pub auth_required: bool,
    pub description: String,
}

/// 返回严格对齐 `api/moondrop-community/openapi.json` 的完整端点目录。
#[allow(clippy::too_many_lines)]
pub fn endpoint_catalog() -> Vec<EndpointDescriptor> {
    vec![
        // Auth（mitsukiai）
        endpoint(
            "account_login_cn",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/account/login",
            false,
            "中国区账号登录（邮箱/手机号）。",
        ),
        endpoint(
            "account_login_global",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/account/global/login",
            false,
            "国际/港澳台/日本区账号登录（邮箱）。",
        ),
        endpoint(
            "account_register_cn",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/account",
            false,
            "中国区账号注册。",
        ),
        endpoint(
            "account_delete",
            "DELETE",
            MITSUKIAI_BASE_URL,
            "/api/v2/account",
            true,
            "注销当前账号。",
        ),
        endpoint(
            "account_register_global",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/account/global",
            false,
            "国际区账号注册。",
        ),
        endpoint(
            "sms_send_v2",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v1/sms/sendV2",
            false,
            "发送短信验证码（successCode: 200）。",
        ),
        endpoint(
            "email_send",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v1/email/send",
            false,
            "发送邮箱验证码（successCode: 200）。",
        ),
        endpoint(
            "account_mine",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/account/mine",
            true,
            "获取当前登录用户信息。",
        ),
        endpoint(
            "account_refresh",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/account/refresh",
            true,
            "使用 refreshToken 刷新会话令牌（应在过期前 5 分钟触发）。",
        ),
        endpoint(
            "account_logout",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/account/logout",
            true,
            "退出登录。",
        ),
        endpoint(
            "account_forgot_password",
            "PATCH",
            MITSUKIAI_BASE_URL,
            "/api/v2/account/forgotpass",
            false,
            "找回或重置账号密码。",
        ),
        endpoint(
            "account_bind_phone",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/account/bindPhone",
            true,
            "绑定手机号。",
        ),
        // CommunityPEQ（api/v2/）
        endpoint(
            "peq_configs_all",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs/all",
            false,
            "分页浏览或搜索社区 PEQ 配置。",
        ),
        endpoint(
            "peq_config_detail",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs/{id}",
            false,
            "获取单条社区 PEQ 详情。",
        ),
        endpoint(
            "peq_configs_mine",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs/mine",
            true,
            "获取当前用户上传的 PEQ 列表。",
        ),
        endpoint(
            "peq_config_create",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs",
            true,
            "上传并发布新社区 PEQ 配置。",
        ),
        endpoint(
            "peq_config_delete",
            "DELETE",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs/{id}",
            true,
            "删除我发布的社区 PEQ 配置。",
        ),
        endpoint(
            "peq_config_add_like",
            "PATCH",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs/{id}/addLike",
            true,
            "为社区 PEQ 点赞。",
        ),
        endpoint(
            "peq_config_cancel_like",
            "PATCH",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs/{id}/cancelLike",
            true,
            "取消社区 PEQ 点赞。",
        ),
        endpoint(
            "peq_config_add_favorite",
            "PATCH",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs/{id}/addFavorite",
            true,
            "收藏社区 PEQ。",
        ),
        endpoint(
            "peq_config_cancel_favorite",
            "PATCH",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs/{id}/cancelFavorite",
            true,
            "取消收藏社区 PEQ。",
        ),
        endpoint(
            "peq_config_add_download_count",
            "PATCH",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-configs/{id}/addDownloadCount",
            false,
            "递增社区 PEQ 下载/应用次数。",
        ),
        endpoint(
            "peq_config_favorites_list",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-config-favorites/list",
            true,
            "获取当前用户收藏的社区 PEQ 列表。",
        ),
        endpoint(
            "peq_config_comments_all",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-config-comments/all",
            false,
            "获取调音评论列表。",
        ),
        endpoint(
            "peq_config_comment_create",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-config-comments",
            true,
            "发表调音评论。",
        ),
        endpoint(
            "peq_config_tags_list",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-config-tags/list",
            false,
            "获取 PEQ 标签列表。",
        ),
        endpoint(
            "peq_config_tags_typelist",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/peq-config-tags/typelist",
            false,
            "获取 PEQ 标签分类列表。",
        ),
        endpoint(
            "headphone_models_list",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/headphone-models/list",
            false,
            "获取适用设备型号列表。",
        ),
        endpoint(
            "community_file_upload",
            "POST",
            MITSUKIAI_BASE_URL,
            "/api/v2/file/{type}",
            true,
            "上传社区文件（peq-config-file 或 freq-response-file）。",
        ),
        // ReferenceCurves
        endpoint(
            "ref_response_list",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/refresponse/list",
            false,
            "获取官方与社区参考/目标频响曲线列表。",
        ),
        endpoint(
            "ref_response_mine",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/refresponse/mine",
            true,
            "获取我的参考曲线。",
        ),
        endpoint(
            "response_lib_all",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v1/responselib/all",
            false,
            "获取全部频响库索引。",
        ),
        endpoint(
            "freq_response_mine",
            "GET",
            MITSUKIAI_BASE_URL,
            "/api/v2/freq-response/mine",
            true,
            "获取我的测量频响列表。",
        ),
        // CatalogOTA（cdn-service）
        endpoint(
            "catalog_products_all",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v1/products/all",
            false,
            "列出全部 MOONDROP 产品及 MM3A 元数据。",
        ),
        EndpointDescriptor {
            id: "catalog_product_detail".to_owned(),
            method: "GET".to_owned(),
            base_url: CDN_SERVICE_BASE_URL.to_owned(),
            path: format!("/api/v1/products/{MM3A_PRODUCT_UUID}"),
            auth_required: false,
            description: "获取 MOONDROP MM3A 产品详情记录。".to_owned(),
        },
        endpoint(
            "catalog_ota_configs_all",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v1/ota-configs/all",
            false,
            "获取官方固件升级包清单（必须按勘误 E-10 拦截误标 1.2.2 高通固件）。",
        ),
        endpoint(
            "catalog_prompt_tone_otas_all",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v1/prompt-tone-otas/all",
            false,
            "获取提示音包清单（仅元数据发现）。",
        ),
    ]
}

fn endpoint(
    id: &str,
    method: &str,
    base_url: &str,
    path: &str,
    auth_required: bool,
    description: &str,
) -> EndpointDescriptor {
    EndpointDescriptor {
        id: id.to_owned(),
        method: method.to_owned(),
        base_url: base_url.to_owned(),
        path: path.to_owned(),
        auth_required,
        description: description.to_owned(),
    }
}

/// 社区与认证接口通用的响应信封（`{ code, message, data }`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ApiEnvelopeResponse<T> {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    pub data: Option<T>,
}

/// 社区 PEQ 分页响应（`{ list, total }`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PeqConfigPageResponse {
    #[serde(default)]
    pub list: Vec<CommunityPeqConfig>,
    #[serde(default)]
    pub total: u64,
}

/// `GET /api/v2/peq-configs/all` 分页与筛选参数。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeqListQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_id: Option<String>,
}

/// `POST /api/v2/file/{type}` 允许上传的社区文件类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommunityFileType {
    PeqConfigFile,
    FreqResponseFile,
}

impl CommunityFileType {
    pub const fn as_path_segment(self) -> &'static str {
        match self {
            Self::PeqConfigFile => "peq-config-file",
            Self::FreqResponseFile => "freq-response-file",
        }
    }
}

/// 来自 `cdn-service.moondroplab.tech/api/v1/products/...` 的公开产品元数据条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProductCatalogEntry {
    pub uuid: String,
    #[serde(default)]
    pub model: String,
    pub name: String,
    #[serde(default)]
    pub is_speaker: bool,
    #[serde(default)]
    pub hasotaconfig: bool,
    #[serde(default)]
    pub eq_bands: Option<u8>,
    #[serde(default)]
    pub freq_response: Option<String>,
    #[serde(default)]
    pub chip_type: Option<String>,
}

/// 来自 `ota-configs/all` 的官方 OTA 固件目录条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OtaReleaseEntry {
    pub uuid: String,
    #[serde(default)]
    pub name: String,
    pub version: String,
    pub file: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub status: Option<i32>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

impl OtaReleaseEntry {
    /// 返回该 OTA 产物基于中国区 CDN 的完整下载链接。
    pub fn download_url(&self) -> String {
        resolve_cdn_url(CDN_STATIC_BASE_URL, &self.file)
    }

    /// 返回按指定 CDN 基址拼装的完整下载链接。
    pub fn download_url_for_cdn(&self, cdn_base: &str) -> String {
        resolve_cdn_url(cdn_base, &self.file)
    }

    /// 执行勘误 E-10 拒收判定；若被拦截则返回中文原因，放行则返回 `None`。
    ///
    /// 强制拦截：
    /// 1. 误标的 `MM3A 1.2.2`（UUID、文件名特征或版本号）；
    /// 2. 大小为 `1,701,412 B`（高通固件）或任何不等于 `857,088 B` 的条目；
    /// 3. 扩展名不是 `.fot`（忽略 URL 查询参数与片段后校验）。
    pub fn rejection_reason(&self) -> Option<String> {
        let file_lower = self.file.to_ascii_lowercase();
        let file_without_query = file_lower
            .split(['?', '#'])
            .next()
            .unwrap_or(file_lower.as_str());

        if self.uuid.eq_ignore_ascii_case(MISLABELED_122_UUID)
            || file_lower.contains(MISLABELED_122_FILE_MARKER)
            || self.version.trim() == "1.2.2"
        {
            return Some(
                "勘误 E-10：拦截官方目录误标的 MM3A 1.2.2 高通固件（MOONDROP littlewhite）"
                    .to_owned(),
            );
        }

        if let Some(size) = self.size_bytes {
            if size == MISLABELED_122_SIZE_BYTES {
                return Some(format!(
                    "勘误 E-10：文件大小 {size} B 匹配误标高通固件（1,701,412 B）"
                ));
            }
            if size != EXPECTED_MM3A_FOT_SIZE_BYTES {
                return Some(format!(
                    "勘误 E-10：文件大小 {size} B 与合法 MM3A .fot 容器（{EXPECTED_MM3A_FOT_SIZE_BYTES} B）不符"
                ));
            }
        }

        if !std::path::Path::new(file_without_query)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("fot"))
        {
            return Some("勘误 E-10：固件文件扩展名不是 .fot".to_owned());
        }

        None
    }

    /// 若通过勘误 E-10 元数据门禁则返回 `true`。
    pub fn is_valid_mm3a_fot_release(&self) -> bool {
        self.rejection_reason().is_none()
    }
}

/// 经勘误 E-10 安全门控过滤后的官方 OTA 目录结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct OtaCatalogFilterReport {
    pub accepted: Vec<OtaReleaseEntry>,
    pub rejected_mislabeled: Vec<OtaReleaseEntry>,
    #[serde(default)]
    pub rejection_reasons: BTreeMap<String, String>,
}

/// 将合法 MM3A `.fot` 发布与异常/误标条目分离，并记录每条拒收原因。
pub fn filter_mm3a_ota_releases(entries: Vec<OtaReleaseEntry>) -> OtaCatalogFilterReport {
    let mut accepted = Vec::new();
    let mut rejected_mislabeled = Vec::new();
    let mut rejection_reasons = BTreeMap::new();
    for entry in entries {
        if let Some(reason) = entry.rejection_reason() {
            rejection_reasons.insert(entry.uuid.clone(), reason);
            rejected_mislabeled.push(entry);
        } else {
            accepted.push(entry);
        }
    }
    OtaCatalogFilterReport {
        accepted,
        rejected_mislabeled,
        rejection_reasons,
    }
}

/// 兼容 `OpenAPI` `snake_case`（如 `low_shelf`、`peak`）与协议枚举名的反序列化器。
fn deserialize_community_filter_type<'de, D>(deserializer: D) -> Result<FilterType, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    match raw.as_str() {
        "off" | "Off" | "OFF" => Ok(FilterType::Off),
        "low_shelf" | "LowShelf" | "LOW_SHELF" | "lowShelf" => Ok(FilterType::LowShelf),
        "peak" | "peaking" | "Peak" | "Peaking" | "PEAKING" => Ok(FilterType::Peaking),
        "high_shelf" | "HighShelf" | "HIGH_SHELF" | "highShelf" => Ok(FilterType::HighShelf),
        "low_pass" | "LowPass" | "LOW_PASS" | "lowPass" => Ok(FilterType::LowPass),
        "high_pass" | "HighPass" | "HIGH_PASS" | "highPass" => Ok(FilterType::HighPass),
        other => Err(serde::de::Error::custom(format!(
            "未知的社区滤波器类型：`{other}`"
        ))),
    }
}

/// 社区分享配置中的单个 `PEQ` 频段。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CommunityPeqBand {
    #[serde(alias = "freqHz")]
    pub freq_hz: u16,
    pub q: f32,
    #[serde(alias = "gainDb")]
    pub gain_db: f32,
    #[serde(
        alias = "filterType",
        deserialize_with = "deserialize_community_filter_type"
    )]
    pub filter_type: FilterType,
}

impl CommunityPeqBand {
    pub const fn to_protocol_band(&self, index: u8) -> PeqBand {
        PeqBand {
            index,
            freq_hz: self.freq_hz,
            q: self.q,
            gain_db: self.gain_db,
            filter_type: self.filter_type,
        }
    }
}

/// 社区分享的 `PEQ` 配置（`api/v2/peq-configs/...`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CommunityPeqConfig {
    pub id: String,
    #[serde(default, alias = "deviceModel", alias = "productUuid")]
    pub product_uuid: String,
    #[serde(alias = "name")]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, alias = "author", alias = "authorName")]
    pub author_name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, alias = "preGainDb")]
    pub pre_gain_db: f32,
    #[serde(default)]
    pub bands: Vec<CommunityPeqBand>,
    #[serde(default, alias = "likeCount", alias = "likesCount")]
    pub likes_count: u64,
    #[serde(default, alias = "favoriteCount", alias = "favoritesCount")]
    pub favorites_count: u64,
    #[serde(default, alias = "commentsCount")]
    pub comments_count: u64,
}

/// `/api/v2/peq-config-tags/list` 返回的社区调音标签。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CommunityConfigTag {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: Option<String>,
}

/// 社区 `PEQ` 配置下的评论记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CommunityComment {
    pub id: String,
    #[serde(alias = "peqConfigId")]
    pub config_id: String,
    #[serde(alias = "authorName")]
    pub author_name: String,
    pub content: String,
    #[serde(alias = "createdAtMs")]
    pub created_at_ms: i64,
}

/// 发表调音评论请求载荷（`POST /api/v2/peq-config-comments`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityCommentCreateRequest {
    pub peq_config_id: String,
    pub content: String,
}

/// 社区互动变更载荷（点赞、收藏或评论）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CommunityEngagementAction {
    ToggleLike { config_id: String, liked: bool },
    ToggleFavorite { config_id: String, favorited: bool },
    PostComment { config_id: String, content: String },
}

/// 单个 `(frequency_hz, spl_db)` 频响采样点。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct FrequencyResponsePoint {
    pub freq_hz: f64,
    pub db: f64,
}

/// 频响曲线（来自参考曲线库或官方 `MM3A-freq-response.txt`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct FrequencyResponseCurve {
    pub name: String,
    pub product_uuid: Option<String>,
    pub points: Vec<FrequencyResponsePoint>,
}

impl FrequencyResponseCurve {
    /// 解析官方以空白/制表符分隔的 MOONDROP 频响文本（每行 `freq_hz  db`）。
    ///
    /// 拒绝非有限数值（`NaN` / `Inf`）与非正频率值。
    pub fn parse_tsv(
        name: impl Into<String>,
        product_uuid: Option<String>,
        text: &str,
    ) -> Result<Self, CommunityError> {
        let mut points = Vec::new();
        for (idx, raw_line) in text.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('*') {
                continue;
            }
            let mut cols = line.split_whitespace();
            let Some(f_str) = cols.next() else {
                continue;
            };
            let Some(db_str) = cols.next() else {
                return Err(CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: "期望 `<freq_hz> <db>` 两列数据".to_owned(),
                });
            };
            let freq_hz: f64 =
                f_str
                    .parse()
                    .map_err(|_| CommunityError::InvalidFrequencyResponse {
                        line: idx + 1,
                        reason: format!("无效的频率值 `{f_str}`"),
                    })?;
            if !freq_hz.is_finite() || freq_hz <= 0.0 {
                return Err(CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: format!("频率值必须为正有限数：`{f_str}`"),
                });
            }
            let db: f64 = db_str
                .parse()
                .map_err(|_| CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: format!("无效的 dB 值 `{db_str}`"),
                })?;
            if !db.is_finite() {
                return Err(CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: format!("dB 值必须为有限数：`{db_str}`"),
                });
            }
            points.push(FrequencyResponsePoint { freq_hz, db });
        }
        Ok(Self {
            name: name.into(),
            product_uuid,
            points,
        })
    }
}

/// `/api/v2/refresponse/list` 返回的参考目标曲线元数据。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct ReferenceResponseEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub curve: FrequencyResponseCurve,
}

/// 官方 MOONDROP Hub 内置的 4 组音箱校准目标曲线标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum SpeakerTargetCurveId {
    /// 音乐欣赏 / `HiFi` 目标曲线（`hifi.txt`）。
    Hifi,
    /// 近场监听 / 平直参考目标曲线（`monitor.txt`）。
    Monitor,
    /// 观影 / 影院氛围目标曲线（`movie.txt`）。
    Movie,
    /// 人声 / 播客清晰度目标曲线（`vocal.txt`）。
    Vocal,
}

impl SpeakerTargetCurveId {
    /// 全部受支持的官方音箱目标曲线标识。
    pub const ALL: [Self; 4] = [Self::Hifi, Self::Monitor, Self::Movie, Self::Vocal];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hifi => "hifi",
            Self::Monitor => "monitor",
            Self::Movie => "movie",
            Self::Vocal => "vocal",
        }
    }

    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Hifi => "hifi.txt",
            Self::Monitor => "monitor.txt",
            Self::Movie => "movie.txt",
            Self::Vocal => "vocal.txt",
        }
    }

    /// 返回该预设对应的完整索引元数据。
    pub const fn meta(self) -> &'static SpeakerTargetCurveMeta {
        match self {
            Self::Hifi => &OFFICIAL_SPEAKER_TARGET_CURVES[0],
            Self::Monitor => &OFFICIAL_SPEAKER_TARGET_CURVES[1],
            Self::Movie => &OFFICIAL_SPEAKER_TARGET_CURVES[2],
            Self::Vocal => &OFFICIAL_SPEAKER_TARGET_CURVES[3],
        }
    }
}

/// 官方音箱校准目标曲线索引元数据。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeakerTargetCurveMeta {
    pub id: SpeakerTargetCurveId,
    pub file_name: &'static str,
    pub display_name_zh: &'static str,
    pub display_name_en: &'static str,
    pub description_zh: &'static str,
}

/// 官方 MOONDROP Hub 内置 4 组音箱校准目标曲线完整元数据清单。
pub const OFFICIAL_SPEAKER_TARGET_CURVES: [SpeakerTargetCurveMeta; 4] = [
    SpeakerTargetCurveMeta {
        id: SpeakerTargetCurveId::Hifi,
        file_name: "hifi.txt",
        display_name_zh: "HiFi 欣赏",
        display_name_en: "HiFi",
        description_zh: "均衡耐听的桌面音乐欣赏目标曲线。",
    },
    SpeakerTargetCurveMeta {
        id: SpeakerTargetCurveId::Monitor,
        file_name: "monitor.txt",
        display_name_zh: "监听参考",
        display_name_en: "Monitor",
        description_zh: "面向混音与监听的平直低染色目标曲线。",
    },
    SpeakerTargetCurveMeta {
        id: SpeakerTargetCurveId::Movie,
        file_name: "movie.txt",
        display_name_zh: "影音影院",
        display_name_en: "Movie",
        description_zh: "适度增强低频氛围与动态冲击的观影目标曲线。",
    },
    SpeakerTargetCurveMeta {
        id: SpeakerTargetCurveId::Vocal,
        file_name: "vocal.txt",
        display_name_zh: "人声增强",
        display_name_en: "Vocal",
        description_zh: "突出中频人声与对白清晰度的目标曲线。",
    },
];

/// 返回官方内置的 4 组音箱校准目标曲线元数据列表。
pub const fn official_speaker_target_curves() -> &'static [SpeakerTargetCurveMeta; 4] {
    &OFFICIAL_SPEAKER_TARGET_CURVES
}

#[cfg(feature = "schemars")]
fn serialize_schema<T: schemars::JsonSchema>(
    name: &'static str,
) -> Result<(String, serde_json::Value), CommunityError> {
    let val = serde_json::to_value(schemars::schema_for!(T)).map_err(|err| {
        CommunityError::SchemaSerialization {
            schema: name,
            message: err.to_string(),
        }
    })?;
    Ok((name.to_owned(), val))
}

/// 零 panic 版本：通过 `schemars` 1.x 为全部公开社区 API DTO 导出 Draft 2020-12 `JSON Schema`。
#[cfg(feature = "schemars")]
pub fn try_export_schemas() -> Result<BTreeMap<String, serde_json::Value>, CommunityError> {
    use crate::auth::{AccountLoginRequest, AccountRefreshRequest, AccountSessionTokens};
    use crate::region::CommunityRegion;

    let mut map = BTreeMap::new();
    let entries = [
        serialize_schema::<CommunityRegion>("CommunityRegion")?,
        serialize_schema::<EndpointDescriptor>("EndpointDescriptor")?,
        serialize_schema::<ProductCatalogEntry>("ProductCatalogEntry")?,
        serialize_schema::<OtaReleaseEntry>("OtaReleaseEntry")?,
        serialize_schema::<OtaCatalogFilterReport>("OtaCatalogFilterReport")?,
        serialize_schema::<CommunityPeqConfig>("CommunityPeqConfig")?,
        serialize_schema::<PeqConfigPageResponse>("PeqConfigPageResponse")?,
        serialize_schema::<CommunityConfigTag>("CommunityConfigTag")?,
        serialize_schema::<CommunityComment>("CommunityComment")?,
        serialize_schema::<CommunityCommentCreateRequest>("CommunityCommentCreateRequest")?,
        serialize_schema::<CommunityEngagementAction>("CommunityEngagementAction")?,
        serialize_schema::<FrequencyResponseCurve>("FrequencyResponseCurve")?,
        serialize_schema::<ReferenceResponseEntry>("ReferenceResponseEntry")?,
        serialize_schema::<AccountLoginRequest>("AccountLoginRequest")?,
        serialize_schema::<AccountRefreshRequest>("AccountRefreshRequest")?,
        serialize_schema::<AccountSessionTokens>("AccountSessionTokens")?,
    ];
    for (name, schema) in entries {
        map.insert(name, schema);
    }
    Ok(map)
}

/// 向后兼容的 `JSON Schema` 导出入口（供 `mm3a-cli` 等既有调用方直接使用）。
///
/// 新代码推荐使用返回 `Result` 的 [`try_export_schemas`]。
#[cfg(feature = "schemars")]
pub fn export_schemas() -> BTreeMap<String, serde_json::Value> {
    try_export_schemas().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_out_mislabeled_122_and_bad_size_ota_entries() {
        let raw = vec![
            OtaReleaseEntry {
                uuid: "1ce5db76-aa13-4e9f-a9b6-00b756142dcb".to_owned(),
                name: "MM3A 1.2.5".to_owned(),
                version: "1.2.5".to_owned(),
                file: "ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot".to_owned(),
                desc: "Dim LED + +3dB".to_owned(),
                status: Some(1),
                size_bytes: Some(EXPECTED_MM3A_FOT_SIZE_BYTES),
            },
            OtaReleaseEntry {
                uuid: MISLABELED_122_UUID.to_owned(),
                name: "MM3A".to_owned(),
                version: "1.2.2".to_owned(),
                file: "ota-config-file/JKyA4194V462DruyI36F6.bin".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(MISLABELED_122_SIZE_BYTES),
            },
            OtaReleaseEntry {
                uuid: "bad-size-entry".to_owned(),
                name: "MM3A 9.9.9".to_owned(),
                version: "9.9.9".to_owned(),
                file: "ota-config-file/wrong-size.fot".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(123_456),
            },
            OtaReleaseEntry {
                uuid: "bad-ext-entry".to_owned(),
                name: "MM3A 1.2.6".to_owned(),
                version: "1.2.6".to_owned(),
                file: "ota-config-file/firmware.bin?sig=abc".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(EXPECTED_MM3A_FOT_SIZE_BYTES),
            },
            OtaReleaseEntry {
                uuid: "qualcomm-size-disguised-as-fot".to_owned(),
                name: "MM3A 1.2.6".to_owned(),
                version: "1.2.6".to_owned(),
                file: "ota-config-file/disguised.fot".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(MISLABELED_122_SIZE_BYTES),
            },
        ];

        let report = filter_mm3a_ota_releases(raw);
        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.accepted[0].version, "1.2.5");
        assert_eq!(
            report.accepted[0].download_url(),
            "https://cdn.moondroplab.tech/ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot"
        );
        assert_eq!(report.rejected_mislabeled.len(), 4);
        assert_eq!(report.rejection_reasons.len(), 4);
        for reason in report.rejection_reasons.values() {
            assert!(reason.contains("E-10"), "拒收原因必须标注 E-10：{reason}");
        }
    }

    #[test]
    fn parses_official_freq_response_tsv_and_rejects_invalid_lines() {
        let sample =
            "# MOONDROP MM3A\n20.000000\t-34.424\n1000.000000\t0.125\n20000.000000\t-2.500\n";
        let curve = FrequencyResponseCurve::parse_tsv(
            "MM3A Official",
            Some(MM3A_PRODUCT_UUID.to_owned()),
            sample,
        )
        .expect("合法 TSV 应解析成功");
        assert_eq!(curve.points.len(), 3);
        assert!((curve.points[0].freq_hz - 20.0).abs() < 1e-6);
        assert!((curve.points[1].db - 0.125).abs() < 1e-6);

        let missing_col = FrequencyResponseCurve::parse_tsv("bad", None, "1000.0\n");
        assert!(matches!(
            missing_col,
            Err(CommunityError::InvalidFrequencyResponse { line: 1, .. })
        ));

        let nan_db = FrequencyResponseCurve::parse_tsv("bad", None, "1000.0\tNaN\n");
        assert!(matches!(
            nan_db,
            Err(CommunityError::InvalidFrequencyResponse { line: 1, .. })
        ));

        let neg_freq = FrequencyResponseCurve::parse_tsv("bad", None, "-50.0\t0.0\n");
        assert!(matches!(
            neg_freq,
            Err(CommunityError::InvalidFrequencyResponse { line: 1, .. })
        ));

        let inf_freq = FrequencyResponseCurve::parse_tsv("bad", None, "inf\t0.0\n");
        assert!(matches!(
            inf_freq,
            Err(CommunityError::InvalidFrequencyResponse { line: 1, .. })
        ));
    }

    #[test]
    fn deserializes_openapi_peq_config_shape() {
        let json = r#"{
            "id": "cfg-1",
            "name": "MM3A Monitor Flat",
            "author": "alice",
            "deviceModel": "MD-SP-007",
            "preGainDb": -2.5,
            "likeCount": 12,
            "favoriteCount": 5,
            "bands": [
                { "freqHz": 120, "q": 1.2, "gainDb": -1.5, "filterType": "low_shelf" },
                { "freqHz": 2000, "q": 2.0, "gainDb": 1.0, "filterType": "peak" }
            ]
        }"#;
        let parsed: CommunityPeqConfig =
            serde_json::from_str(json).expect("应兼容 OpenAPI 社区 PEQ JSON");
        assert_eq!(parsed.title, "MM3A Monitor Flat");
        assert_eq!(parsed.author_name, "alice");
        assert_eq!(parsed.likes_count, 12);
        assert_eq!(parsed.bands[0].filter_type, FilterType::LowShelf);
        assert_eq!(parsed.bands[1].filter_type, FilterType::Peaking);
    }

    #[cfg(feature = "schemars")]
    #[test]
    fn export_schemas_returns_non_empty_json_schemas() {
        let schemas = try_export_schemas().expect("Schema 导出不应失败");
        assert!(schemas.len() >= 12);
        for (name, val) in &schemas {
            assert!(val.is_object(), "{name} 的 Schema 必须是 JSON 对象");
            assert!(
                val.get("title").is_some()
                    || val.get("properties").is_some()
                    || val.get("oneOf").is_some()
                    || val.get("enum").is_some(),
                "{name} 的 Schema 缺少预期的 JSON Schema 字段"
            );
        }
        assert_eq!(schemas, export_schemas());
    }

    #[test]
    fn official_speaker_target_curves_cover_all_four_presets() {
        let curves = official_speaker_target_curves();
        assert_eq!(curves.len(), 4);
        assert_eq!(
            SpeakerTargetCurveId::ALL.map(SpeakerTargetCurveId::as_str),
            ["hifi", "monitor", "movie", "vocal"]
        );
        assert_eq!(
            SpeakerTargetCurveId::ALL.map(SpeakerTargetCurveId::file_name),
            ["hifi.txt", "monitor.txt", "movie.txt", "vocal.txt"]
        );
        for id in SpeakerTargetCurveId::ALL {
            assert_eq!(id.meta().id, id);
            assert_eq!(id.meta().file_name, id.file_name());
        }
    }
}
