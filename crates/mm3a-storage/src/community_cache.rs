//! 社区收藏离线镜像仓储（`community_favorites_cache` 表）。
//!
//! 缓存元数据与 PEQ 参数供离线浏览和自定义排序，同样严守 `pre_gain_db <= 0.0` 防削波硬约束。

use std::collections::BTreeSet;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{StorageError, StorageResult};
use crate::peq::{StoredPeqBand, validate_pre_gain_db, validate_stored_peq_bands};

/// 社区区域标识（与 `community_favorites_cache.region` 枚举约束对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CachedCommunityRegion {
    Cn,
    En,
    Jp,
    Kr,
}

impl CachedCommunityRegion {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cn => "cn",
            Self::En => "en",
            Self::Jp => "jp",
            Self::Kr => "kr",
        }
    }

    pub fn from_db_str(raw: &str) -> StorageResult<Self> {
        match raw {
            "cn" => Ok(Self::Cn),
            "en" => Ok(Self::En),
            "jp" => Ok(Self::Jp),
            "kr" => Ok(Self::Kr),
            other => Err(StorageError::CorruptDatabase {
                detail: format!("community_favorites_cache.region 存在未知值 `{other}`"),
            }),
        }
    }
}

/// 社区收藏离线镜像条目（对应 `community_favorites_cache` 表）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityFavoriteCacheEntry {
    pub preset_id: String,
    pub region: CachedCommunityRegion,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub summary: String,
    pub pre_gain_db: f64,
    pub bands: Vec<StoredPeqBand>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_empty_object")]
    pub remote_meta: Value,
    #[serde(default)]
    pub sort_order: i64,
    pub synced_at: i64,
    pub created_at: i64,
}

fn default_empty_object() -> Value {
    Value::Object(serde_json::Map::new())
}

/// 校验社区收藏缓存条目。
pub fn validate_community_favorite(entry: &CommunityFavoriteCacheEntry) -> StorageResult<()> {
    if entry.preset_id.trim().is_empty() {
        return Err(StorageError::invalid_input(
            "preset_id",
            "社区收藏预设 ID 不能为空",
        ));
    }
    if entry.title.trim().is_empty() {
        return Err(StorageError::invalid_input(
            "title",
            "社区收藏预设标题不能为空",
        ));
    }
    validate_pre_gain_db(entry.pre_gain_db, "pre_gain_db")?;
    validate_stored_peq_bands(&entry.bands)?;
    if !entry.remote_meta.is_object() {
        return Err(StorageError::invalid_input(
            "remote_meta",
            "remote_meta 必须为 JSON 对象",
        ));
    }
    Ok(())
}

pub(crate) fn list_favorites(
    conn: &Connection,
    region: Option<CachedCommunityRegion>,
) -> StorageResult<Vec<CommunityFavoriteCacheEntry>> {
    let mut out = Vec::new();
    if let Some(filter_region) = region {
        let mut stmt = conn
            .prepare(
                "SELECT preset_id, region, title, author, summary, pre_gain_db, bands_json, \
                 tags_json, remote_meta_json, sort_order, synced_at, created_at \
                 FROM community_favorites_cache \
                 WHERE region = ?1 \
                 ORDER BY sort_order ASC, synced_at DESC, preset_id ASC",
            )
            .map_err(|err| StorageError::from_sqlite("prepare list community_favorites", err))?;
        let rows = stmt
            .query_map([filter_region.as_str()], row_to_favorite)
            .map_err(|err| StorageError::from_sqlite("query list community_favorites", err))?;
        for row in rows {
            out.push(
                row.map_err(|err| StorageError::from_sqlite("map community_favorite row", err))??,
            );
        }
    } else {
        let mut stmt = conn
            .prepare(
                "SELECT preset_id, region, title, author, summary, pre_gain_db, bands_json, \
                 tags_json, remote_meta_json, sort_order, synced_at, created_at \
                 FROM community_favorites_cache \
                 ORDER BY sort_order ASC, synced_at DESC, preset_id ASC",
            )
            .map_err(|err| {
                StorageError::from_sqlite("prepare list all community_favorites", err)
            })?;
        let rows = stmt
            .query_map([], row_to_favorite)
            .map_err(|err| StorageError::from_sqlite("query list all community_favorites", err))?;
        for row in rows {
            out.push(
                row.map_err(|err| StorageError::from_sqlite("map community_favorite row", err))??,
            );
        }
    }
    Ok(out)
}

pub(crate) fn get_favorite(
    conn: &Connection,
    preset_id: &str,
) -> StorageResult<Option<CommunityFavoriteCacheEntry>> {
    conn.query_row(
        "SELECT preset_id, region, title, author, summary, pre_gain_db, bands_json, \
         tags_json, remote_meta_json, sort_order, synced_at, created_at \
         FROM community_favorites_cache WHERE preset_id = ?1",
        [preset_id],
        row_to_favorite,
    )
    .optional()
    .map_err(|err| StorageError::from_sqlite("get community_favorite", err))?
    .transpose()
}

pub(crate) fn upsert_favorite_tx(
    tx: &Transaction<'_>,
    entry: &CommunityFavoriteCacheEntry,
) -> StorageResult<()> {
    validate_community_favorite(entry)?;
    let bands_json =
        serde_json::to_string(&entry.bands).map_err(|source| StorageError::Serialization {
            context: "serialize community_favorites_cache.bands_json",
            source,
        })?;
    let tags_json =
        serde_json::to_string(&entry.tags).map_err(|source| StorageError::Serialization {
            context: "serialize community_favorites_cache.tags_json",
            source,
        })?;
    let remote_meta_json = serde_json::to_string(&entry.remote_meta).map_err(|source| {
        StorageError::Serialization {
            context: "serialize community_favorites_cache.remote_meta_json",
            source,
        }
    })?;

    tx.execute(
        "INSERT INTO community_favorites_cache ( \
            preset_id, region, title, author, summary, pre_gain_db, bands_json, \
            tags_json, remote_meta_json, sort_order, synced_at, created_at \
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
         ON CONFLICT(preset_id) DO UPDATE SET \
            region = excluded.region, \
            title = excluded.title, \
            author = excluded.author, \
            summary = excluded.summary, \
            pre_gain_db = excluded.pre_gain_db, \
            bands_json = excluded.bands_json, \
            tags_json = excluded.tags_json, \
            remote_meta_json = excluded.remote_meta_json, \
            sort_order = excluded.sort_order, \
            synced_at = excluded.synced_at",
        params![
            entry.preset_id,
            entry.region.as_str(),
            entry.title,
            entry.author,
            entry.summary,
            entry.pre_gain_db,
            bands_json,
            tags_json,
            remote_meta_json,
            entry.sort_order,
            entry.synced_at,
            entry.created_at,
        ],
    )
    .map_err(|err| StorageError::from_sqlite("upsert community_favorite", err))?;

    Ok(())
}

pub(crate) fn sync_favorites_tx(
    tx: &Transaction<'_>,
    entries: &[CommunityFavoriteCacheEntry],
    replace_region: Option<CachedCommunityRegion>,
) -> StorageResult<()> {
    for entry in entries {
        validate_community_favorite(entry)?;
        if let Some(region) = replace_region
            && entry.region != region
        {
            return Err(StorageError::invalid_input(
                "region",
                format!(
                    "批量替换同步区域为 `{}`，但条目 `{}` 属于 `{}`",
                    region.as_str(),
                    entry.preset_id,
                    entry.region.as_str()
                ),
            ));
        }
    }

    if let Some(region) = replace_region {
        let keep_ids: BTreeSet<&str> = entries.iter().map(|e| e.preset_id.as_str()).collect();
        let existing_ids: Vec<String> = {
            let mut stmt = tx
                .prepare("SELECT preset_id FROM community_favorites_cache WHERE region = ?1")
                .map_err(|err| {
                    StorageError::from_sqlite("prepare existing community_favorites", err)
                })?;
            let rows = stmt
                .query_map([region.as_str()], |row| row.get::<_, String>(0))
                .map_err(|err| {
                    StorageError::from_sqlite("query existing community_favorites", err)
                })?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(row.map_err(|err| {
                    StorageError::from_sqlite("collect existing community_favorite id", err)
                })?);
            }
            ids
        };

        for old_id in existing_ids {
            if !keep_ids.contains(old_id.as_str()) {
                tx.execute(
                    "DELETE FROM community_favorites_cache WHERE preset_id = ?1",
                    [&old_id],
                )
                .map_err(|err| StorageError::from_sqlite("delete stale community_favorite", err))?;
            }
        }
    }

    for entry in entries {
        upsert_favorite_tx(tx, entry)?;
    }
    Ok(())
}

pub(crate) fn reorder_favorites_tx(
    tx: &Transaction<'_>,
    ordered_preset_ids: &[String],
) -> StorageResult<()> {
    let mut stmt = tx
        .prepare("UPDATE community_favorites_cache SET sort_order = ?1 WHERE preset_id = ?2")
        .map_err(|err| StorageError::from_sqlite("prepare reorder community_favorites", err))?;

    for (idx, preset_id) in ordered_preset_ids.iter().enumerate() {
        let sort_order = i64::try_from(idx).map_err(|_| {
            StorageError::invalid_input("ordered_preset_ids", "排序列表长度超出 i64 表示范围")
        })?;
        stmt.execute(params![sort_order, preset_id])
            .map_err(|err| {
                StorageError::from_sqlite("update community_favorite sort_order", err)
            })?;
    }
    Ok(())
}

pub(crate) fn delete_favorite_tx(tx: &Transaction<'_>, preset_id: &str) -> StorageResult<bool> {
    let affected = tx
        .execute(
            "DELETE FROM community_favorites_cache WHERE preset_id = ?1",
            [preset_id],
        )
        .map_err(|err| StorageError::from_sqlite("delete community_favorite", err))?;
    Ok(affected > 0)
}

fn row_to_favorite(row: &Row<'_>) -> rusqlite::Result<StorageResult<CommunityFavoriteCacheEntry>> {
    let preset_id: String = row.get(0)?;
    let region_raw: String = row.get(1)?;
    let title: String = row.get(2)?;
    let author: String = row.get(3)?;
    let summary: String = row.get(4)?;
    let pre_gain_db: f64 = row.get(5)?;
    let bands_json: String = row.get(6)?;
    let tags_json: String = row.get(7)?;
    let remote_meta_json: String = row.get(8)?;
    let sort_order: i64 = row.get(9)?;
    let synced_at: i64 = row.get(10)?;
    let created_at: i64 = row.get(11)?;

    let parsed = (|| -> StorageResult<CommunityFavoriteCacheEntry> {
        let region = CachedCommunityRegion::from_db_str(&region_raw)?;
        let bands: Vec<StoredPeqBand> =
            serde_json::from_str(&bands_json).map_err(|source| StorageError::Serialization {
                context: "deserialize community_favorites_cache.bands_json",
                source,
            })?;
        let tags: Vec<String> =
            serde_json::from_str(&tags_json).map_err(|source| StorageError::Serialization {
                context: "deserialize community_favorites_cache.tags_json",
                source,
            })?;
        let remote_meta: Value = serde_json::from_str(&remote_meta_json).map_err(|source| {
            StorageError::Serialization {
                context: "deserialize community_favorites_cache.remote_meta_json",
                source,
            }
        })?;
        Ok(CommunityFavoriteCacheEntry {
            preset_id,
            region,
            title,
            author,
            summary,
            pre_gain_db,
            bands,
            tags,
            remote_meta,
            sort_order,
            synced_at,
            created_at,
        })
    })();

    Ok(parsed)
}
