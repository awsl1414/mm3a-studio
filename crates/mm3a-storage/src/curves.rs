//! 自定义目标频响曲线（`custom_target_curves`）与房间实测频响记录（`room_measurements`）仓储。

use mm3a_protocol::FrPoint;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{StorageError, StorageResult};

/// 频响曲线最少采样点数。
pub const MIN_CURVE_POINTS: usize = 2;
/// 曲线与测量记录名称最大字符数。
pub const MAX_CURVE_NAME_CHARS: usize = 64;

/// 持久化频响采样点（JSON 键对齐前端 `freqHz` / `splDb` 约定）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StoredFrPoint {
    pub freq_hz: f64,
    pub spl_db: f64,
}

impl From<FrPoint> for StoredFrPoint {
    fn from(point: FrPoint) -> Self {
        Self {
            freq_hz: point.freq_hz,
            spl_db: point.spl_db,
        }
    }
}

impl From<StoredFrPoint> for FrPoint {
    fn from(point: StoredFrPoint) -> Self {
        Self {
            freq_hz: point.freq_hz,
            spl_db: point.spl_db,
        }
    }
}

/// 用户自定义目标频响曲线记录（对应 `custom_target_curves` 表）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CustomTargetCurve {
    pub id: String,
    pub name: String,
    pub points: Vec<StoredFrPoint>,
    #[serde(default = "default_custom_tags")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub source_note: String,
    pub created_at: i64,
    pub updated_at: i64,
}

fn default_custom_tags() -> Vec<String> {
    vec!["Custom".to_owned()]
}

/// 房间扫频声道模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MeasurementChannelMode {
    Stereo,
    Left,
    Right,
}

impl MeasurementChannelMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stereo => "stereo",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn from_db_str(raw: &str) -> StorageResult<Self> {
        match raw {
            "stereo" => Ok(Self::Stereo),
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            other => Err(StorageError::CorruptDatabase {
                detail: format!("room_measurements.channel_mode 存在未知值 `{other}`"),
            }),
        }
    }
}

/// 房间实测频响记录（对应 `room_measurements` 表）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RoomMeasurement {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub room_label: String,
    pub channel_mode: MeasurementChannelMode,
    pub sample_rate_hz: u32,
    #[serde(default = "default_smoothing_oct")]
    pub smoothing_oct: u32,
    pub points: Vec<StoredFrPoint>,
    #[serde(default = "default_empty_object")]
    pub ir_summary: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic_cal_name: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

const fn default_smoothing_oct() -> u32 {
    6
}

fn default_empty_object() -> Value {
    Value::Object(serde_json::Map::new())
}

/// 校验频响曲线点表（至少 2 个点，所有频率为正有限值、声压为有限值）。
pub fn validate_fr_points(points: &[StoredFrPoint], field: &'static str) -> StorageResult<()> {
    if points.len() < MIN_CURVE_POINTS {
        return Err(StorageError::invalid_input(
            field,
            format!("频响曲线至少需要 {MIN_CURVE_POINTS} 个采样点"),
        ));
    }
    for (idx, pt) in points.iter().enumerate() {
        if !pt.freq_hz.is_finite() || pt.freq_hz <= 0.0 {
            return Err(StorageError::invalid_input(
                field,
                format!(
                    "第 {idx} 个采样点频率 `{}` 非法（必须为正有限值）",
                    pt.freq_hz
                ),
            ));
        }
        if !pt.spl_db.is_finite() {
            return Err(StorageError::invalid_input(
                field,
                format!("第 {idx} 个采样点幅度 `{}` 非法（必须为有限值）", pt.spl_db),
            ));
        }
    }
    Ok(())
}

/// 校验自定义目标曲线。
pub fn validate_custom_target_curve(curve: &CustomTargetCurve) -> StorageResult<()> {
    if curve.id.trim().is_empty() {
        return Err(StorageError::invalid_input("id", "目标曲线 ID 不能为空"));
    }
    let name_len = curve.name.trim().chars().count();
    if name_len == 0 || name_len > MAX_CURVE_NAME_CHARS {
        return Err(StorageError::invalid_input(
            "name",
            format!("目标曲线名称去除首尾空白后长度必须为 1..={MAX_CURVE_NAME_CHARS} 字符"),
        ));
    }
    validate_fr_points(&curve.points, "points")
}

/// 校验房间实测频响记录。
pub fn validate_room_measurement(measurement: &RoomMeasurement) -> StorageResult<()> {
    if measurement.id.trim().is_empty() {
        return Err(StorageError::invalid_input(
            "id",
            "房间测量记录 ID 不能为空",
        ));
    }
    let name_len = measurement.name.trim().chars().count();
    if name_len == 0 || name_len > MAX_CURVE_NAME_CHARS {
        return Err(StorageError::invalid_input(
            "name",
            format!("房间测量名称去除首尾空白后长度必须为 1..={MAX_CURVE_NAME_CHARS} 字符"),
        ));
    }
    if measurement.sample_rate_hz == 0 {
        return Err(StorageError::invalid_input(
            "sample_rate_hz",
            "采样率必须大于 0 Hz",
        ));
    }
    if !measurement.ir_summary.is_object() {
        return Err(StorageError::invalid_input(
            "ir_summary",
            "ir_summary 必须为 JSON 对象",
        ));
    }
    validate_fr_points(&measurement.points, "points")
}

pub(crate) fn list_custom_target_curves(
    conn: &Connection,
) -> StorageResult<Vec<CustomTargetCurve>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, points_json, tags_json, source_note, created_at, updated_at \
             FROM custom_target_curves \
             ORDER BY updated_at DESC, id ASC",
        )
        .map_err(|err| StorageError::from_sqlite("prepare list custom_target_curves", err))?;
    let rows = stmt
        .query_map([], row_to_custom_target_curve)
        .map_err(|err| StorageError::from_sqlite("query list custom_target_curves", err))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(
            row.map_err(|err| StorageError::from_sqlite("map custom_target_curve row", err))??,
        );
    }
    Ok(out)
}

pub(crate) fn get_custom_target_curve(
    conn: &Connection,
    id: &str,
) -> StorageResult<Option<CustomTargetCurve>> {
    conn.query_row(
        "SELECT id, name, points_json, tags_json, source_note, created_at, updated_at \
         FROM custom_target_curves WHERE id = ?1",
        [id],
        row_to_custom_target_curve,
    )
    .optional()
    .map_err(|err| StorageError::from_sqlite("get custom_target_curve", err))?
    .transpose()
}

pub(crate) fn upsert_custom_target_curve_tx(
    tx: &Transaction<'_>,
    curve: &CustomTargetCurve,
) -> StorageResult<()> {
    validate_custom_target_curve(curve)?;
    let points_json =
        serde_json::to_string(&curve.points).map_err(|source| StorageError::Serialization {
            context: "serialize custom_target_curves.points_json",
            source,
        })?;
    let tags_json =
        serde_json::to_string(&curve.tags).map_err(|source| StorageError::Serialization {
            context: "serialize custom_target_curves.tags_json",
            source,
        })?;

    tx.execute(
        "INSERT INTO custom_target_curves ( \
            id, name, points_json, tags_json, source_note, created_at, updated_at \
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT(id) DO UPDATE SET \
            name = excluded.name, \
            points_json = excluded.points_json, \
            tags_json = excluded.tags_json, \
            source_note = excluded.source_note, \
            updated_at = excluded.updated_at",
        params![
            curve.id,
            curve.name.trim(),
            points_json,
            tags_json,
            curve.source_note,
            curve.created_at,
            curve.updated_at,
        ],
    )
    .map_err(|err| StorageError::from_sqlite("upsert custom_target_curve", err))?;

    Ok(())
}

pub(crate) fn delete_custom_target_curve_tx(tx: &Transaction<'_>, id: &str) -> StorageResult<bool> {
    let affected = tx
        .execute("DELETE FROM custom_target_curves WHERE id = ?1", [id])
        .map_err(|err| StorageError::from_sqlite("delete custom_target_curve", err))?;
    Ok(affected > 0)
}

pub(crate) fn list_room_measurements(conn: &Connection) -> StorageResult<Vec<RoomMeasurement>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, room_label, channel_mode, sample_rate_hz, smoothing_oct, \
             points_json, ir_summary_json, mic_cal_name, created_at, updated_at \
             FROM room_measurements \
             ORDER BY updated_at DESC, id ASC",
        )
        .map_err(|err| StorageError::from_sqlite("prepare list room_measurements", err))?;
    let rows = stmt
        .query_map([], row_to_room_measurement)
        .map_err(|err| StorageError::from_sqlite("query list room_measurements", err))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|err| StorageError::from_sqlite("map room_measurement row", err))??);
    }
    Ok(out)
}

pub(crate) fn get_room_measurement(
    conn: &Connection,
    id: &str,
) -> StorageResult<Option<RoomMeasurement>> {
    conn.query_row(
        "SELECT id, name, room_label, channel_mode, sample_rate_hz, smoothing_oct, \
         points_json, ir_summary_json, mic_cal_name, created_at, updated_at \
         FROM room_measurements WHERE id = ?1",
        [id],
        row_to_room_measurement,
    )
    .optional()
    .map_err(|err| StorageError::from_sqlite("get room_measurement", err))?
    .transpose()
}

pub(crate) fn upsert_room_measurement_tx(
    tx: &Transaction<'_>,
    measurement: &RoomMeasurement,
) -> StorageResult<()> {
    validate_room_measurement(measurement)?;
    let points_json = serde_json::to_string(&measurement.points).map_err(|source| {
        StorageError::Serialization {
            context: "serialize room_measurements.points_json",
            source,
        }
    })?;
    let ir_summary_json = serde_json::to_string(&measurement.ir_summary).map_err(|source| {
        StorageError::Serialization {
            context: "serialize room_measurements.ir_summary_json",
            source,
        }
    })?;

    tx.execute(
        "INSERT INTO room_measurements ( \
            id, name, room_label, channel_mode, sample_rate_hz, smoothing_oct, \
            points_json, ir_summary_json, mic_cal_name, created_at, updated_at \
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) \
         ON CONFLICT(id) DO UPDATE SET \
            name = excluded.name, \
            room_label = excluded.room_label, \
            channel_mode = excluded.channel_mode, \
            sample_rate_hz = excluded.sample_rate_hz, \
            smoothing_oct = excluded.smoothing_oct, \
            points_json = excluded.points_json, \
            ir_summary_json = excluded.ir_summary_json, \
            mic_cal_name = excluded.mic_cal_name, \
            updated_at = excluded.updated_at",
        params![
            measurement.id,
            measurement.name.trim(),
            measurement.room_label,
            measurement.channel_mode.as_str(),
            i64::from(measurement.sample_rate_hz),
            i64::from(measurement.smoothing_oct),
            points_json,
            ir_summary_json,
            measurement.mic_cal_name,
            measurement.created_at,
            measurement.updated_at,
        ],
    )
    .map_err(|err| StorageError::from_sqlite("upsert room_measurement", err))?;

    Ok(())
}

pub(crate) fn delete_room_measurement_tx(tx: &Transaction<'_>, id: &str) -> StorageResult<bool> {
    let affected = tx
        .execute("DELETE FROM room_measurements WHERE id = ?1", [id])
        .map_err(|err| StorageError::from_sqlite("delete room_measurement", err))?;
    Ok(affected > 0)
}

fn row_to_custom_target_curve(row: &Row<'_>) -> rusqlite::Result<StorageResult<CustomTargetCurve>> {
    let id: String = row.get(0)?;
    let name: String = row.get(1)?;
    let points_json: String = row.get(2)?;
    let tags_json: String = row.get(3)?;
    let source_note: String = row.get(4)?;
    let created_at: i64 = row.get(5)?;
    let updated_at: i64 = row.get(6)?;

    let parsed = (|| -> StorageResult<CustomTargetCurve> {
        let points: Vec<StoredFrPoint> =
            serde_json::from_str(&points_json).map_err(|source| StorageError::Serialization {
                context: "deserialize custom_target_curves.points_json",
                source,
            })?;
        let tags: Vec<String> =
            serde_json::from_str(&tags_json).map_err(|source| StorageError::Serialization {
                context: "deserialize custom_target_curves.tags_json",
                source,
            })?;
        Ok(CustomTargetCurve {
            id,
            name,
            points,
            tags,
            source_note,
            created_at,
            updated_at,
        })
    })();

    Ok(parsed)
}

fn row_to_room_measurement(row: &Row<'_>) -> rusqlite::Result<StorageResult<RoomMeasurement>> {
    let id: String = row.get(0)?;
    let name: String = row.get(1)?;
    let room_label: String = row.get(2)?;
    let channel_mode_raw: String = row.get(3)?;
    let sample_rate_raw: i64 = row.get(4)?;
    let smoothing_raw: i64 = row.get(5)?;
    let points_json: String = row.get(6)?;
    let ir_summary_json: String = row.get(7)?;
    let mic_cal_name: Option<String> = row.get(8)?;
    let created_at: i64 = row.get(9)?;
    let updated_at: i64 = row.get(10)?;

    let parsed = (|| -> StorageResult<RoomMeasurement> {
        let channel_mode = MeasurementChannelMode::from_db_str(&channel_mode_raw)?;
        let sample_rate_hz =
            u32::try_from(sample_rate_raw).map_err(|_| StorageError::CorruptDatabase {
                detail: format!("room_measurements.sample_rate_hz 非法：{sample_rate_raw}"),
            })?;
        let smoothing_oct =
            u32::try_from(smoothing_raw).map_err(|_| StorageError::CorruptDatabase {
                detail: format!("room_measurements.smoothing_oct 非法：{smoothing_raw}"),
            })?;
        let points: Vec<StoredFrPoint> =
            serde_json::from_str(&points_json).map_err(|source| StorageError::Serialization {
                context: "deserialize room_measurements.points_json",
                source,
            })?;
        let ir_summary: Value = serde_json::from_str(&ir_summary_json).map_err(|source| {
            StorageError::Serialization {
                context: "deserialize room_measurements.ir_summary_json",
                source,
            }
        })?;
        Ok(RoomMeasurement {
            id,
            name,
            room_label,
            channel_mode,
            sample_rate_hz,
            smoothing_oct,
            points,
            ir_summary,
            mic_cal_name,
            created_at,
            updated_at,
        })
    })();

    Ok(parsed)
}
