//! 水月雨官方社区 API DTO、端点目录、E-10 固件过滤门禁与 `JSON Schema` 导出。

mod auth;
mod comment;
mod curve;
mod preset;
mod response;

#[cfg(feature = "schemars")]
use std::collections::BTreeMap;

use mm3a_protocol::constants::FOT_CONTAINER_SIZE;
use serde::{Deserialize, Serialize};

#[cfg(feature = "schemars")]
use crate::error::CommunityError;
use crate::region::CDN_SERVICE_BASE_URL;

pub use auth::CommunityAccountProfile;
pub use comment::{
    CommunityComment, CommunityCommentCreateRequest, CommunityCommentItemPayload,
    CommunityConfigTag, CommunityEngagementAction, CommunityTagItem,
};
pub use curve::{
    FrequencyResponseCurve, FrequencyResponsePoint, OFFICIAL_SPEAKER_TARGET_CURVES,
    ReferenceCurveCatalogItem, ReferenceResponseEntry, SpeakerTargetCurveId,
    SpeakerTargetCurveMeta, official_speaker_target_curves,
};
pub use preset::{
    CommunityPeqBand, CommunityPeqConfig, PeqConfigType, PeqListQuery, PeqOrderType,
    parse_peq_file_json,
};
pub use response::{
    ApiEnvelopeResponse, CommunityFileType, OtaCatalogFilterReport, OtaReleaseEntry,
    PeqConfigPageResponse, ProductCatalogEntry, filter_mm3a_ota_releases,
    select_mm3a_official_release,
};

/// 合法 MM3A Bluetrum `.fot` 固件容器的精确字节大小（`857,088 B`，勘误 E-10）。
pub const EXPECTED_MM3A_FOT_SIZE_BYTES: u64 = FOT_CONTAINER_SIZE as u64;
/// 官方目录已核实的 MM3A `1.2.5` 基线固件记录 UUID。
pub const MM3A_OFFICIAL_125_UUID: &str = "1ce5db76-aa13-4e9f-a9b6-00b756142dcb";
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
pub fn endpoint_catalog() -> Vec<EndpointDescriptor> {
    let mut entries = auth_endpoints();
    entries.extend(community_peq_config_endpoints());
    entries.extend(community_peq_social_endpoints());
    entries.extend(reference_curve_endpoints());
    entries.extend(catalog_ota_endpoints());
    entries
}

fn auth_endpoints() -> Vec<EndpointDescriptor> {
    vec![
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
            false,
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
    ]
}

fn community_peq_config_endpoints() -> Vec<EndpointDescriptor> {
    vec![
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
    ]
}

fn community_peq_social_endpoints() -> Vec<EndpointDescriptor> {
    vec![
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
    ]
}

fn reference_curve_endpoints() -> Vec<EndpointDescriptor> {
    vec![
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
    ]
}

fn catalog_ota_endpoints() -> Vec<EndpointDescriptor> {
    vec![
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
            path: "/api/v1/products/{productUuid}".to_owned(),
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
    use mm3a_protocol::FilterType;
    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;

    use super::*;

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

    #[test]
    fn flex_f32_rejects_nan_infinity_and_overflowing_floats() {
        for bad_band in [
            r#"{"freqHz":1000,"q":"NaN","gainDb":0.0,"filterType":"peak"}"#,
            r#"{"freqHz":1000,"q":"inf","gainDb":0.0,"filterType":"peak"}"#,
            r#"{"freqHz":1000,"q":"-inf","gainDb":0.0,"filterType":"peak"}"#,
            r#"{"freqHz":1000,"q":"1e309","gainDb":0.0,"filterType":"peak"}"#,
            r#"{"freqHz":1000,"q":1.0,"gainDb":1e308,"filterType":"peak"}"#,
        ] {
            assert!(
                serde_json::from_str::<CommunityPeqBand>(bad_band).is_err(),
                "非有限或溢出 f32 必须被 FlexF32 拒绝：{bad_band}"
            );
        }
        assert!(
            serde_json::from_str::<CommunityPeqConfig>(
                r#"{"id":"p1","preGainDb":"NaN","bands":[]}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<CommunityPeqConfig>(
                r#"{"id":"p1","preGainDb":1e308,"bands":[]}"#
            )
            .is_err()
        );
    }

    #[test]
    fn endpoint_catalog_matches_openapi_metadata_and_peq_serializes_camelcase() {
        let catalog = endpoint_catalog();
        let refresh = catalog
            .iter()
            .find(|e| e.id == "account_refresh")
            .expect("account_refresh 端点存在");
        assert!(
            !refresh.auth_required,
            "account_refresh 经 body 传递 refreshToken，不要求 Authorization/token 头"
        );
        let detail = catalog
            .iter()
            .find(|e| e.id == "catalog_product_detail")
            .expect("catalog_product_detail 端点存在");
        assert_eq!(detail.path, "/api/v1/products/{productUuid}");

        let cfg = CommunityPeqConfig {
            id: "p-camel".to_owned(),
            product_uuid: MM3A_PRODUCT_UUID.to_owned(),
            title: "Nearfield".to_owned(),
            description: "Calm".to_owned(),
            author_name: "Demo".to_owned(),
            pre_gain_db: -2.5,
            bands: vec![CommunityPeqBand {
                freq_hz: 1_000,
                q: 1.4,
                gain_db: -1.5,
                filter_type: FilterType::Peaking,
            }],
            is_liked: true,
            ..CommunityPeqConfig::default()
        };
        let wire = serde_json::to_value(&cfg).expect("序列化 CommunityPeqConfig");
        assert_eq!(wire["productUuid"], MM3A_PRODUCT_UUID);
        assert_eq!(wire["authorName"], "Demo");
        assert_eq!(wire["preGainDb"], -2.5);
        assert_eq!(wire["isLiked"], true);
        assert!(wire.get("product_uuid").is_none());
        assert!(wire.get("pre_gain_db").is_none());
        assert_eq!(wire["bands"][0]["freqHz"], 1_000);
        assert_eq!(wire["bands"][0]["gainDb"], -1.5);
        assert_eq!(wire["bands"][0]["filterType"], "Peaking");
        assert!(wire["bands"][0].get("freq_hz").is_none());
        assert!(wire["bands"][0].get("filter_type").is_none());

        let decoded: CommunityPeqConfig =
            serde_json::from_value(wire).expect("camelCase 往返反序列化应成功");
        assert_eq!(decoded.product_uuid, MM3A_PRODUCT_UUID);
        assert_eq!(decoded.author_name, "Demo");
        assert!((decoded.pre_gain_db - (-2.5)).abs() < 1e-5);
        assert_eq!(decoded.bands[0].freq_hz, 1_000);
    }
}
