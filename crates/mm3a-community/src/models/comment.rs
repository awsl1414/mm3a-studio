//! 社区评论、标签与互动动作 DTO（含多形态时间戳宽容解析）。

use serde::{Deserialize, Deserializer, Serialize};

use super::response::{FlexI32, FlexId, first_non_empty};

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

#[cfg(test)]
mod tests {
    use super::*;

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
