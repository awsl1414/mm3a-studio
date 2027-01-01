//! 社区 CDN 媒体与曲线并发水合：PEQ 文件、作者头像有界缓存与官方频响目录。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use mm3a_community::{
    CommunityClient, CommunityPeqBand, CommunityPeqConfig, sanitize_community_peq_for_mm3a,
};
use serde_json::json;

use super::community::CommunityBridge;
use super::peq::pad_peq_bands_to_eight;
use crate::dto::{
    CommunityPresetRemoteDto, CommunityRegionDto, FrPointDto, OfficialFrCatalogDto,
    ReferenceCurveCatalogItemDto,
};
use crate::error::CommandError;

const COMMUNITY_PEQ_FILE_MAX_CONCURRENCY: usize = 6;
const COMMUNITY_PEQ_FILE_TIMEOUT: Duration = Duration::from_secs(6);
const COMMUNITY_PEQ_FILE_CACHE_LIMIT: usize = 512;
const COMMUNITY_AVATAR_PREFETCH_LIMIT: usize = 24;
const COMMUNITY_AVATAR_TIMEOUT: Duration = Duration::from_secs(4);

impl CommunityBridge {
    pub(super) async fn hydrate_peq_list(
        &self,
        client: &CommunityClient,
        items: &[CommunityPeqConfig],
        region: CommunityRegionDto,
        force_favorited: bool,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        let (resolved_files_res, resolved_avatars) = tokio::join!(
            self.fetch_missing_peq_files(client, items),
            self.prefetch_author_avatars(client, items),
        );
        let resolved_files = resolved_files_res?;
        let mut presets = Vec::with_capacity(items.len());
        for item in items {
            let mut candidate = item.clone();
            if candidate.bands.is_empty() {
                let Some(bands) = candidate
                    .file
                    .as_deref()
                    .and_then(|path| resolved_files.get(path))
                else {
                    continue;
                };
                candidate.bands.clone_from(bands);
            }
            if candidate.bands.is_empty() {
                continue;
            }
            let avatar = candidate
                .author_avatar
                .as_deref()
                .and_then(|key| resolved_avatars.get(key).cloned());
            if let Some(mut dto) = convert_remote_peq_config(&candidate, region, avatar) {
                if force_favorited {
                    dto.favorited = true;
                }
                presets.push(dto);
            }
        }
        Ok(presets)
    }

    pub(super) async fn fetch_avatar_with_client(
        &self,
        client: &CommunityClient,
        path_or_url: &str,
    ) -> Result<String, CommandError> {
        let trimmed = path_or_url.trim();
        if trimmed.is_empty() {
            return Err(CommandError::invalid_args(
                "头像路径或 URL 不能为空",
                Some(json!({ "reason": "community_invalid_args" })),
            ));
        }
        if let Some(cached) = self.lock_cache()?.avatars.get(trimmed).cloned() {
            return Ok(cached);
        }
        let data_url = client.fetch_avatar_data_url(trimmed).await?;
        self.lock_cache()?
            .insert_avatar(trimmed.to_owned(), data_url.clone());
        Ok(data_url)
    }

    async fn prefetch_author_avatars(
        &self,
        client: &CommunityClient,
        items: &[CommunityPeqConfig],
    ) -> HashMap<String, String> {
        let keys: Vec<String> = items
            .iter()
            .filter_map(|item| {
                item.author_avatar
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .collect();
        self.prefetch_avatar_keys(client, &keys).await
    }

    pub(super) async fn prefetch_avatar_keys(
        &self,
        client: &CommunityClient,
        raw_keys: &[String],
    ) -> HashMap<String, String> {
        let mut resolved = HashMap::new();
        let mut pending = Vec::new();
        let mut seen = HashSet::new();
        if let Ok(cache) = self.lock_cache() {
            for raw_key in raw_keys {
                let key = raw_key.trim();
                if key.is_empty() || key.starts_with("data:image/") || !seen.insert(key.to_owned())
                {
                    continue;
                }
                if let Some(cached) = cache.avatars.get(key) {
                    resolved.insert(key.to_owned(), cached.clone());
                } else if pending.len() < COMMUNITY_AVATAR_PREFETCH_LIMIT {
                    pending.push(key.to_owned());
                }
            }
        }
        if pending.is_empty() {
            return resolved;
        }
        let sem = Arc::new(tokio::sync::Semaphore::new(
            COMMUNITY_PEQ_FILE_MAX_CONCURRENCY,
        ));
        let mut join_set = tokio::task::JoinSet::new();
        for key in pending {
            let permit_sem = Arc::clone(&sem);
            let http = client.clone();
            join_set.spawn(async move {
                let Ok(_permit) = permit_sem.acquire_owned().await else {
                    return None;
                };
                match tokio::time::timeout(
                    COMMUNITY_AVATAR_TIMEOUT,
                    http.fetch_avatar_data_url(&key),
                )
                .await
                {
                    Ok(Ok(url)) => Some((key, url)),
                    _ => None,
                }
            });
        }
        let mut fresh = Vec::new();
        while let Some(joined) = join_set.join_next().await {
            if let Ok(Some((k, u))) = joined {
                resolved.insert(k.clone(), u.clone());
                fresh.push((k, u));
            }
        }
        if !fresh.is_empty()
            && let Ok(mut cache) = self.lock_cache()
        {
            for (k, u) in fresh {
                cache.insert_avatar(k, u);
            }
        }
        resolved
    }

    async fn fetch_missing_peq_files(
        &self,
        client: &CommunityClient,
        items: &[CommunityPeqConfig],
    ) -> Result<HashMap<String, Vec<CommunityPeqBand>>, CommandError> {
        let mut resolved = HashMap::new();
        let mut pending = Vec::new();
        let mut seen = HashSet::new();
        {
            let cache = self.lock_cache()?;
            for item in items {
                if !item.bands.is_empty() {
                    continue;
                }
                let Some(path) = item
                    .file
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                if !seen.insert(path.to_owned()) {
                    continue;
                }
                if let Some(cached) = cache.peq_files.get(path) {
                    resolved.insert(path.to_owned(), cached.clone());
                } else {
                    pending.push(path.to_owned());
                }
            }
        }
        if pending.is_empty() {
            return Ok(resolved);
        }
        let sem = Arc::new(tokio::sync::Semaphore::new(
            COMMUNITY_PEQ_FILE_MAX_CONCURRENCY,
        ));
        let mut join_set = tokio::task::JoinSet::new();
        for path in pending {
            let permit_sem = Arc::clone(&sem);
            let http = client.clone();
            join_set.spawn(async move {
                let Ok(_permit) = permit_sem.acquire_owned().await else {
                    return None;
                };
                match tokio::time::timeout(COMMUNITY_PEQ_FILE_TIMEOUT, http.fetch_peq_file(&path))
                    .await
                {
                    Ok(Ok(bands)) if !bands.is_empty() => Some((path, bands)),
                    _ => None,
                }
            });
        }
        let mut fresh = Vec::new();
        while let Some(joined) = join_set.join_next().await {
            if let Ok(Some((p, b))) = joined {
                resolved.insert(p.clone(), b.clone());
                fresh.push((p, b));
            }
        }
        if !fresh.is_empty() {
            let mut cache = self.lock_cache()?;
            if cache.peq_files.len().saturating_add(fresh.len()) > COMMUNITY_PEQ_FILE_CACHE_LIMIT {
                cache.peq_files.clear();
            }
            for (p, b) in fresh {
                cache.peq_files.insert(p, b);
            }
        }
        Ok(resolved)
    }

    /// 经 Rust SSRF 白名单与有界缓存代理获取头像 `data:<mime>;base64,...`。
    pub async fn fetch_avatar_data_url(&self, path_or_url: &str) -> Result<String, CommandError> {
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        self.fetch_avatar_with_client(&client, path_or_url).await
    }

    /// 拉取 MM3A 官方原始频响点表与官方参考曲线目录。
    pub async fn fetch_official_fr_catalog(&self) -> Result<OfficialFrCatalogDto, CommandError> {
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let (product, ref_items) = tokio::try_join!(
            client.fetch_mm3a_product(),
            client.list_reference_curve_items()
        )?;
        let mm3a_original_points = match product
            .freq_response
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(fr_path) => client
                .fetch_frequency_response_tsv(fr_path, &product.name, Some(product.uuid.clone()))
                .await?
                .points
                .into_iter()
                .map(|p| FrPointDto {
                    freq_hz: p.freq_hz,
                    spl_db: p.db,
                })
                .collect(),
            None => Vec::new(),
        };
        let reference_curves = ref_items
            .into_iter()
            .map(|item| ReferenceCurveCatalogItemDto {
                uuid: item.uuid,
                name: item.name,
                file: item.file,
                tags: item.tags,
                source_type: item.source_type,
            })
            .collect();
        Ok(OfficialFrCatalogDto {
            mm3a_original_points,
            reference_curves,
        })
    }

    /// 按官方参考曲线 `file` 路径从静态 CDN 拉取并解析频响采样点表。
    pub async fn fetch_reference_curve_points(
        &self,
        file_path: &str,
    ) -> Result<Vec<FrPointDto>, CommandError> {
        let trimmed = file_path.trim();
        if trimmed.is_empty() {
            return Err(CommandError::invalid_args(
                "参考曲线文件路径不能为空",
                Some(json!({ "reason": "community_invalid_args" })),
            ));
        }
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        Ok(client
            .fetch_frequency_response_tsv(trimmed, trimmed, None)
            .await?
            .points
            .into_iter()
            .map(|p| FrPointDto {
                freq_hz: p.freq_hz,
                spl_db: p.db,
            })
            .collect())
    }
}

fn convert_remote_peq_config(
    cfg: &CommunityPeqConfig,
    region: CommunityRegionDto,
    author_avatar_data_url: Option<String>,
) -> Option<CommunityPresetRemoteDto> {
    let sanitized = sanitize_community_peq_for_mm3a(cfg).ok()?;
    let tag = cfg
        .tags
        .first()
        .cloned()
        .unwrap_or_else(|| "Community".to_owned());
    Some(CommunityPresetRemoteDto {
        id: cfg.id.clone(),
        title: cfg.title.clone(),
        summary: cfg.description.clone(),
        tag,
        author: if cfg.author_name.trim().is_empty() {
            "MOONDROP Hub".to_owned()
        } else {
            cfg.author_name.clone()
        },
        region,
        downloads: cfg.downloads_count,
        likes: cfg.likes_count,
        liked: cfg.is_liked,
        verified: cfg.is_featured,
        bands: pad_peq_bands_to_eight(&sanitized.bands),
        pre_gain_db: sanitized.pre_gain_db,
        tags: cfg.tags.clone(),
        favorites_count: u32::try_from(cfg.favorites_count).unwrap_or(u32::MAX),
        favorited: cfg.is_favorited,
        comments_count: u32::try_from(cfg.comments_count).unwrap_or(u32::MAX),
        is_featured: cfg.is_featured,
        author_avatar_url: cfg.author_avatar.clone(),
        author_avatar_data_url,
        created_at: cfg.created_at.clone(),
    })
}
