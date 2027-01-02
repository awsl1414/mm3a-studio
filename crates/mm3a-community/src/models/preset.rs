//! 社区 PEQ 列表查询、频段与配置 DTO 及 CDN `.txt` 配置文件解析器。

use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
use mm3a_protocol::{FilterType, PeqBand};
use serde::{Deserialize, Deserializer, Serialize};

use super::response::{FlexF32, FlexF64, FlexFreqHz, FlexId, FlexU64, RawTagItem, first_non_empty};
use crate::error::CommunityError;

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

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                parse_community_filter_code(v)
                    .map(FlexFilterType)
                    .ok_or_else(|| E::custom(format!("未知的社区滤波器数值编码：`{v}`")))
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                i64::try_from(v)
                    .ok()
                    .and_then(parse_community_filter_code)
                    .map(FlexFilterType)
                    .ok_or_else(|| E::custom(format!("未知的社区滤波器数值编码：`{v}`")))
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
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
#[serde(rename_all = "camelCase")]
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

/// 社区分享的 `PEQ` 配置（`api/v2/peq-configs/...`）。
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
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

struct PeqEngagementCounts {
    likes: u64,
    favorites: u64,
    downloads: u64,
    comments: u64,
    score: f64,
    score_count: u64,
}

impl RawCommunityPeqConfig {
    fn resolve_tags(
        new_tags: Option<Vec<RawTagItem>>,
        tags: Option<Vec<RawTagItem>>,
    ) -> Vec<String> {
        let preferred: Vec<String> = new_tags
            .unwrap_or_default()
            .into_iter()
            .filter_map(RawTagItem::into_label)
            .collect();
        if !preferred.is_empty() {
            return preferred;
        }
        tags.unwrap_or_default()
            .into_iter()
            .filter_map(RawTagItem::into_label)
            .collect()
    }

    fn resolve_counts(&self) -> PeqEngagementCounts {
        PeqEngagementCounts {
            likes: self
                .likes_count
                .or(self.likes_count_camel)
                .or(self.like_count_camel)
                .or(self.like)
                .map_or(0, |v| v.0),
            favorites: self
                .favorites_count
                .or(self.favorites_count_camel)
                .or(self.favorite_count_camel)
                .or(self.favorite)
                .map_or(0, |v| v.0),
            downloads: self
                .downloads_count
                .or(self.downloads_count_camel)
                .or(self.download_count_camel)
                .or(self.downloadcount)
                .map_or(0, |v| v.0),
            comments: self
                .comments_count
                .or(self.comments_count_camel)
                .or(self.comment_count_camel)
                .or(self.comment_count)
                .map_or(0, |v| v.0),
            score: self.score.map_or(0.0, |v| v.0),
            score_count: self
                .score_count
                .or(self.score_count_camel)
                .map_or(0, |v| v.0),
        }
    }

    fn into_config<E: serde::de::Error>(self) -> Result<CommunityPeqConfig, E> {
        let counts = self.resolve_counts();
        let id = first_non_empty([self.uuid, self.id.map(|v| v.0)])
            .ok_or_else(|| E::missing_field("uuid / id"))?;
        let is_official = self
            .item_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("official"));
        let is_featured =
            self.is_featured.or(self.is_featured_camel).unwrap_or(false) || is_official;

        Ok(CommunityPeqConfig {
            id,
            product_uuid: first_non_empty([
                self.product_uuid_camel,
                self.product_uuid,
                self.productuuid,
                self.device_model,
            ])
            .unwrap_or_default(),
            title: first_non_empty([self.title, self.name]).unwrap_or_default(),
            description: first_non_empty([self.description, self.desc]).unwrap_or_default(),
            author_name: first_non_empty([
                self.author_name,
                self.author_name_camel,
                self.author,
                self.username,
            ])
            .unwrap_or_default(),
            author_avatar: first_non_empty([
                self.profilepic,
                self.profile_pic_camel,
                self.author_avatar_camel,
                self.author_avatar,
                self.avatar,
            ]),
            author_uuid: first_non_empty([
                self.user_uuid_camel,
                self.useruuid,
                self.author_uuid_camel,
                self.author_uuid,
            ]),
            tags: Self::resolve_tags(self.new_tags, self.tags),
            pre_gain_db: self
                .pre_gain_db
                .or(self.pre_gain_db_camel)
                .or(self.pregain)
                .map_or(0.0, |v| v.0),
            bands: self.bands.unwrap_or_default(),
            file: self
                .file
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
            likes_count: counts.likes,
            favorites_count: counts.favorites,
            downloads_count: counts.downloads,
            comments_count: counts.comments,
            score: counts.score,
            score_count: counts.score_count,
            created_at: first_non_empty([
                self.created_at_camel,
                self.create_time_camel,
                self.updated_at_camel,
                self.created_at,
            ]),
            is_liked: self.is_liked.or(self.is_liked_camel).unwrap_or(false),
            is_favorited: self
                .is_favorited
                .or(self.is_favorited_camel)
                .unwrap_or(false),
            is_featured,
        })
    }
}

impl<'de> Deserialize<'de> for CommunityPeqConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        RawCommunityPeqConfig::deserialize(deserializer)?.into_config()
    }
}
