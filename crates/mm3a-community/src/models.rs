//! 水月雨官方社区 API DTO、端点目录、E-10 固件过滤门禁与 `JSON Schema` 导出。

use std::collections::BTreeMap;

use mm3a_protocol::constants::{FOT_CONTAINER_SIZE, MM3A_PRODUCT_UUID};
use mm3a_protocol::{FilterType, PeqBand};
use serde::{Deserialize, Deserializer, Serialize};

use crate::error::CommunityError;
use crate::region::{CDN_SERVICE_BASE_URL, CDN_STATIC_BASE_URL, resolve_cdn_url};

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
        // Auth（cdn-service）
        endpoint(
            "account_login_cn",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account/login",
            false,
            "中国区账号登录（邮箱/手机号）。",
        ),
        endpoint(
            "account_login_global",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account/global/login",
            false,
            "国际/港澳台/日本区账号登录（邮箱）。",
        ),
        endpoint(
            "account_register_cn",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account",
            false,
            "中国区账号注册。",
        ),
        endpoint(
            "account_delete",
            "DELETE",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account",
            true,
            "注销当前账号。",
        ),
        endpoint(
            "account_register_global",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account/global",
            false,
            "国际区账号注册。",
        ),
        endpoint(
            "sms_send_v2",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v1/sms/sendV2",
            false,
            "发送短信验证码（successCode: 200）。",
        ),
        endpoint(
            "email_send",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v1/email/send",
            false,
            "发送邮箱验证码（successCode: 200）。",
        ),
        endpoint(
            "account_mine",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account/mine",
            true,
            "获取当前登录用户信息。",
        ),
        endpoint(
            "account_refresh",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account/refresh",
            true,
            "使用 refreshToken 刷新会话令牌（应在过期前 5 分钟触发）。",
        ),
        endpoint(
            "account_logout",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account/logout",
            true,
            "退出登录。",
        ),
        endpoint(
            "account_forgot_password",
            "PATCH",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account/forgotpass",
            false,
            "找回或重置账号密码。",
        ),
        endpoint(
            "account_bind_phone",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/account/bindPhone",
            true,
            "绑定手机号。",
        ),
        // CommunityPEQ（cdn-service api/v2/）
        endpoint(
            "peq_configs_all",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs/all",
            false,
            "分页浏览或搜索社区 PEQ 配置（参数 pageIndex/pageSize/productUuid/title/tagUuid/orderType/isDesc/type）。",
        ),
        endpoint(
            "peq_config_detail",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs/{id}",
            false,
            "获取单条社区 PEQ 详情。",
        ),
        endpoint(
            "peq_configs_mine",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs/mine",
            true,
            "获取当前用户上传的 PEQ 列表。",
        ),
        endpoint(
            "peq_config_create",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs",
            true,
            "上传并发布新社区 PEQ 配置。",
        ),
        endpoint(
            "peq_config_delete",
            "DELETE",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs/{id}",
            true,
            "删除我发布的社区 PEQ 配置。",
        ),
        endpoint(
            "peq_config_add_like",
            "PATCH",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs/{id}/addLike",
            true,
            "为社区 PEQ 点赞。",
        ),
        endpoint(
            "peq_config_cancel_like",
            "PATCH",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs/{id}/cancelLike",
            true,
            "取消社区 PEQ 点赞。",
        ),
        endpoint(
            "peq_config_add_favorite",
            "PATCH",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs/{id}/addFavorite",
            true,
            "收藏社区 PEQ。",
        ),
        endpoint(
            "peq_config_cancel_favorite",
            "PATCH",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs/{id}/cancelFavorite",
            true,
            "取消收藏社区 PEQ。",
        ),
        endpoint(
            "peq_config_add_download_count",
            "PATCH",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-configs/{id}/addDownloadCount",
            false,
            "递增社区 PEQ 下载/应用次数。",
        ),
        endpoint(
            "peq_config_favorites_list",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-config-favorites/list",
            true,
            "获取当前用户收藏的社区 PEQ 列表。",
        ),
        endpoint(
            "peq_config_comments_all",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-config-comments/all",
            false,
            "获取调音评论列表。",
        ),
        endpoint(
            "peq_config_comment_create",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-config-comments",
            true,
            "发表调音评论。",
        ),
        endpoint(
            "peq_config_tags_list",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-config-tags/list",
            false,
            "获取 PEQ 标签列表。",
        ),
        endpoint(
            "peq_config_tags_typelist",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/peq-config-tags/typelist",
            false,
            "获取 PEQ 标签分类列表。",
        ),
        endpoint(
            "headphone_models_list",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/headphone-models/list",
            false,
            "获取适用设备型号列表。",
        ),
        endpoint(
            "community_file_upload",
            "POST",
            CDN_SERVICE_BASE_URL,
            "/api/v2/file/{type}",
            true,
            "上传社区文件（peq-config-file 或 freq-response-file）。",
        ),
        // ReferenceCurves
        endpoint(
            "ref_response_list",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/refresponse/list",
            false,
            "获取官方与社区参考/目标频响曲线列表。",
        ),
        endpoint(
            "ref_response_mine",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v2/refresponse/mine",
            true,
            "获取我的参考曲线。",
        ),
        endpoint(
            "response_lib_all",
            "GET",
            CDN_SERVICE_BASE_URL,
            "/api/v1/responselib/all",
            false,
            "获取全部频响库索引。",
        ),
        endpoint(
            "freq_response_mine",
            "GET",
            CDN_SERVICE_BASE_URL,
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

/// 社区与认证接口通用的响应信封（`{ code, desc, message, data }`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ApiEnvelopeResponse<T> {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub desc: Option<String>,
    pub data: Option<T>,
}

impl<T> ApiEnvelopeResponse<T> {
    /// 返回信封中的业务提示信息（优先 `message`，回退 `desc`）。
    pub fn display_message(&self) -> Option<&str> {
        self.message
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.desc.as_deref().filter(|s| !s.trim().is_empty()))
    }
}

/// 社区 PEQ 分页响应（`{ list, total }`，兼容字符串或数字 `total`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PeqConfigPageResponse {
    #[serde(default)]
    pub list: Vec<CommunityPeqConfig>,
    #[serde(default, deserialize_with = "deserialize_flexible_u64_default")]
    pub total: u64,
}

/// `GET /api/v2/peq-configs/all` 服务端排序维度（对齐官方 Hub `orderType` 枚举）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PeqOrderType {
    Like,
    Download,
    Favorite,
    Rating,
    Comment,
}

impl PeqOrderType {
    #[must_use]
    pub const fn as_query_str(self) -> &'static str {
        match self {
            Self::Like => "LIKE",
            Self::Download => "DOWNLOAD",
            Self::Favorite => "FAVORITE",
            Self::Rating => "RATING",
            Self::Comment => "COMMENT",
        }
    }
}

/// `GET /api/v2/peq-configs/all` 预设来源/精选过滤类型（对齐官方 Hub `type` 查询参数）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PeqConfigType {
    Star,
    Official,
    User,
    Private,
}

impl PeqConfigType {
    #[must_use]
    pub const fn as_query_str(self) -> &'static str {
        match self {
            Self::Star => "STAR",
            Self::Official => "OFFICIAL",
            Self::User => "USER",
            Self::Private => "PRIVATE",
        }
    }
}

/// `GET /api/v2/peq-configs/all` 分页、排序与筛选参数。
///
/// 线上 `cdn-service` 实际接收 `pageIndex`、`pageSize`、驼峰 `productUuid`、`title`、
/// `tagUuid`、`orderType`、`isDesc` 与 `type`；
/// `model` 字段支持直接传入产品 UUID 或 `"MM3A"` / `"MD-SP-007"` 别名，由客户端自动映射至 `productUuid`。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeqListQuery {
    #[serde(skip_serializing_if = "Option::is_none", alias = "pageIndex")]
    pub page: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", alias = "title")]
    pub keyword: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", alias = "productUuid")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", alias = "tagUuid")]
    pub tag_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_type: Option<PeqOrderType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_desc: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", rename = "type")]
    pub config_type: Option<PeqConfigType>,
}

impl PeqListQuery {
    /// 构造默认针对 MM3A（`MM3A_PRODUCT_UUID`）的社区查询。
    #[must_use]
    pub fn for_mm3a() -> Self {
        Self::for_product_uuid(MM3A_PRODUCT_UUID)
    }

    /// 构造指定 `productUuid` 的社区查询。
    #[must_use]
    pub fn for_product_uuid(product_uuid: impl Into<String>) -> Self {
        Self {
            model: Some(product_uuid.into()),
            ..Self::default()
        }
    }

    /// 设置 `pageIndex`（1-based）与 `pageSize`。
    #[must_use]
    pub const fn with_page(mut self, page_index: u32, page_size: u32) -> Self {
        self.page = Some(page_index);
        self.page_size = Some(page_size);
        self
    }

    /// 设置搜索关键词（空白字符串自动归一化为 `None`）。
    #[must_use]
    pub fn with_keyword(mut self, keyword: Option<String>) -> Self {
        self.keyword = keyword
            .map(|k| k.trim().to_owned())
            .filter(|k| !k.is_empty());
        self
    }

    /// 设置服务端排序字段与方向（对应 `orderType` 与 `isDesc`）。
    #[must_use]
    pub const fn with_order(mut self, order_type: PeqOrderType, is_desc: bool) -> Self {
        self.order_type = Some(order_type);
        self.is_desc = Some(is_desc);
        self
    }

    /// 设置预设类型过滤（如 `PeqConfigType::Star` 对应 `type=STAR` 精选）。
    #[must_use]
    pub const fn with_config_type(mut self, config_type: PeqConfigType) -> Self {
        self.config_type = Some(config_type);
        self
    }

    /// 解析用于线上 `productUuid` 查询参数的值：将 `"MM3A"` / `"MD-SP-007"` 归一化为真实 MM3A UUID。
    #[must_use]
    pub fn resolved_product_uuid(&self) -> Option<String> {
        let trimmed = self.model.as_deref()?.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.eq_ignore_ascii_case("mm3a")
            || trimmed.eq_ignore_ascii_case("md-sp-007")
            || trimmed.eq_ignore_ascii_case("moondrop mm3a")
        {
            return Some(MM3A_PRODUCT_UUID.to_owned());
        }
        Some(trimmed.to_owned())
    }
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

/// 兼容整数、非负浮点或数字字符串（如线上 `"0"`）的 `u64` 反序列化包装器。
#[derive(Debug, Clone, Copy)]
struct FlexU64(u64);

impl<'de> Deserialize<'de> for FlexU64 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexU64;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("无符号整数或数字字符串")
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(FlexU64(v))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                u64::try_from(v)
                    .map(FlexU64)
                    .map_err(|_| E::custom(format!("计数字段不能为负数：{v}")))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    return Ok(FlexU64(0));
                }
                trimmed
                    .parse::<u64>()
                    .map(FlexU64)
                    .map_err(|_| E::custom(format!("无效的无符号整数字段：`{v}`")))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

fn deserialize_flexible_u64_default<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<FlexU64>::deserialize(deserializer)?.map_or(0, |v| v.0))
}

/// 兼容数字或数字字符串的 `f32` 反序列化包装器（拒绝 `NaN`/`Inf` 以外的非法文本）。
#[derive(Debug, Clone, Copy)]
struct FlexF32(f32);

impl<'de> Deserialize<'de> for FlexF32 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexF32;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("浮点数或数字字符串")
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_possible_truncation)]
                Ok(FlexF32(v as f32))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_precision_loss)]
                Ok(FlexF32(v as f32))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_precision_loss)]
                Ok(FlexF32(v as f32))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                v.trim()
                    .parse::<f32>()
                    .map(FlexF32)
                    .map_err(|_| E::custom(format!("无效的浮点数值：`{v}`")))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 兼容整数、浮点或数字字符串的频率（Hz，`u16`）反序列化包装器。
#[derive(Debug, Clone, Copy)]
struct FlexFreqHz(u16);

impl<'de> Deserialize<'de> for FlexFreqHz {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        fn from_f64<E: serde::de::Error>(v: f64) -> Result<FlexFreqHz, E> {
            if !v.is_finite() || v < 0.0 || v > f64::from(u16::MAX) {
                return Err(E::custom(format!("频率值超出 u16 合法范围：{v}")));
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            Ok(FlexFreqHz(v.round() as u16))
        }

        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexFreqHz;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("频率数值或数字字符串")
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                u16::try_from(v)
                    .map(FlexFreqHz)
                    .map_err(|_| E::custom(format!("频率值超出 u16 范围：{v}")))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                u16::try_from(v)
                    .map(FlexFreqHz)
                    .map_err(|_| E::custom(format!("频率值超出 u16 范围：{v}")))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                from_f64(v)
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                let trimmed = v.trim();
                if let Ok(u) = trimmed.parse::<u16>() {
                    return Ok(FlexFreqHz(u));
                }
                let f = trimmed
                    .parse::<f64>()
                    .map_err(|_| E::custom(format!("无效的频率字符串：`{v}`")))?;
                from_f64(f)
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 兼容整数、浮点或数字字符串的 `f64` 反序列化包装器。
#[derive(Debug, Clone, Copy)]
struct FlexF64(f64);

impl<'de> Deserialize<'de> for FlexF64 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexF64;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("浮点数或数字字符串")
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                if v.is_finite() {
                    Ok(FlexF64(v))
                } else {
                    Err(E::custom("浮点数值必须为有限数"))
                }
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_precision_loss)]
                Ok(FlexF64(v as f64))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_precision_loss)]
                Ok(FlexF64(v as f64))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    return Ok(FlexF64(0.0));
                }
                let parsed = trimmed
                    .parse::<f64>()
                    .map_err(|_| E::custom(format!("无效的浮点数值：`{v}`")))?;
                if parsed.is_finite() {
                    Ok(FlexF64(parsed))
                } else {
                    Err(E::custom("浮点数值必须为有限数"))
                }
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 兼容整数或数字字符串的 `i32` 反序列化包装器。
#[derive(Debug, Clone, Copy)]
struct FlexI32(i32);

impl<'de> Deserialize<'de> for FlexI32 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexI32;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("有符号整数或数字字符串")
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                i32::try_from(v)
                    .map(FlexI32)
                    .map_err(|_| E::custom(format!("整数值超出 i32 范围：{v}")))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                i32::try_from(v)
                    .map(FlexI32)
                    .map_err(|_| E::custom(format!("整数值超出 i32 范围：{v}")))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    return Ok(FlexI32(0));
                }
                trimmed
                    .parse::<i32>()
                    .map(FlexI32)
                    .map_err(|_| E::custom(format!("无效的有符号整数字段：`{v}`")))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 兼容字符串或整数 ID（如详情接口返回整数 `id: 225565`）。
#[derive(Debug, Clone)]
struct FlexId(String);

impl<'de> Deserialize<'de> for FlexId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexId;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("字符串或整数 ID")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(FlexId(v.to_owned()))
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(FlexId(v))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(FlexId(v.to_string()))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(FlexId(v.to_string()))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 将官方 Hub `peq-config-file/*.txt` 数值编码（与官方 JS `ai` 表及固件 `XCOD+0x97AFC`
/// 内部字节完全一致）或文本枚举名解析为 [`FilterType`]。
///
/// 数值映射：`0=Peaking, 1=LowPass, 2=HighPass, 3=LowShelf, 4=HighShelf, 255/-1=Off`。
fn parse_community_filter_code(code: i64) -> Option<FilterType> {
    match code {
        0 => Some(FilterType::Peaking),
        1 => Some(FilterType::LowPass),
        2 => Some(FilterType::HighPass),
        3 => Some(FilterType::LowShelf),
        4 => Some(FilterType::HighShelf),
        -1 | 255 => Some(FilterType::Off),
        _ => None,
    }
}

fn parse_community_filter_str(raw: &str) -> Option<FilterType> {
    let trimmed = raw.trim();
    if let Ok(code) = trimmed.parse::<i64>() {
        return parse_community_filter_code(code);
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "off" | "disabled" => Some(FilterType::Off),
        "low_shelf" | "lowshelf" | "low_shelf_2" | "lsq" => Some(FilterType::LowShelf),
        "peak" | "peaking" | "pk" => Some(FilterType::Peaking),
        "high_shelf" | "highshelf" | "high_shelf_2" | "hsq" => Some(FilterType::HighShelf),
        "low_pass" | "lowpass" | "low_pass_2" | "lpq" => Some(FilterType::LowPass),
        "high_pass" | "highpass" | "high_pass_2" | "hpq" => Some(FilterType::HighPass),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
struct FlexFilterType(FilterType);

impl<'de> Deserialize<'de> for FlexFilterType {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexFilterType;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("滤波器类型枚举字符串或数字编码（0..=4 / 255）")
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                parse_community_filter_code(v)
                    .map(FlexFilterType)
                    .ok_or_else(|| E::custom(format!("未知的社区滤波器数值编码：`{v}`")))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                i64::try_from(v)
                    .ok()
                    .and_then(parse_community_filter_code)
                    .map(FlexFilterType)
                    .ok_or_else(|| E::custom(format!("未知的社区滤波器数值编码：`{v}`")))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                parse_community_filter_str(v)
                    .map(FlexFilterType)
                    .ok_or_else(|| E::custom(format!("未知的社区滤波器类型：`{v}`")))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 社区分享配置中的单个 `PEQ` 频段。
///
/// 反序列化同时兼容：
/// - `OpenAPI` / 内联结构：`{ freqHz, q, gainDb, filterType }`；
/// - 线上静态 CDN `.txt` 文件结构：`{ id, frequency, q, gain, filter }`（支持数字字符串）。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CommunityPeqBand {
    pub freq_hz: u16,
    pub q: f32,
    pub gain_db: f32,
    pub filter_type: FilterType,
}

#[derive(Deserialize)]
struct RawCommunityPeqBand {
    #[serde(default)]
    freq_hz: Option<FlexFreqHz>,
    #[serde(default, rename = "freqHz")]
    freq_hz_camel: Option<FlexFreqHz>,
    #[serde(default)]
    frequency: Option<FlexFreqHz>,
    #[serde(default)]
    q: Option<FlexF32>,
    #[serde(default)]
    gain_db: Option<FlexF32>,
    #[serde(default, rename = "gainDb")]
    gain_db_camel: Option<FlexF32>,
    #[serde(default)]
    gain: Option<FlexF32>,
    #[serde(default)]
    filter_type: Option<FlexFilterType>,
    #[serde(default, rename = "filterType")]
    filter_type_camel: Option<FlexFilterType>,
    #[serde(default)]
    filter: Option<FlexFilterType>,
}

impl<'de> Deserialize<'de> for CommunityPeqBand {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawCommunityPeqBand::deserialize(deserializer)?;
        let freq_hz = raw
            .freq_hz
            .or(raw.freq_hz_camel)
            .or(raw.frequency)
            .ok_or_else(|| serde::de::Error::missing_field("freqHz / frequency"))?
            .0;
        let q = raw.q.ok_or_else(|| serde::de::Error::missing_field("q"))?.0;
        let gain_db = raw
            .gain_db
            .or(raw.gain_db_camel)
            .or(raw.gain)
            .ok_or_else(|| serde::de::Error::missing_field("gainDb / gain"))?
            .0;
        let filter_type = raw
            .filter_type
            .or(raw.filter_type_camel)
            .or(raw.filter)
            .ok_or_else(|| serde::de::Error::missing_field("filterType / filter"))?
            .0;
        Ok(Self {
            freq_hz,
            q,
            gain_db,
            filter_type,
        })
    }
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

/// 解析官方静态 CDN `peq-config-file/*.txt` JSON 文本为 `Vec<CommunityPeqBand>`。
///
/// 兼容顶层数组（线上实测格式：`[{"id":"0","frequency":"185","gain":"-4.8","q":"0.71","filter":"4"}, ...]`）
/// 以及包裹在 `{ "bands": [...] }` / `{ "data": [...] }` 内的对象格式。
pub fn parse_peq_file_json(text: &str) -> Result<Vec<CommunityPeqBand>, CommunityError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(CommunityError::Decode {
            endpoint: "GET peq-config-file".to_owned(),
            message: "PEQ 配置文件内容为空".to_owned(),
        });
    }
    let val: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|err| CommunityError::Decode {
            endpoint: "GET peq-config-file".to_owned(),
            message: format!("PEQ 配置文件 JSON 解析失败：{err}"),
        })?;

    let bands_val = if val.is_array() {
        val
    } else if let Some(arr) = val.get("bands").filter(|v| v.is_array()) {
        arr.clone()
    } else if let Some(arr) = val.get("data").filter(|v| v.is_array()) {
        arr.clone()
    } else {
        return Err(CommunityError::Decode {
            endpoint: "GET peq-config-file".to_owned(),
            message: "PEQ 配置文件顶层既非 JSON 数组也未包含 bands 数组".to_owned(),
        });
    };

    serde_json::from_value(bands_val).map_err(|err| CommunityError::Decode {
        endpoint: "GET peq-config-file".to_owned(),
        message: format!("PEQ 频段条目反序列化失败：{err}"),
    })
}

/// 兼容纯字符串标签与线上对象标签（`{ uuid, name }` / `{ uuid, title, type }`）。
#[derive(Deserialize)]
#[serde(untagged)]
enum RawTagItem {
    Plain(String),
    Object {
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        name: Option<String>,
    },
}

impl RawTagItem {
    fn into_label(self) -> Option<String> {
        let label = match self {
            Self::Plain(s) => Some(s),
            Self::Object { title, name } => title
                .filter(|s| !s.trim().is_empty())
                .or_else(|| name.filter(|s| !s.trim().is_empty())),
        }?;
        let trimmed = label.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    }
}

/// 社区分享的 `PEQ` 配置（`api/v2/peq-configs/...`）。
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CommunityPeqConfig {
    pub id: String,
    pub product_uuid: String,
    pub title: String,
    pub description: String,
    pub author_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_uuid: Option<String>,
    pub tags: Vec<String>,
    pub pre_gain_db: f32,
    pub bands: Vec<CommunityPeqBand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub likes_count: u64,
    pub favorites_count: u64,
    pub downloads_count: u64,
    pub comments_count: u64,
    #[serde(default)]
    pub score: f64,
    #[serde(default)]
    pub score_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    pub is_liked: bool,
    pub is_favorited: bool,
    pub is_featured: bool,
}

#[derive(Deserialize)]
struct RawCommunityPeqConfig {
    #[serde(default)]
    uuid: Option<String>,
    #[serde(default)]
    id: Option<FlexId>,
    #[serde(default)]
    product_uuid: Option<String>,
    #[serde(default, rename = "productUuid")]
    product_uuid_camel: Option<String>,
    #[serde(default)]
    productuuid: Option<String>,
    #[serde(default, rename = "deviceModel")]
    device_model: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    desc: Option<String>,
    #[serde(default)]
    author_name: Option<String>,
    #[serde(default, rename = "authorName")]
    author_name_camel: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    profilepic: Option<String>,
    #[serde(default, rename = "profilePic")]
    profile_pic_camel: Option<String>,
    #[serde(default, rename = "authorAvatar")]
    author_avatar_camel: Option<String>,
    #[serde(default)]
    author_avatar: Option<String>,
    #[serde(default)]
    avatar: Option<String>,
    #[serde(default, rename = "userUuid")]
    user_uuid_camel: Option<String>,
    #[serde(default)]
    useruuid: Option<String>,
    #[serde(default, rename = "authorUuid")]
    author_uuid_camel: Option<String>,
    #[serde(default)]
    author_uuid: Option<String>,
    #[serde(default)]
    tags: Option<Vec<RawTagItem>>,
    #[serde(default, rename = "newTags")]
    new_tags: Option<Vec<RawTagItem>>,
    #[serde(default)]
    pre_gain_db: Option<FlexF32>,
    #[serde(default, rename = "preGainDb")]
    pre_gain_db_camel: Option<FlexF32>,
    #[serde(default)]
    pregain: Option<FlexF32>,
    #[serde(default)]
    bands: Option<Vec<CommunityPeqBand>>,
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    likes_count: Option<FlexU64>,
    #[serde(default, rename = "likesCount")]
    likes_count_camel: Option<FlexU64>,
    #[serde(default, rename = "likeCount")]
    like_count_camel: Option<FlexU64>,
    #[serde(default)]
    like: Option<FlexU64>,
    #[serde(default)]
    favorites_count: Option<FlexU64>,
    #[serde(default, rename = "favoritesCount")]
    favorites_count_camel: Option<FlexU64>,
    #[serde(default, rename = "favoriteCount")]
    favorite_count_camel: Option<FlexU64>,
    #[serde(default)]
    favorite: Option<FlexU64>,
    #[serde(default)]
    downloads_count: Option<FlexU64>,
    #[serde(default, rename = "downloadsCount")]
    downloads_count_camel: Option<FlexU64>,
    #[serde(default, rename = "downloadCount")]
    download_count_camel: Option<FlexU64>,
    #[serde(default)]
    downloadcount: Option<FlexU64>,
    #[serde(default)]
    comments_count: Option<FlexU64>,
    #[serde(default, rename = "commentsCount")]
    comments_count_camel: Option<FlexU64>,
    #[serde(default, rename = "commentCount")]
    comment_count_camel: Option<FlexU64>,
    #[serde(default)]
    comment_count: Option<FlexU64>,
    #[serde(default)]
    score: Option<FlexF64>,
    #[serde(default)]
    score_count: Option<FlexU64>,
    #[serde(default, rename = "scoreCount")]
    score_count_camel: Option<FlexU64>,
    #[serde(default, rename = "createdAt")]
    created_at_camel: Option<String>,
    #[serde(default, rename = "createTime")]
    create_time_camel: Option<String>,
    #[serde(default, rename = "updatedAt")]
    updated_at_camel: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    is_liked: Option<bool>,
    #[serde(default, rename = "isLiked")]
    is_liked_camel: Option<bool>,
    #[serde(default)]
    is_favorited: Option<bool>,
    #[serde(default, rename = "isFavorited")]
    is_favorited_camel: Option<bool>,
    #[serde(default)]
    is_featured: Option<bool>,
    #[serde(default, rename = "isFeatured")]
    is_featured_camel: Option<bool>,
    #[serde(default, rename = "type")]
    item_type: Option<String>,
}

fn first_non_empty(candidates: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    candidates
        .into_iter()
        .flatten()
        .map(|s| s.trim().to_owned())
        .find(|s| !s.is_empty())
}

impl<'de> Deserialize<'de> for CommunityPeqConfig {
    #[allow(clippy::too_many_lines)]
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawCommunityPeqConfig::deserialize(deserializer)?;
        let id = first_non_empty([raw.uuid, raw.id.map(|v| v.0)])
            .ok_or_else(|| serde::de::Error::missing_field("uuid / id"))?;
        let product_uuid = first_non_empty([
            raw.product_uuid_camel,
            raw.product_uuid,
            raw.productuuid,
            raw.device_model,
        ])
        .unwrap_or_default();
        let title = first_non_empty([raw.title, raw.name]).unwrap_or_default();
        let description = first_non_empty([raw.description, raw.desc]).unwrap_or_default();
        let author_name = first_non_empty([
            raw.author_name,
            raw.author_name_camel,
            raw.author,
            raw.username,
        ])
        .unwrap_or_default();
        let author_avatar = first_non_empty([
            raw.profilepic,
            raw.profile_pic_camel,
            raw.author_avatar_camel,
            raw.author_avatar,
            raw.avatar,
        ]);
        let author_uuid = first_non_empty([
            raw.user_uuid_camel,
            raw.useruuid,
            raw.author_uuid_camel,
            raw.author_uuid,
        ]);

        let new_tag_labels: Vec<String> = raw
            .new_tags
            .unwrap_or_default()
            .into_iter()
            .filter_map(RawTagItem::into_label)
            .collect();
        let tags = if new_tag_labels.is_empty() {
            raw.tags
                .unwrap_or_default()
                .into_iter()
                .filter_map(RawTagItem::into_label)
                .collect()
        } else {
            new_tag_labels
        };

        let pre_gain_db = raw
            .pre_gain_db
            .or(raw.pre_gain_db_camel)
            .or(raw.pregain)
            .map_or(0.0, |v| v.0);
        let file = raw
            .file
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());

        let likes_count = raw
            .likes_count
            .or(raw.likes_count_camel)
            .or(raw.like_count_camel)
            .or(raw.like)
            .map_or(0, |v| v.0);
        let favorites_count = raw
            .favorites_count
            .or(raw.favorites_count_camel)
            .or(raw.favorite_count_camel)
            .or(raw.favorite)
            .map_or(0, |v| v.0);
        let downloads_count = raw
            .downloads_count
            .or(raw.downloads_count_camel)
            .or(raw.download_count_camel)
            .or(raw.downloadcount)
            .map_or(0, |v| v.0);
        let comments_count = raw
            .comments_count
            .or(raw.comments_count_camel)
            .or(raw.comment_count_camel)
            .or(raw.comment_count)
            .map_or(0, |v| v.0);
        let score = raw.score.map_or(0.0, |v| v.0);
        let score_count = raw.score_count.or(raw.score_count_camel).map_or(0, |v| v.0);
        let created_at = first_non_empty([
            raw.created_at_camel,
            raw.create_time_camel,
            raw.updated_at_camel,
            raw.created_at,
        ]);

        let is_liked = raw.is_liked.or(raw.is_liked_camel).unwrap_or(false);
        let is_favorited = raw.is_favorited.or(raw.is_favorited_camel).unwrap_or(false);
        let is_official = raw
            .item_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("official"));
        let is_featured = raw.is_featured.or(raw.is_featured_camel).unwrap_or(false) || is_official;

        Ok(Self {
            id,
            product_uuid,
            title,
            description,
            author_name,
            author_avatar,
            author_uuid,
            tags,
            pre_gain_db,
            bands: raw.bands.unwrap_or_default(),
            file,
            likes_count,
            favorites_count,
            downloads_count,
            comments_count,
            score,
            score_count,
            created_at,
            is_liked,
            is_favorited,
            is_featured,
        })
    }
}

/// `/api/v2/account/mine` 返回的当前登录用户资料（宽容兼容多别名字段）。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityAccountProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_pic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
}

#[derive(Deserialize)]
struct RawCommunityAccountProfile {
    #[serde(default, rename = "userUuid")]
    user_uuid_camel: Option<String>,
    #[serde(default)]
    useruuid: Option<String>,
    #[serde(default)]
    user_uuid: Option<String>,
    #[serde(default)]
    uuid: Option<String>,
    #[serde(default)]
    id: Option<FlexId>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default, rename = "userName")]
    user_name_camel: Option<String>,
    #[serde(default)]
    user_name: Option<String>,
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default, rename = "nickName")]
    nick_name_camel: Option<String>,
    #[serde(default)]
    nick_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    mail: Option<String>,
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    mobile: Option<String>,
    #[serde(default, rename = "phoneNumber")]
    phone_number: Option<String>,
    #[serde(default)]
    profilepic: Option<String>,
    #[serde(default, rename = "profilePic")]
    profile_pic_camel: Option<String>,
    #[serde(default)]
    profile_pic: Option<String>,
    #[serde(default)]
    avatar: Option<String>,
    #[serde(default, rename = "avatarUrl")]
    avatar_url: Option<String>,
    #[serde(default, rename = "headImg")]
    head_img: Option<String>,
    #[serde(default)]
    headimg: Option<String>,
    #[serde(default)]
    bio: Option<String>,
    #[serde(default)]
    desc: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    signature: Option<String>,
    #[serde(default)]
    user: Option<Box<Self>>,
}

impl RawCommunityAccountProfile {
    fn into_profile(self) -> CommunityAccountProfile {
        let nested = self.user.map(|u| u.into_profile());
        let nested_ref = nested.as_ref();
        CommunityAccountProfile {
            user_uuid: first_non_empty([
                self.user_uuid_camel,
                self.useruuid,
                self.user_uuid,
                self.uuid,
                self.id.map(|v| v.0),
                nested_ref.and_then(|n| n.user_uuid.clone()),
            ]),
            username: first_non_empty([
                self.username,
                self.user_name_camel,
                self.user_name,
                nested_ref.and_then(|n| n.username.clone()),
            ]),
            nickname: first_non_empty([
                self.nickname,
                self.nick_name_camel,
                self.nick_name,
                nested_ref.and_then(|n| n.nickname.clone()),
            ]),
            email: first_non_empty([
                self.email,
                self.mail,
                nested_ref.and_then(|n| n.email.clone()),
            ]),
            phone: first_non_empty([
                self.phone,
                self.mobile,
                self.phone_number,
                nested_ref.and_then(|n| n.phone.clone()),
            ]),
            profile_pic: first_non_empty([
                self.profilepic,
                self.profile_pic_camel,
                self.profile_pic,
                self.avatar,
                self.avatar_url,
                self.head_img,
                self.headimg,
                nested_ref.and_then(|n| n.profile_pic.clone()),
            ]),
            bio: first_non_empty([
                self.bio,
                self.desc,
                self.description,
                self.signature,
                nested_ref.and_then(|n| n.bio.clone()),
            ]),
        }
    }
}

impl<'de> Deserialize<'de> for CommunityAccountProfile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawCommunityAccountProfile::deserialize(deserializer)?;
        Ok(raw.into_profile())
    }
}

/// 线上 `/api/v2/peq-config-tags/list` 返回的强类型标签条目（对齐 `{uuid, title, type, icon, sortOrder}`）。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityTagItem {
    pub uuid: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub sort_order: i32,
}

#[derive(Deserialize)]
struct RawCommunityTagItem {
    #[serde(default)]
    uuid: Option<String>,
    #[serde(default)]
    id: Option<FlexId>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, rename = "type")]
    item_type: Option<String>,
    #[serde(default, rename = "tagType")]
    tag_type_camel: Option<String>,
    #[serde(default)]
    tag_type: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default, rename = "sortOrder")]
    sort_order_camel: Option<FlexI32>,
    #[serde(default)]
    sort_order: Option<FlexI32>,
}

impl<'de> Deserialize<'de> for CommunityTagItem {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawCommunityTagItem::deserialize(deserializer)?;
        let uuid = first_non_empty([raw.uuid, raw.id.map(|v| v.0)])
            .ok_or_else(|| serde::de::Error::missing_field("uuid / id"))?;
        let title = first_non_empty([raw.title, raw.name])
            .ok_or_else(|| serde::de::Error::missing_field("title / name"))?;
        let tag_type = first_non_empty([raw.item_type, raw.tag_type_camel, raw.tag_type]);
        let icon = first_non_empty([raw.icon]);
        let sort_order = raw.sort_order_camel.or(raw.sort_order).map_or(0, |v| v.0);
        Ok(Self {
            uuid,
            title,
            tag_type,
            icon,
            sort_order,
        })
    }
}

/// 线上 `/api/v2/refresponse/list` 返回的强类型参考曲线目录条目（对齐 `{uuid, name, file, tags, type}`）。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReferenceCurveCatalogItem {
    pub uuid: String,
    pub name: String,
    pub file: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub source_type: String,
}

#[derive(Deserialize)]
struct RawReferenceCurveCatalogItem {
    #[serde(default)]
    uuid: Option<String>,
    #[serde(default)]
    id: Option<FlexId>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    file: Option<String>,
    #[serde(default, rename = "fileUrl")]
    file_url: Option<String>,
    #[serde(default)]
    tags: Option<Vec<RawTagItem>>,
    #[serde(default, rename = "type")]
    item_type: Option<String>,
    #[serde(default, rename = "sourceType")]
    source_type_camel: Option<String>,
    #[serde(default)]
    source_type: Option<String>,
}

impl<'de> Deserialize<'de> for ReferenceCurveCatalogItem {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawReferenceCurveCatalogItem::deserialize(deserializer)?;
        let uuid = first_non_empty([raw.uuid, raw.id.map(|v| v.0)])
            .ok_or_else(|| serde::de::Error::missing_field("uuid / id"))?;
        let name = first_non_empty([raw.name, raw.title])
            .ok_or_else(|| serde::de::Error::missing_field("name / title"))?;
        let file = first_non_empty([raw.file, raw.file_url])
            .ok_or_else(|| serde::de::Error::missing_field("file"))?;
        let tags = raw
            .tags
            .unwrap_or_default()
            .into_iter()
            .filter_map(RawTagItem::into_label)
            .collect();
        let source_type = first_non_empty([raw.item_type, raw.source_type_camel, raw.source_type])
            .unwrap_or_default();
        Ok(Self {
            uuid,
            name,
            file,
            tags,
            source_type,
        })
    }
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
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CommunityComment {
    pub id: String,
    pub config_id: String,
    pub author_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    pub content: String,
    pub created_at_ms: i64,
}

#[derive(Deserialize)]
struct RawCommentAuthorObject {
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default, rename = "nickName")]
    nick_name_camel: Option<String>,
    #[serde(default)]
    nick_name: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default, rename = "userName")]
    user_name_camel: Option<String>,
    #[serde(default)]
    user_name: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    profilepic: Option<String>,
    #[serde(default, rename = "profilePic")]
    profile_pic_camel: Option<String>,
    #[serde(default)]
    profile_pic: Option<String>,
    #[serde(default)]
    avatar: Option<String>,
    #[serde(default, rename = "avatarUrl")]
    avatar_url_camel: Option<String>,
    #[serde(default)]
    avatar_url: Option<String>,
    #[serde(default, rename = "headImg")]
    head_img: Option<String>,
    #[serde(default)]
    headimg: Option<String>,
}

impl RawCommentAuthorObject {
    fn into_name_and_avatar(self) -> (Option<String>, Option<String>) {
        let name = first_non_empty([
            self.nickname,
            self.nick_name_camel,
            self.nick_name,
            self.username,
            self.user_name_camel,
            self.user_name,
            self.name,
        ]);
        let avatar = first_non_empty([
            self.profilepic,
            self.profile_pic_camel,
            self.profile_pic,
            self.avatar_url_camel,
            self.avatar_url,
            self.avatar,
            self.head_img,
            self.headimg,
        ]);
        (name, avatar)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawCommentAuthorField {
    Plain(String),
    Object(Box<RawCommentAuthorObject>),
}

#[derive(Deserialize)]
struct RawCommunityComment {
    #[serde(default)]
    id: Option<FlexId>,
    #[serde(default)]
    uuid: Option<FlexId>,
    #[serde(default, rename = "commentId")]
    comment_id_camel: Option<FlexId>,
    #[serde(default)]
    comment_id: Option<FlexId>,
    #[serde(default)]
    config_id: Option<FlexId>,
    #[serde(default, rename = "configId")]
    config_id_camel: Option<FlexId>,
    #[serde(default, rename = "peqConfigUuid")]
    peq_config_uuid_camel: Option<FlexId>,
    #[serde(default)]
    peq_config_uuid: Option<FlexId>,
    #[serde(default, rename = "peqConfigId")]
    peq_config_id_camel: Option<FlexId>,
    #[serde(default)]
    peq_config_id: Option<FlexId>,
    #[serde(default)]
    author_name: Option<String>,
    #[serde(default, rename = "authorName")]
    author_name_camel: Option<String>,
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default, rename = "nickName")]
    nick_name_camel: Option<String>,
    #[serde(default)]
    nick_name: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default, rename = "userName")]
    user_name_camel: Option<String>,
    #[serde(default)]
    user_name: Option<String>,
    #[serde(default)]
    author: Option<RawCommentAuthorField>,
    #[serde(default)]
    user: Option<RawCommentAuthorObject>,
    #[serde(default)]
    avatar_url: Option<String>,
    #[serde(default, rename = "avatarUrl")]
    avatar_url_camel: Option<String>,
    #[serde(default)]
    author_avatar: Option<String>,
    #[serde(default, rename = "authorAvatar")]
    author_avatar_camel: Option<String>,
    #[serde(default)]
    profilepic: Option<String>,
    #[serde(default, rename = "profilePic")]
    profile_pic_camel: Option<String>,
    #[serde(default)]
    profile_pic: Option<String>,
    #[serde(default)]
    avatar: Option<String>,
    #[serde(default, rename = "headImg")]
    head_img: Option<String>,
    #[serde(default)]
    headimg: Option<String>,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    comment: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    created_at_ms: Option<serde_json::Value>,
    #[serde(default, rename = "createdAtMs")]
    created_at_ms_camel: Option<serde_json::Value>,
    #[serde(default)]
    created_at: Option<serde_json::Value>,
    #[serde(default, rename = "createdAt")]
    created_at_camel: Option<serde_json::Value>,
    #[serde(default)]
    create_time: Option<serde_json::Value>,
    #[serde(default, rename = "createTime")]
    create_time_camel: Option<serde_json::Value>,
    #[serde(default)]
    timestamp: Option<serde_json::Value>,
    #[serde(default)]
    time: Option<serde_json::Value>,
}

/// 解析多种常见时间戳形态（Unix 毫秒 / Unix 秒 / 数字字符串 / ISO-8601 或 `YYYY-MM-DD HH:MM:SS`）。
///
/// 无法识别时返回 `None`，由调用方回退至 `0`，避免单条缺省时间戳拖垮整页评论解析。
fn parse_flexible_timestamp_ms(val: &serde_json::Value) -> Option<i64> {
    match val {
        serde_json::Value::Number(num) => {
            if let Some(raw) = num.as_i64() {
                return Some(normalize_epoch_ms(raw));
            }
            if let Some(raw) = num.as_u64().and_then(|v| i64::try_from(v).ok()) {
                return Some(normalize_epoch_ms(raw));
            }
            None
        }
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return None;
            }
            if let Ok(raw) = trimmed.parse::<i64>() {
                return Some(normalize_epoch_ms(raw));
            }
            parse_iso8601_to_epoch_ms(trimmed)
        }
        _ => None,
    }
}

/// 区分 Unix 秒级（10 位及以下）与毫秒级（11 位及以上）时间戳。
fn normalize_epoch_ms(raw: i64) -> i64 {
    if raw <= 0 {
        return 0;
    }
    if raw < 10_000_000_000 {
        raw.saturating_mul(1_000)
    } else {
        raw
    }
}

/// 零依赖解析常见 ISO-8601 / 空格分隔时间戳：`YYYY-MM-DD[T ]HH:MM:SS[.fff][Z|±HH:MM|±HHMM]`。
fn parse_iso8601_to_epoch_ms(input: &str) -> Option<i64> {
    let bytes = input.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    if bytes[4] != b'-' || bytes[7] != b'-' || bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    if bytes[10] != b'T' && bytes[10] != b't' && bytes[10] != b' ' {
        return None;
    }

    let year: i64 = input.get(0..4)?.parse().ok()?;
    let month: u32 = input.get(5..7)?.parse().ok()?;
    let day: u32 = input.get(8..10)?.parse().ok()?;
    let hour: u32 = input.get(11..13)?.parse().ok()?;
    let minute: u32 = input.get(14..16)?.parse().ok()?;
    let second: u32 = input.get(17..19)?.parse().ok()?;

    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }

    let mut rest = input.get(19..)?.trim();
    let mut millis: i64 = 0;

    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits_len = after_dot.bytes().take_while(u8::is_ascii_digit).count();
        if digits_len == 0 {
            return None;
        }
        let frac_str = after_dot.get(..digits_len)?;
        millis = match digits_len {
            1 => frac_str.parse::<i64>().ok()?.saturating_mul(100),
            2 => frac_str.parse::<i64>().ok()?.saturating_mul(10),
            _ => frac_str.get(..3)?.parse::<i64>().ok()?,
        };
        rest = after_dot.get(digits_len..)?.trim();
    }

    let tz_offset_secs: i64 = if rest.is_empty() || rest.eq_ignore_ascii_case("Z") {
        0
    } else if let Some(sign_byte) = rest.as_bytes().first().copied()
        && (sign_byte == b'+' || sign_byte == b'-')
    {
        let sign: i64 = if sign_byte == b'+' { 1 } else { -1 };
        let tz = rest.get(1..)?;
        let (tz_h, tz_m) = if tz.len() == 5 && tz.as_bytes()[2] == b':' {
            (
                tz.get(0..2)?.parse::<i64>().ok()?,
                tz.get(3..5)?.parse::<i64>().ok()?,
            )
        } else if tz.len() == 4 {
            (
                tz.get(0..2)?.parse::<i64>().ok()?,
                tz.get(2..4)?.parse::<i64>().ok()?,
            )
        } else {
            return None;
        };
        if tz_h > 23 || tz_m > 59 {
            return None;
        }
        sign * (tz_h * 3_600 + tz_m * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day)?;
    let clamped_sec = i64::from(second.min(59));
    let secs = days
        .checked_mul(86_400)?
        .checked_add(i64::from(hour) * 3_600 + i64::from(minute) * 60 + clamped_sec)?
        .checked_sub(tz_offset_secs)?;
    secs.checked_mul(1_000)?.checked_add(millis)
}

/// Howard Hinnant 公历日期转 Unix 纪元天数（1970-01-01 = 0）。
fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    let y = if month <= 2 {
        year.checked_sub(1)?
    } else {
        year
    };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

impl<'de> Deserialize<'de> for CommunityComment {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawCommunityComment::deserialize(deserializer)?;

        let id = first_non_empty([
            raw.id.map(|v| v.0),
            raw.uuid.map(|v| v.0),
            raw.comment_id_camel.map(|v| v.0),
            raw.comment_id.map(|v| v.0),
        ])
        .unwrap_or_default();

        let config_id = first_non_empty([
            raw.config_id.map(|v| v.0),
            raw.config_id_camel.map(|v| v.0),
            raw.peq_config_uuid_camel.map(|v| v.0),
            raw.peq_config_uuid.map(|v| v.0),
            raw.peq_config_id_camel.map(|v| v.0),
            raw.peq_config_id.map(|v| v.0),
        ])
        .unwrap_or_default();

        let (author_field_name, author_field_avatar) = match raw.author {
            Some(RawCommentAuthorField::Plain(s)) => (Some(s), None),
            Some(RawCommentAuthorField::Object(obj)) => obj.into_name_and_avatar(),
            None => (None, None),
        };
        let (user_name, user_avatar) = raw
            .user
            .map_or((None, None), RawCommentAuthorObject::into_name_and_avatar);

        let author_name = first_non_empty([
            raw.author_name,
            raw.author_name_camel,
            raw.nickname,
            raw.nick_name_camel,
            raw.nick_name,
            author_field_name,
            user_name,
            raw.username,
            raw.user_name_camel,
            raw.user_name,
        ])
        .unwrap_or_default();

        let avatar_url = first_non_empty([
            raw.avatar_url,
            raw.avatar_url_camel,
            raw.author_avatar,
            raw.author_avatar_camel,
            raw.profilepic,
            raw.profile_pic_camel,
            raw.profile_pic,
            raw.avatar,
            raw.head_img,
            raw.headimg,
            author_field_avatar,
            user_avatar,
        ]);

        let content = first_non_empty([raw.content, raw.comment, raw.text, raw.body, raw.message])
            .unwrap_or_default();

        let created_at_ms = [
            raw.created_at_ms.as_ref(),
            raw.created_at_ms_camel.as_ref(),
            raw.created_at.as_ref(),
            raw.created_at_camel.as_ref(),
            raw.create_time.as_ref(),
            raw.create_time_camel.as_ref(),
            raw.timestamp.as_ref(),
            raw.time.as_ref(),
        ]
        .into_iter()
        .flatten()
        .find_map(parse_flexible_timestamp_ms)
        .unwrap_or(0);

        Ok(Self {
            id,
            config_id,
            author_name,
            avatar_url,
            content,
            created_at_ms,
        })
    }
}

/// 单条调音评论提交条目（对应 `POST /api/v2/peq-config-comments` 的 `peqConfigComments` 元素）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityCommentItemPayload {
    pub comment: String,
    pub score: u8,
}

/// 发表调音评论请求载荷（`POST /api/v2/peq-config-comments`）。
///
/// 线上 `cdn-service` 严格校验 `{ peqConfigUuid, peqConfigComments: [{ comment, score }] }`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityCommentCreateRequest {
    pub peq_config_uuid: String,
    pub peq_config_comments: Vec<CommunityCommentItemPayload>,
}

impl CommunityCommentCreateRequest {
    /// 构造单条评论请求（默认评分按官方 Hub 规范限制在 `1..=5`）。
    #[must_use]
    pub fn single(
        peq_config_uuid: impl Into<String>,
        comment: impl Into<String>,
        score: u8,
    ) -> Self {
        Self {
            peq_config_uuid: peq_config_uuid.into(),
            peq_config_comments: vec![CommunityCommentItemPayload {
                comment: comment.into(),
                score: score.clamp(1, 5),
            }],
        }
    }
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
        serialize_schema::<CommunityAccountProfile>("CommunityAccountProfile")?,
        serialize_schema::<CommunityTagItem>("CommunityTagItem")?,
        serialize_schema::<ReferenceCurveCatalogItem>("ReferenceCurveCatalogItem")?,
        serialize_schema::<PeqConfigPageResponse>("PeqConfigPageResponse")?,
        serialize_schema::<CommunityConfigTag>("CommunityConfigTag")?,
        serialize_schema::<CommunityComment>("CommunityComment")?,
        serialize_schema::<CommunityCommentItemPayload>("CommunityCommentItemPayload")?,
        serialize_schema::<CommunityCommentCreateRequest>("CommunityCommentCreateRequest")?,
        serialize_schema::<PeqOrderType>("PeqOrderType")?,
        serialize_schema::<PeqConfigType>("PeqConfigType")?,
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

    #[test]
    fn deserializes_live_cdn_service_peq_config_and_txt_file_bands() {
        let live_item_json = r#"{
            "id": 225565,
            "uuid": "5e6ed30b-13cb-481a-8342-f850904fbd41",
            "title": "钻石桌面调音 Diamond Desktop",
            "file": "peq-config-file/e5Wl1D_eLNcmxdsFzG9WF.txt",
            "desc": "Cut-only desktop EQ",
            "like": "17",
            "dislike": "0",
            "favorite": "9",
            "downloadcount": "42",
            "comment_count": "3",
            "productuuid": "7898e618-1559-4bf4-8edc-79924a796906",
            "productUuid": "7898e618-1559-4bf4-8edc-79924a796906",
            "username": "thomasc",
            "type": "USER",
            "isFeatured": false,
            "isLiked": true,
            "isFavorited": false,
            "tags": [{"uuid": "t1", "name": "流行音乐"}],
            "newTags": [{"uuid": "nt1", "title": "摇滚音乐", "type": "music"}]
        }"#;

        let item: CommunityPeqConfig =
            serde_json::from_str(live_item_json).expect("应无冲突反序列化线上真实列表/详情项");
        assert_eq!(item.id, "5e6ed30b-13cb-481a-8342-f850904fbd41");
        assert_eq!(item.product_uuid, MM3A_PRODUCT_UUID);
        assert_eq!(item.title, "钻石桌面调音 Diamond Desktop");
        assert_eq!(item.description, "Cut-only desktop EQ");
        assert_eq!(item.author_name, "thomasc");
        assert_eq!(
            item.file.as_deref(),
            Some("peq-config-file/e5Wl1D_eLNcmxdsFzG9WF.txt")
        );
        assert_eq!(item.likes_count, 17);
        assert_eq!(item.favorites_count, 9);
        assert_eq!(item.downloads_count, 42);
        assert_eq!(item.comments_count, 3);
        assert!(item.is_liked);
        assert!(!item.is_favorited);
        assert!(!item.is_featured);
        assert_eq!(item.tags, vec!["摇滚音乐".to_owned()]);
        assert_eq!(item.bands, []);

        // 验证静态 CDN .txt 文件全量数值/字符串 filter 映射（严格对齐官方 Hub JS ai 表与 XCOD+0x97AFC）。
        let txt_json = r#"[
            {"id":"0","frequency":"185","gain":"-4.796875","q":"0.7109375","filter":"0"},
            {"id":"1","frequency":"80","gain":"0","q":"0.707","filter":"1"},
            {"id":"2","frequency":"12000","gain":"0","q":"0.707","filter":"2"},
            {"id":"3","frequency":"100","gain":"-2.5","q":"0.8","filter":"3"},
            {"id":"4","frequency":"8500","gain":"1.5","q":"0.9","filter":"4"},
            {"id":"5","frequency":1000,"gain":0,"q":1.0,"filter":255}
        ]"#;
        let bands = parse_peq_file_json(txt_json).expect("应成功解析 CDN PEQ .txt 文件");
        assert_eq!(bands.len(), 6);
        assert_eq!(bands[0].freq_hz, 185);
        assert!((bands[0].gain_db - (-4.796_875)).abs() < 1e-5);
        assert!((bands[0].q - 0.710_937_5).abs() < 1e-5);
        assert_eq!(bands[0].filter_type, FilterType::Peaking);
        assert_eq!(bands[1].filter_type, FilterType::LowPass);
        assert_eq!(bands[2].filter_type, FilterType::HighPass);
        assert_eq!(bands[3].filter_type, FilterType::LowShelf);
        assert_eq!(bands[4].filter_type, FilterType::HighShelf);
        assert_eq!(bands[5].filter_type, FilterType::Off);

        // 验证 PeqListQuery 别名解析
        assert_eq!(
            PeqListQuery::for_mm3a().resolved_product_uuid().as_deref(),
            Some(MM3A_PRODUCT_UUID)
        );
        let by_model = PeqListQuery {
            model: Some("MM3A".to_owned()),
            ..PeqListQuery::default()
        };
        assert_eq!(
            by_model.resolved_product_uuid().as_deref(),
            Some(MM3A_PRODUCT_UUID)
        );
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

    #[test]
    fn community_comment_deserializes_flexible_fields_and_timestamps() {
        let direct: CommunityComment = serde_json::from_str(
            r#"{
                "id": 9001,
                "peqConfigId": "preset-1",
                "authorName": "Acoustics_Lin",
                "avatarUrl": "profilepic/lin.png",
                "content": "低频收敛后书桌结像很干净",
                "createdAtMs": 1735540000123
            }"#,
        )
        .expect("标准字段评论应解析成功");
        assert_eq!(direct.id, "9001");
        assert_eq!(direct.config_id, "preset-1");
        assert_eq!(direct.author_name, "Acoustics_Lin");
        assert_eq!(direct.avatar_url.as_deref(), Some("profilepic/lin.png"));
        assert_eq!(direct.content, "低频收敛后书桌结像很干净");
        assert_eq!(direct.created_at_ms, 1_735_540_000_123);

        let nested_iso: CommunityComment = serde_json::from_str(
            r#"{
                "uuid": "cmt-iso-1",
                "user": {
                    "nickname": "KatoMonitor",
                    "profilepic": "profilepic/kato.webp"
                },
                "text": "2.4 kHz 提得很克制",
                "createdAt": "2026-03-01T18:00:00+08:00"
            }"#,
        )
        .expect("嵌套 user 与 ISO-8601 时间戳应解析成功");
        assert_eq!(nested_iso.id, "cmt-iso-1");
        assert_eq!(nested_iso.config_id, "");
        assert_eq!(nested_iso.author_name, "KatoMonitor");
        assert_eq!(
            nested_iso.avatar_url.as_deref(),
            Some("profilepic/kato.webp")
        );
        assert_eq!(nested_iso.content, "2.4 kHz 提得很克制");
        // 2026-03-01T10:00:00Z
        assert_eq!(nested_iso.created_at_ms, 1_772_359_200_000);

        let sec_ts_and_missing: CommunityComment = serde_json::from_str(
            r#"{
                "commentId": "cmt-sec",
                "author": "DeskListener",
                "comment": "试听中",
                "createTime": "1735540000"
            }"#,
        )
        .expect("秒级数字字符串时间戳应自动转为毫秒");
        assert_eq!(sec_ts_and_missing.created_at_ms, 1_735_540_000_000);
        assert_eq!(sec_ts_and_missing.avatar_url, None);

        let minimal: CommunityComment = serde_json::from_str(r#"{"content":"纯正文"}"#)
            .expect("缺省时间戳与作者字段应平滑回退");
        assert_eq!(minimal.id, "");
        assert_eq!(minimal.author_name, "");
        assert_eq!(minimal.created_at_ms, 0);
        assert_eq!(minimal.content, "纯正文");
    }

    #[test]
    fn community_comment_deserializes_official_hub_comment_item() {
        let payload = r#"{
            "uuid": "cmt-hub-001",
            "peqConfigUuid": "6c0a051c-73ad-4d86-89e1-506c2b859603",
            "nickname": "DeskHiFi",
            "profilepic": "profilepic/abc.png",
            "comment": "中频很通透",
            "score": 5,
            "createTime": 1785528164025
        }"#;
        let parsed: CommunityComment =
            serde_json::from_str(payload).expect("官方 Hub CommentItem 载荷应完整解析且兼容 score");
        assert_eq!(parsed.id, "cmt-hub-001");
        assert_eq!(parsed.config_id, "6c0a051c-73ad-4d86-89e1-506c2b859603");
        assert_eq!(parsed.author_name, "DeskHiFi");
        assert_eq!(parsed.avatar_url.as_deref(), Some("profilepic/abc.png"));
        assert_eq!(parsed.content, "中频很通透");
        assert_eq!(parsed.created_at_ms, 1_785_528_164_025);
    }
}
