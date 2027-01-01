//! 统一 PEQ 配置档案仓储（`peq_profiles` 表）。
//!
//! 兼容 1..=32 段（含原厂 8 段与扩展 18 段 PEQ），并在写入与反序列化阶段严守勘误 E-07：
//! `pre_gain_db` 必须为有限浮点数且落在 `[-128.0, 0.0]` dB 区间，严禁任何正增益。

use std::collections::BTreeSet;

use mm3a_protocol::constants::{
    PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PEQ_GAIN_MAX_DB, PEQ_GAIN_MIN_DB, PEQ_Q_MAX, PEQ_Q_MIN,
    PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{FilterType, PeqBand};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::error::{StorageError, StorageResult};

/// PEQ 档案允许的最小频段数。
pub const MIN_PEQ_BAND_COUNT: usize = 1;
/// PEQ 档案允许的最大频段数（兼容 8 段与 18 段及未来扩展）。
pub const MAX_PEQ_BAND_COUNT: usize = 32;
/// PEQ 档案名称最大字符数。
pub const MAX_PEQ_PROFILE_NAME_CHARS: usize = 64;

/// PEQ 档案业务分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PeqProfileKind {
    Stash,
    QuickPeq,
    UserPreset,
}

impl PeqProfileKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stash => "stash",
            Self::QuickPeq => "quick_peq",
            Self::UserPreset => "user_preset",
        }
    }

    pub fn from_db_str(raw: &str) -> StorageResult<Self> {
        match raw {
            "stash" => Ok(Self::Stash),
            "quick_peq" => Ok(Self::QuickPeq),
            "user_preset" => Ok(Self::UserPreset),
            other => Err(StorageError::CorruptDatabase {
                detail: format!("peq_profiles.kind 存在未知值 `{other}`"),
            }),
        }
    }
}

/// PEQ 档案来源类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PeqSourceKind {
    Custom,
    Curated,
    Community,
    Ai,
    Autoeq,
}

impl PeqSourceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Custom => "custom",
            Self::Curated => "curated",
            Self::Community => "community",
            Self::Ai => "ai",
            Self::Autoeq => "autoeq",
        }
    }

    pub fn from_db_str(raw: &str) -> StorageResult<Self> {
        match raw {
            "custom" => Ok(Self::Custom),
            "curated" => Ok(Self::Curated),
            "community" => Ok(Self::Community),
            "ai" => Ok(Self::Ai),
            "autoeq" => Ok(Self::Autoeq),
            other => Err(StorageError::CorruptDatabase {
                detail: format!("peq_profiles.source_kind 存在未知值 `{other}`"),
            }),
        }
    }
}

const fn default_band_enabled() -> bool {
    true
}

/// 持久化层单段 PEQ 定义（兼容 8/18 段与独立启用开关）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StoredPeqBand {
    pub index: u8,
    pub freq_hz: u16,
    pub q: f32,
    pub gain_db: f32,
    pub filter_type: FilterType,
    #[serde(default = "default_band_enabled")]
    pub enabled: bool,
}

impl StoredPeqBand {
    /// 转换为 `mm3a-protocol` 线协议频段结构；若未启用则输出 `FilterType::Off`。
    pub const fn to_protocol_band(self) -> PeqBand {
        PeqBand {
            index: self.index,
            freq_hz: self.freq_hz,
            q: self.q,
            gain_db: self.gain_db,
            filter_type: if self.enabled {
                self.filter_type
            } else {
                FilterType::Off
            },
        }
    }

    /// 转换为可直接下发硬件的安全频段：共享槽位 `0..7` 禁止 `FilterType::Off`（勘误 E-20）。
    pub const fn to_hardware_safe_band(self) -> PeqBand {
        mm3a_protocol::types::sanitize_band_for_stock_shared_slot(&self.to_protocol_band())
    }
}

impl From<&PeqBand> for StoredPeqBand {
    fn from(band: &PeqBand) -> Self {
        Self {
            index: band.index,
            freq_hz: band.freq_hz,
            q: band.q,
            gain_db: band.gain_db,
            filter_type: band.filter_type,
            enabled: band.filter_type != FilterType::Off,
        }
    }
}

/// 持久化 PEQ 档案记录（对应 `peq_profiles` 表）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PeqProfile {
    pub id: String,
    pub kind: PeqProfileKind,
    pub name: String,
    pub source_kind: PeqSourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub band_count: u8,
    pub pre_gain_db: f64,
    pub bands: Vec<StoredPeqBand>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub is_pinned_console: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 校验防削波前级增益 `pre_gain_db`（勘误 E-07：必须有限且严格落在 `[-128.0, 0.0]` dB）。
pub fn validate_pre_gain_db(pre_gain_db: f64, field: &'static str) -> StorageResult<()> {
    let min_db = f64::from(PRE_GAIN_MIN_DB);
    let max_db = f64::from(PRE_GAIN_MAX_DB);
    if !pre_gain_db.is_finite() {
        return Err(StorageError::invalid_input(
            field,
            "前级增益必须为有限数值（禁止 NaN/Infinity）",
        ));
    }
    if pre_gain_db > max_db {
        return Err(StorageError::invalid_input(
            field,
            format!("禁止写入正前级增益 {pre_gain_db:.2} dB（硬上限 {max_db:.1} dB）"),
        ));
    }
    if pre_gain_db < min_db {
        return Err(StorageError::invalid_input(
            field,
            format!("前级增益 {pre_gain_db:.2} dB 低于下限 {min_db:.1} dB"),
        ));
    }
    Ok(())
}

/// 校验 PEQ 频段集合（允许 1..=32 段，索引唯一且各参数位于合法物理边界）。
pub fn validate_stored_peq_bands(bands: &[StoredPeqBand]) -> StorageResult<()> {
    if !(MIN_PEQ_BAND_COUNT..=MAX_PEQ_BAND_COUNT).contains(&bands.len()) {
        return Err(StorageError::invalid_input(
            "bands",
            format!(
                "PEQ 频段数必须位于 {MIN_PEQ_BAND_COUNT}..={MAX_PEQ_BAND_COUNT}（实际为 {}）",
                bands.len()
            ),
        ));
    }

    let mut seen_indices = BTreeSet::new();
    for band in bands {
        if usize::from(band.index) >= MAX_PEQ_BAND_COUNT {
            return Err(StorageError::invalid_input(
                "bands.index",
                format!(
                    "频段索引 {} 超出允许上限 {}",
                    band.index,
                    MAX_PEQ_BAND_COUNT - 1
                ),
            ));
        }
        if !seen_indices.insert(band.index) {
            return Err(StorageError::invalid_input(
                "bands.index",
                format!("检测到重复的 PEQ 频段索引 {}", band.index),
            ));
        }
        if !(PEQ_FREQ_MIN_HZ..=PEQ_FREQ_MAX_HZ).contains(&band.freq_hz) {
            return Err(StorageError::invalid_input(
                "bands.freq_hz",
                format!(
                    "频段 {} 频率 {} Hz 超出合法范围 {PEQ_FREQ_MIN_HZ}..={PEQ_FREQ_MAX_HZ}",
                    band.index, band.freq_hz
                ),
            ));
        }
        if !band.q.is_finite() || !(PEQ_Q_MIN..=PEQ_Q_MAX).contains(&band.q) {
            return Err(StorageError::invalid_input(
                "bands.q",
                format!(
                    "频段 {} Q 值 {} 超出合法范围 {PEQ_Q_MIN}..={PEQ_Q_MAX}",
                    band.index, band.q
                ),
            ));
        }
        if !band.gain_db.is_finite() || !(PEQ_GAIN_MIN_DB..=PEQ_GAIN_MAX_DB).contains(&band.gain_db)
        {
            return Err(StorageError::invalid_input(
                "bands.gain_db",
                format!(
                    "频段 {} 增益 {} dB 超出合法范围 {PEQ_GAIN_MIN_DB}..={PEQ_GAIN_MAX_DB}",
                    band.index, band.gain_db
                ),
            ));
        }
    }

    Ok(())
}

/// 校验完整 `PeqProfile` 记录（写库与导入共用唯一规则）。
pub fn validate_peq_profile(profile: &PeqProfile) -> StorageResult<()> {
    if profile.id.trim().is_empty() {
        return Err(StorageError::invalid_input("id", "PEQ 档案 ID 不能为空"));
    }
    let name_len = profile.name.trim().chars().count();
    if name_len == 0 || name_len > MAX_PEQ_PROFILE_NAME_CHARS {
        return Err(StorageError::invalid_input(
            "name",
            format!("PEQ 档案名称去除首尾空白后长度必须为 1..={MAX_PEQ_PROFILE_NAME_CHARS} 字符"),
        ));
    }
    validate_pre_gain_db(profile.pre_gain_db, "pre_gain_db")?;
    validate_stored_peq_bands(&profile.bands)?;
    if usize::from(profile.band_count) != profile.bands.len() {
        return Err(StorageError::invalid_input(
            "band_count",
            format!(
                "band_count（{}）与 bands 实际长度（{}）不一致",
                profile.band_count,
                profile.bands.len()
            ),
        ));
    }
    Ok(())
}

pub(crate) fn list_profiles(
    conn: &Connection,
    kind: Option<PeqProfileKind>,
) -> StorageResult<Vec<PeqProfile>> {
    let mut out = Vec::new();
    if let Some(filter_kind) = kind {
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, name, source_kind, source_id, band_count, pre_gain_db, \
                 bands_json, tags_json, sort_order, is_pinned_console, created_at, updated_at \
                 FROM peq_profiles \
                 WHERE kind = ?1 \
                 ORDER BY sort_order ASC, updated_at DESC, id ASC",
            )
            .map_err(|err| StorageError::from_sqlite("prepare list peq_profiles by kind", err))?;
        let rows = stmt
            .query_map([filter_kind.as_str()], row_to_profile)
            .map_err(|err| StorageError::from_sqlite("query list peq_profiles by kind", err))?;
        for row in rows {
            out.push(row.map_err(|err| StorageError::from_sqlite("map peq_profile row", err))??);
        }
    } else {
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, name, source_kind, source_id, band_count, pre_gain_db, \
                 bands_json, tags_json, sort_order, is_pinned_console, created_at, updated_at \
                 FROM peq_profiles \
                 ORDER BY kind ASC, sort_order ASC, updated_at DESC, id ASC",
            )
            .map_err(|err| StorageError::from_sqlite("prepare list all peq_profiles", err))?;
        let rows = stmt
            .query_map([], row_to_profile)
            .map_err(|err| StorageError::from_sqlite("query list all peq_profiles", err))?;
        for row in rows {
            out.push(row.map_err(|err| StorageError::from_sqlite("map peq_profile row", err))??);
        }
    }
    Ok(out)
}

pub(crate) fn list_pinned_console_profiles(conn: &Connection) -> StorageResult<Vec<PeqProfile>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, kind, name, source_kind, source_id, band_count, pre_gain_db, \
             bands_json, tags_json, sort_order, is_pinned_console, created_at, updated_at \
             FROM peq_profiles \
             WHERE is_pinned_console = 1 \
             ORDER BY sort_order ASC, updated_at DESC, id ASC",
        )
        .map_err(|err| StorageError::from_sqlite("prepare list pinned peq_profiles", err))?;
    let rows = stmt
        .query_map([], row_to_profile)
        .map_err(|err| StorageError::from_sqlite("query list pinned peq_profiles", err))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|err| StorageError::from_sqlite("map pinned peq_profile", err))??);
    }
    Ok(out)
}

pub(crate) fn get_profile(conn: &Connection, id: &str) -> StorageResult<Option<PeqProfile>> {
    conn.query_row(
        "SELECT id, kind, name, source_kind, source_id, band_count, pre_gain_db, \
         bands_json, tags_json, sort_order, is_pinned_console, created_at, updated_at \
         FROM peq_profiles WHERE id = ?1",
        [id],
        row_to_profile,
    )
    .optional()
    .map_err(|err| StorageError::from_sqlite("get peq_profile", err))?
    .transpose()
}

pub(crate) fn upsert_profile_tx(tx: &Transaction<'_>, profile: &PeqProfile) -> StorageResult<()> {
    validate_peq_profile(profile)?;
    let bands_json =
        serde_json::to_string(&profile.bands).map_err(|source| StorageError::Serialization {
            context: "serialize peq_profiles.bands_json",
            source,
        })?;
    let tags_json =
        serde_json::to_string(&profile.tags).map_err(|source| StorageError::Serialization {
            context: "serialize peq_profiles.tags_json",
            source,
        })?;
    let pinned_int: i64 = i64::from(profile.is_pinned_console);

    tx.execute(
        "INSERT INTO peq_profiles ( \
            id, kind, name, source_kind, source_id, band_count, pre_gain_db, \
            bands_json, tags_json, sort_order, is_pinned_console, created_at, updated_at \
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) \
         ON CONFLICT(id) DO UPDATE SET \
            kind = excluded.kind, \
            name = excluded.name, \
            source_kind = excluded.source_kind, \
            source_id = excluded.source_id, \
            band_count = excluded.band_count, \
            pre_gain_db = excluded.pre_gain_db, \
            bands_json = excluded.bands_json, \
            tags_json = excluded.tags_json, \
            sort_order = excluded.sort_order, \
            is_pinned_console = excluded.is_pinned_console, \
            updated_at = excluded.updated_at",
        params![
            profile.id,
            profile.kind.as_str(),
            profile.name.trim(),
            profile.source_kind.as_str(),
            profile.source_id,
            i64::from(profile.band_count),
            profile.pre_gain_db,
            bands_json,
            tags_json,
            profile.sort_order,
            pinned_int,
            profile.created_at,
            profile.updated_at,
        ],
    )
    .map_err(|err| StorageError::from_sqlite("upsert peq_profile", err))?;

    Ok(())
}

pub(crate) fn delete_profile_tx(tx: &Transaction<'_>, id: &str) -> StorageResult<bool> {
    let affected = tx
        .execute("DELETE FROM peq_profiles WHERE id = ?1", [id])
        .map_err(|err| StorageError::from_sqlite("delete peq_profile", err))?;
    Ok(affected > 0)
}

pub(crate) fn reorder_profiles_tx(
    tx: &Transaction<'_>,
    ordered_ids: &[String],
    updated_at: i64,
) -> StorageResult<()> {
    let mut stmt = tx
        .prepare("UPDATE peq_profiles SET sort_order = ?1, updated_at = ?2 WHERE id = ?3")
        .map_err(|err| StorageError::from_sqlite("prepare reorder peq_profiles", err))?;

    for (idx, id) in ordered_ids.iter().enumerate() {
        let sort_order = i64::try_from(idx).map_err(|_| {
            StorageError::invalid_input("ordered_ids", "排序列表长度超出 i64 表示范围")
        })?;
        stmt.execute(params![sort_order, updated_at, id])
            .map_err(|err| StorageError::from_sqlite("update peq_profile sort_order", err))?;
    }
    Ok(())
}

fn row_to_profile(row: &Row<'_>) -> rusqlite::Result<StorageResult<PeqProfile>> {
    let id: String = row.get(0)?;
    let kind_raw: String = row.get(1)?;
    let name: String = row.get(2)?;
    let source_kind_raw: String = row.get(3)?;
    let source_id: Option<String> = row.get(4)?;
    let band_count_raw: i64 = row.get(5)?;
    let pre_gain_db: f64 = row.get(6)?;
    let bands_json: String = row.get(7)?;
    let tags_json: String = row.get(8)?;
    let sort_order: i64 = row.get(9)?;
    let pinned_raw: i64 = row.get(10)?;
    let created_at: i64 = row.get(11)?;
    let updated_at: i64 = row.get(12)?;

    let parsed = (|| -> StorageResult<PeqProfile> {
        let kind = PeqProfileKind::from_db_str(&kind_raw)?;
        let source_kind = PeqSourceKind::from_db_str(&source_kind_raw)?;
        let band_count =
            u8::try_from(band_count_raw).map_err(|_| StorageError::CorruptDatabase {
                detail: format!("peq_profiles.band_count 超出 u8 范围：{band_count_raw}"),
            })?;
        let bands: Vec<StoredPeqBand> =
            serde_json::from_str(&bands_json).map_err(|source| StorageError::Serialization {
                context: "deserialize peq_profiles.bands_json",
                source,
            })?;
        let tags: Vec<String> =
            serde_json::from_str(&tags_json).map_err(|source| StorageError::Serialization {
                context: "deserialize peq_profiles.tags_json",
                source,
            })?;
        Ok(PeqProfile {
            id,
            kind,
            name,
            source_kind,
            source_id,
            band_count,
            pre_gain_db,
            bands,
            tags,
            sort_order,
            is_pinned_console: pinned_raw != 0,
            created_at,
            updated_at,
        })
    })();

    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_peq_band_preserves_storage_off_and_sanitizes_hardware_shared_slots() {
        let disabled_2 = StoredPeqBand {
            index: 2,
            freq_hz: 400,
            q: 2.0,
            gain_db: -3.0,
            filter_type: FilterType::Peaking,
            enabled: false,
        };
        assert_eq!(disabled_2.to_protocol_band().filter_type, FilterType::Off);
        let hw_2 = disabled_2.to_hardware_safe_band();
        assert_eq!(hw_2.filter_type, FilterType::Peaking);
        assert_eq!(hw_2.freq_hz, 1_000);
        assert!((hw_2.q - 0.75).abs() < 1e-6);
        assert_eq!(hw_2.gain_db, 0.0);

        let disabled_10 = StoredPeqBand {
            index: 10,
            ..disabled_2
        };
        assert_eq!(disabled_10.to_protocol_band().filter_type, FilterType::Off);
        assert_eq!(
            disabled_10.to_hardware_safe_band().filter_type,
            FilterType::Off
        );
    }
}
