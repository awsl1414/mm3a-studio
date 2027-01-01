//! 社区互动操作：点赞、收藏、我的发布、标签、评论、发布预设与外部官方网页打开。

use std::collections::HashSet;

use mm3a_community::{CommunityCommentCreateRequest, CommunityPeqBand, CommunityPeqConfig};
use mm3a_protocol::constants::{
    MM3A_PRODUCT_UUID, PEQ_BAND_COUNT, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{clamp_pre_gain_db, hid};
use serde_json::{Value, json};

use super::community::{CommunityBridge, stale_auth_error};
use super::{current_iso8601_utc, current_unix_ms};
use crate::dto::{
    CommunityCommentDto, CommunityFavoriteResultDto, CommunityLikeResultDto,
    CommunityPresetRemoteDto, CommunityRegionDto, CommunityTagDto, PublishPresetRequest,
};
use crate::error::CommandError;

const COMMUNITY_COMMENT_MAX_CHARS: usize = 500;

fn require_preset_id(preset_id: &str) -> Result<&str, CommandError> {
    let trimmed = preset_id.trim();
    if trimmed.is_empty() {
        return Err(CommandError::invalid_args(
            "社区调音预设 ID 不能为空",
            Some(json!({ "reason": "community_preset_not_found" })),
        ));
    }
    Ok(trimmed)
}

fn non_empty_or(raw: &str, fallback: String) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        fallback
    } else {
        trimmed.to_owned()
    }
}

fn validate_publish_request(req: &PublishPresetRequest) -> Result<(String, f32), CommandError> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err(CommandError::invalid_args(
            "社区调音标题不能为空",
            Some(json!({ "reason": "community_title_required" })),
        ));
    }
    if req.bands.len() != PEQ_BAND_COUNT {
        return Err(CommandError::invalid_args(
            format!(
                "社区发布必须包含精确 {PEQ_BAND_COUNT} 段 PEQ，实际为 {}",
                req.bands.len()
            ),
            Some(json!({
                "reason": "peq_band_count_invalid",
                "actualCount": req.bands.len(),
                "expectedCount": PEQ_BAND_COUNT,
            })),
        ));
    }
    if !req.pre_gain_db.is_finite() {
        return Err(CommandError::invalid_args(
            "preGainDb 必须为有限数值",
            Some(json!({
                "reason": "pre_gain_out_of_range",
                "preGainDb": req.pre_gain_db,
                "minDb": PRE_GAIN_MIN_DB,
                "maxDb": PRE_GAIN_MAX_DB,
            })),
        ));
    }
    for band in &req.bands {
        hid::validate_peq_band(band).map_err(|err| {
            CommandError::invalid_args(
                err.to_string(),
                Some(json!({ "reason": "peq_bands_invalid" })),
            )
        })?;
    }
    let clamped = clamp_pre_gain_db(req.pre_gain_db);
    Ok((title.to_owned(), if clamped == 0.0 { 0.0 } else { clamped }))
}

impl CommunityBridge {
    /// 递增社区 PEQ 下载/应用次数。
    pub async fn record_download(&self, preset_id: &str) -> Result<(), CommandError> {
        let trimmed_id = require_preset_id(preset_id)?;
        let (epoch_before, region) = {
            let cache = self.lock_cache()?;
            (cache.auth_epoch, cache.session.region)
        };
        let client = self.build_client(region)?;
        let _ = client.add_peq_download_count(trimmed_id).await?;
        let mut cache = self.lock_cache()?;
        if !cache.is_auth_current(epoch_before, region) {
            return Ok(());
        }
        let cache = &mut *cache;
        for entry in cache
            .presets
            .iter_mut()
            .chain(cache.favorites.iter_mut())
            .filter(|p| p.id == trimmed_id)
        {
            entry.downloads = entry.downloads.saturating_add(1);
        }
        Ok(())
    }

    pub async fn toggle_like(
        &self,
        preset_id: &str,
    ) -> Result<CommunityLikeResultDto, CommandError> {
        let (epoch_before, session, client) = self.require_authenticated_client("点赞操作").await?;
        let trimmed_id = require_preset_id(preset_id)?;
        let (currently_liked, current_likes) = {
            let cache = self.lock_cache()?;
            cache
                .presets
                .iter()
                .chain(cache.favorites.iter())
                .find(|p| p.id == trimmed_id)
                .map_or((false, 0), |p| (p.liked, p.likes))
        };
        let response_val = if currently_liked {
            client.cancel_peq_like(trimmed_id).await?
        } else {
            client.add_peq_like(trimmed_id).await?
        };
        let next_liked = !currently_liked;
        let likes = extract_like_count(&response_val).unwrap_or_else(|| {
            if next_liked {
                current_likes.saturating_add(1)
            } else {
                current_likes.saturating_sub(1)
            }
        });
        let mut cache = self.lock_cache()?;
        if !cache.is_auth_current(epoch_before, session.region) {
            return Err(stale_auth_error("点赞操作"));
        }
        let cache = &mut *cache;
        for entry in cache
            .presets
            .iter_mut()
            .chain(cache.favorites.iter_mut())
            .filter(|p| p.id == trimmed_id)
        {
            entry.liked = next_liked;
            entry.likes = likes;
        }
        Ok(CommunityLikeResultDto {
            liked: next_liked,
            likes,
        })
    }

    pub async fn toggle_favorite(
        &self,
        preset_id: &str,
    ) -> Result<CommunityFavoriteResultDto, CommandError> {
        let (epoch_before, session, client) = self.require_authenticated_client("收藏操作").await?;
        let trimmed_id = require_preset_id(preset_id)?;
        let (currently_favorited, current_favorites) = {
            let cache = self.lock_cache()?;
            cache
                .presets
                .iter()
                .chain(cache.favorites.iter())
                .find(|p| p.id == trimmed_id)
                .map_or((false, 0), |p| (p.favorited, p.favorites_count))
        };
        let response_val = if currently_favorited {
            client.cancel_peq_favorite(trimmed_id).await?
        } else {
            client.add_peq_favorite(trimmed_id).await?
        };
        let next_favorited = !currently_favorited;
        let raw_favorites = extract_favorite_count(&response_val).unwrap_or_else(|| {
            if next_favorited {
                current_favorites.saturating_add(1)
            } else {
                current_favorites.saturating_sub(1)
            }
        });
        let favorites_count = if next_favorited {
            raw_favorites.max(1)
        } else {
            raw_favorites
        };
        let mut cache = self.lock_cache()?;
        if !cache.is_auth_current(epoch_before, session.region) {
            return Err(stale_auth_error("收藏操作"));
        }
        for entry in cache.presets.iter_mut().filter(|p| p.id == trimmed_id) {
            entry.favorited = next_favorited;
            entry.favorites_count = favorites_count;
        }
        if next_favorited {
            if let Some(entry) = cache.favorites.iter_mut().find(|p| p.id == trimmed_id) {
                entry.favorited = true;
                entry.favorites_count = favorites_count;
            }
            if let Some(count) = cache.session.favorites_count.as_mut() {
                *count = count.saturating_add(1);
            }
        } else {
            cache.favorites.retain(|p| p.id != trimmed_id);
            if let Some(count) = cache.session.favorites_count.as_mut() {
                *count = count.saturating_sub(1);
            }
        }
        Ok(CommunityFavoriteResultDto {
            favorited: next_favorited,
            favorites_count,
        })
    }

    pub async fn list_favorites(&self) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        let (epoch_before, session, client) =
            self.require_authenticated_client("查看云端收藏").await?;
        let page = client.list_peq_favorites().await?;
        let presets = self
            .hydrate_peq_list(&client, &page.list, session.region, true)
            .await?;
        let total = if page.total > 0 {
            u32::try_from(page.total).unwrap_or(u32::MAX)
        } else {
            u32::try_from(presets.len()).unwrap_or(u32::MAX)
        };
        let mut cache = self.lock_cache()?;
        if !cache.is_auth_current(epoch_before, session.region) {
            return Err(stale_auth_error("查看云端收藏"));
        }
        cache.favorites.clone_from(&presets);
        cache.session.favorites_count = Some(total);
        let fav_ids: HashSet<&str> = presets.iter().map(|p| p.id.as_str()).collect();
        for entry in &mut cache.presets {
            entry.favorited = fav_ids.contains(entry.id.as_str());
        }
        Ok(presets)
    }

    pub async fn list_my_presets(&self) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        let (epoch_before, session, client) =
            self.require_authenticated_client("查看我的发布").await?;
        let page = client.list_my_peq_configs().await?;
        let presets = self
            .hydrate_peq_list(&client, &page.list, session.region, false)
            .await?;
        let total = if page.total > 0 {
            u32::try_from(page.total).unwrap_or(u32::MAX)
        } else {
            u32::try_from(presets.len()).unwrap_or(u32::MAX)
        };
        let mut cache = self.lock_cache()?;
        if !cache.is_auth_current(epoch_before, session.region) {
            return Err(stale_auth_error("查看我的发布"));
        }
        cache.session.published_count = Some(total);
        Ok(presets)
    }

    pub async fn delete_preset(&self, preset_id: &str) -> Result<(), CommandError> {
        let (epoch_before, session, client) = self.require_authenticated_client("删除预设").await?;
        let trimmed_id = require_preset_id(preset_id)?;
        let _ = client.delete_peq_config(trimmed_id).await?;
        let mut cache = self.lock_cache()?;
        if !cache.is_auth_current(epoch_before, session.region) {
            return Err(stale_auth_error("删除预设"));
        }
        cache.presets.retain(|p| p.id != trimmed_id);
        cache.favorites.retain(|p| p.id != trimmed_id);
        if let Some(count) = cache.session.published_count.as_mut() {
            *count = count.saturating_sub(1);
        }
        Ok(())
    }

    pub async fn list_tags(&self) -> Result<Vec<CommunityTagDto>, CommandError> {
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let mut items = client.list_peq_tag_items().await?;
        items.sort_by_key(|item| item.sort_order);
        Ok(items
            .into_iter()
            .map(|item| CommunityTagDto {
                uuid: item.uuid,
                title: item.title,
                tag_type: item.tag_type,
            })
            .collect())
    }

    pub async fn list_comments(
        &self,
        preset_id: &str,
    ) -> Result<Vec<CommunityCommentDto>, CommandError> {
        let trimmed_id = require_preset_id(preset_id)?;
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let comments = client.list_peq_comments_typed(trimmed_id).await?;
        let raw_keys: Vec<String> = comments
            .iter()
            .filter_map(|item| item.avatar_url.clone())
            .collect();
        let resolved_avatars = self.prefetch_avatar_keys(&client, &raw_keys).await;
        let mut dtos = Vec::with_capacity(comments.len());
        for (idx, item) in comments.into_iter().enumerate() {
            let content = item.content.trim().to_owned();
            if content.is_empty() {
                continue;
            }
            let avatar_url = item.avatar_url.as_deref().and_then(|raw| {
                let key = raw.trim();
                if key.starts_with("data:image/") {
                    Some(key.to_owned())
                } else {
                    resolved_avatars.get(key).cloned()
                }
            });
            dtos.push(CommunityCommentDto {
                id: non_empty_or(&item.id, format!("{trimmed_id}-comment-{idx}")),
                peq_config_id: non_empty_or(&item.config_id, trimmed_id.to_owned()),
                author: non_empty_or(&item.author_name, "MOONDROP User".to_owned()),
                avatar_url,
                content,
                created_at_ms: item.created_at_ms,
            });
        }
        Ok(dtos)
    }

    pub async fn post_comment(
        &self,
        preset_id: &str,
        content: &str,
    ) -> Result<CommunityCommentDto, CommandError> {
        let (epoch_before, session, client) = self.require_authenticated_client("发表评论").await?;
        let trimmed_id = require_preset_id(preset_id)?;
        let trimmed_content = content.trim();
        let char_count = trimmed_content.chars().count();
        if char_count == 0 {
            return Err(CommandError::invalid_args(
                "评论内容不能为空",
                Some(json!({ "reason": "community_invalid_args" })),
            ));
        }
        if char_count > COMMUNITY_COMMENT_MAX_CHARS {
            return Err(CommandError::invalid_args(
                format!("评论内容长度不能超过 {COMMUNITY_COMMENT_MAX_CHARS} 个字符"),
                Some(json!({
                    "reason": "community_invalid_args",
                    "maxChars": COMMUNITY_COMMENT_MAX_CHARS,
                    "actualChars": char_count,
                })),
            ));
        }
        let req = CommunityCommentCreateRequest::single(trimmed_id, trimmed_content, 5);
        let created = client.create_peq_comment_typed(&req).await?;
        let now_ms = current_unix_ms();
        let fallback_author = session
            .nickname
            .clone()
            .or_else(|| session.username.clone())
            .or_else(|| session.account_hint.clone())
            .unwrap_or_else(|| "MM3A User".to_owned());

        let (id, peq_config_id, author, raw_avatar, final_content, created_at_ms) =
            if let Some(item) = created {
                (
                    non_empty_or(&item.id, format!("cmt-{now_ms}")),
                    non_empty_or(&item.config_id, trimmed_id.to_owned()),
                    non_empty_or(&item.author_name, fallback_author),
                    item.avatar_url,
                    non_empty_or(&item.content, trimmed_content.to_owned()),
                    if item.created_at_ms > 0 {
                        item.created_at_ms
                    } else {
                        now_ms
                    },
                )
            } else {
                (
                    format!("cmt-{now_ms}"),
                    trimmed_id.to_owned(),
                    fallback_author,
                    None,
                    trimmed_content.to_owned(),
                    now_ms,
                )
            };

        let avatar_url = match raw_avatar
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) if raw.starts_with("data:image/") => Some(raw.to_owned()),
            Some(raw) => self
                .fetch_avatar_with_client(&client, raw)
                .await
                .ok()
                .or_else(|| session.avatar_data_url.clone()),
            None => session.avatar_data_url.clone(),
        };

        {
            let mut cache = self.lock_cache()?;
            if !cache.is_auth_current(epoch_before, session.region) {
                return Err(stale_auth_error("发表评论"));
            }
            let cache = &mut *cache;
            for entry in cache
                .presets
                .iter_mut()
                .chain(cache.favorites.iter_mut())
                .filter(|p| p.id == trimmed_id)
            {
                entry.comments_count = entry.comments_count.saturating_add(1);
            }
        }
        Ok(CommunityCommentDto {
            id,
            peq_config_id,
            author,
            avatar_url,
            content: final_content,
            created_at_ms,
        })
    }

    #[cfg(test)]
    pub(crate) fn cached_preset_comments_count(&self, preset_id: &str) -> Option<u32> {
        let cache = self.lock_cache().ok()?;
        cache
            .presets
            .iter()
            .chain(cache.favorites.iter())
            .find(|p| p.id == preset_id)
            .map(|p| p.comments_count)
    }

    pub async fn publish_preset(
        &self,
        req: PublishPresetRequest,
    ) -> Result<CommunityPresetRemoteDto, CommandError> {
        let (epoch_before, session, client) = self.require_authenticated_client("发布操作").await?;
        let (title, safe_pre_gain) = validate_publish_request(&req)?;
        let tag = non_empty_or(&req.tag, "Community".to_owned());
        let summary = non_empty_or(
            &req.summary,
            format!("MM3A Studio {}-band PEQ", req.bands.len()),
        );
        let author_name = session
            .nickname
            .clone()
            .or_else(|| session.account_hint.clone())
            .unwrap_or_else(|| "MM3A User".to_owned());
        let payload = CommunityPeqConfig {
            id: String::new(),
            product_uuid: MM3A_PRODUCT_UUID.to_owned(),
            title,
            description: summary.clone(),
            author_name,
            tags: vec![tag.clone()],
            pre_gain_db: safe_pre_gain,
            bands: req
                .bands
                .iter()
                .map(|b| CommunityPeqBand {
                    freq_hz: b.freq_hz,
                    q: b.q,
                    gain_db: b.gain_db,
                    filter_type: b.filter_type,
                })
                .collect(),
            ..CommunityPeqConfig::default()
        };
        let created_val = client.create_peq_config(&payload).await?;
        let dto = CommunityPresetRemoteDto {
            id: extract_created_id(&created_val)
                .unwrap_or_else(|| "community-published".to_owned()),
            title: payload.title,
            summary,
            tag: tag.clone(),
            author: payload.author_name,
            region: session.region,
            downloads: 0,
            likes: 0,
            liked: false,
            verified: false,
            bands: req.bands,
            pre_gain_db: safe_pre_gain,
            tags: vec![tag],
            favorites_count: 0,
            favorited: false,
            comments_count: 0,
            is_featured: false,
            author_avatar_url: session.avatar_url.clone(),
            author_avatar_data_url: session.avatar_data_url.clone(),
            created_at: Some(current_iso8601_utc()),
        };
        let mut cache = self.lock_cache()?;
        if !cache.is_auth_current(epoch_before, session.region) {
            return Err(stale_auth_error("发布操作"));
        }
        cache.presets.insert(0, dto.clone());
        if let Some(count) = cache.session.published_count.as_mut() {
            *count = count.saturating_add(1);
        }
        Ok(dto)
    }
}

/// 解析官方社区网页白名单 URL（仅允许 3 个编译期固定官方域名常量，零用户输入拼接）。
pub const fn resolve_community_web_url(region: CommunityRegionDto) -> &'static str {
    region.official_web_url()
}

/// 在桌面端通过操作系统默认打开器拉起白名单官方水月雨社区网页。
pub fn open_community_web_command(region: CommunityRegionDto) -> Result<String, CommandError> {
    let url = resolve_community_web_url(region);
    #[cfg(desktop)]
    {
        use std::process::{Command, Stdio};
        #[cfg(target_os = "linux")]
        let spawn_result = Command::new("xdg-open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        #[cfg(target_os = "macos")]
        let spawn_result = Command::new("open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        #[cfg(target_os = "windows")]
        let spawn_result = Command::new("cmd")
            .args(["/C", "start", "", url])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        spawn_result.map_err(|err| {
            CommandError::transport_io(
                format!("无法调用系统浏览器打开水月雨官方社区网页 `{url}`：{err}"),
                Some(json!({ "reason": "community_open_web_failed", "url": url })),
            )
        })?;
    }
    Ok(url.to_owned())
}

fn value_as_flexible_u64(val: &Value) -> Option<u64> {
    val.as_u64()
        .or_else(|| val.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
}

fn value_as_flexible_id(val: &Value) -> Option<String> {
    if let Some(s) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(s.to_owned());
    }
    val.as_u64()
        .map(|n| n.to_string())
        .or_else(|| val.as_i64().map(|n| n.to_string()))
}

fn find_nested_field<T>(val: &Value, keys: &[&str], parse: fn(&Value) -> Option<T>) -> Option<T> {
    for source in [Some(val), val.get("data")].into_iter().flatten() {
        for key in keys {
            if let Some(found) = source.get(*key).and_then(parse) {
                return Some(found);
            }
        }
    }
    None
}

fn extract_created_id(val: &Value) -> Option<String> {
    find_nested_field(val, &["uuid", "id"], value_as_flexible_id)
}

fn extract_like_count(val: &Value) -> Option<u64> {
    find_nested_field(
        val,
        &["likes", "likeCount", "likesCount", "like"],
        value_as_flexible_u64,
    )
}

fn extract_favorite_count(val: &Value) -> Option<u32> {
    find_nested_field(
        val,
        &["favoritesCount", "favoriteCount", "favorites", "favorite"],
        value_as_flexible_u64,
    )
    .and_then(|v| u32::try_from(v).ok())
}
