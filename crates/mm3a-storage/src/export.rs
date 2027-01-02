//! 脱敏整库备份导出与幂等导入（`StorageExportBundleV1`）。
//!
//! 安全红线：
//! - 物理上不持有任何 L4 密钥库引用；
//! - 导出时对 `kv_state`、`preferences` 与 `ai_conversations` 执行二次敏感键名与明文凭据过滤，确保 `redacted = true`；
//! - 导入前执行完整 Fail-Closed 校验（拒绝 `pre_gain_db > 0.0`、非法频段、疑似明文密钥或未知高版本 Schema）；
//! - `ImportMode::ReplaceAll` 在写入前自动对磁盘库执行在线备份。

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ai_history::{
    AiConversation, AiMessage, assert_no_secret_leak, detect_secret_leak,
    json_contains_sensitive_key, list_conversations, list_messages, upsert_conversation_tx,
    validate_ai_conversation, validate_ai_message,
};
use crate::community_cache::{
    CommunityFavoriteCacheEntry, list_favorites, upsert_favorite_tx, validate_community_favorite,
};
use crate::curves::{
    CustomTargetCurve, RoomMeasurement, list_custom_target_curves, list_room_measurements,
    upsert_custom_target_curve_tx, upsert_room_measurement_tx, validate_custom_target_curve,
    validate_room_measurement,
};
use crate::error::{StorageError, StorageResult};
use crate::kv::{KvNamespace, list_all_kv, set_kv_tx, validate_kv_key};
use crate::peq::{PeqProfile, list_profiles, upsert_profile_tx, validate_peq_profile};

/// 当前导出包 Schema 版本。
pub const EXPORT_BUNDLE_SCHEMA_VERSION: u32 = 1;

/// 导出包内附带消息明细的 AI 对话记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExportedAiConversation {
    #[serde(flatten)]
    pub conversation: AiConversation,
    #[serde(default)]
    pub messages: Vec<AiMessage>,
}

/// 导出包内单条轻量 KV 记录（保留命名空间与更新时间，供精准幂等导入）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExportedKvEntry {
    pub namespace: KvNamespace,
    pub value: Value,
    pub updated_at: i64,
}

/// 脱敏整库备份导出包（`v1`，物理隔离 L4 密钥）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StorageExportBundleV1 {
    pub schema_version: u32,
    pub exported_at: String,
    pub app_version: String,
    pub redacted: bool,
    #[serde(default)]
    pub peq_profiles: Vec<PeqProfile>,
    #[serde(default)]
    pub custom_target_curves: Vec<CustomTargetCurve>,
    #[serde(default)]
    pub room_measurements: Vec<RoomMeasurement>,
    #[serde(default)]
    pub community_favorites: Vec<CommunityFavoriteCacheEntry>,
    #[serde(default)]
    pub ai_conversations: Vec<ExportedAiConversation>,
    #[serde(default)]
    pub kv_state: BTreeMap<String, ExportedKvEntry>,
    #[serde(default = "default_empty_object")]
    pub preferences: Value,
}

fn default_empty_object() -> Value {
    Value::Object(Map::new())
}

/// 备份导入合并策略。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    /// 默认幂等合并：按主键比较 `updated_at`（社区收藏比较 `synced_at`），仅当导入条目更新时覆盖。
    #[default]
    MergeKeepNewer,
    /// 全量替换：先自动创建本地 `.pre-import.bak` 备份，再于单事务内替换 7 张业务表数据。
    ReplaceAll,
}

/// 整库导入执行统计报告。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub peq_profiles_applied: usize,
    pub custom_target_curves_applied: usize,
    pub room_measurements_applied: usize,
    pub community_favorites_applied: usize,
    pub ai_conversations_applied: usize,
    pub ai_messages_applied: usize,
    pub kv_entries_applied: usize,
    pub kv_entries_redacted_skipped: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<String>,
}

/// 敏感键名特征子串（统一转小写并去除 `_`/`-` 后匹配）。
const SENSITIVE_KEY_TOKENS: &[&str] = &[
    "secret",
    "token",
    "apikey",
    "password",
    "passwd",
    "credential",
    "authorization",
    "privatekey",
    "sessionkey",
    "accesskey",
    "refreshkey",
];

/// 判断键名是否命中敏感凭据黑名单。
pub fn is_sensitive_key_name(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(|c| *c != '_' && *c != '-' && *c != ' ')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    SENSITIVE_KEY_TOKENS
        .iter()
        .any(|needle| normalized.contains(needle))
}

/// 递归清洗 JSON 对象中的敏感键名与疑似明文密钥字符串。
pub fn sanitize_json_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if is_sensitive_key_name(k) {
                    continue;
                }
                out.insert(k.clone(), sanitize_json_value(v));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(sanitize_json_value).collect()),
        Value::String(text) => {
            if detect_secret_leak(text).is_some() {
                Value::String("[REDACTED]".to_owned())
            } else {
                Value::String(text.clone())
            }
        }
        other => other.clone(),
    }
}

/// 将 Unix 秒级时间戳格式化为 `YYYY-MM-DDTHH:MM:SSZ`（UTC，零外部时间库依赖）。
pub fn format_unix_secs_iso8601(unix_secs: i64) -> String {
    let secs_per_day = 86_400_i64;
    let days = unix_secs.div_euclid(secs_per_day);
    let secs_of_day = unix_secs.rem_euclid(secs_per_day);

    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant civil-from-days 算法（以 1970-01-01 为 0 天）。
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// 导入前全量 Fail-Closed 校验（不修改数据库）。
pub fn validate_export_bundle(bundle: &StorageExportBundleV1) -> StorageResult<()> {
    if bundle.schema_version == 0 {
        return Err(StorageError::invalid_input(
            "schemaVersion",
            "导出包 schemaVersion 必须 >= 1",
        ));
    }
    if bundle.schema_version > EXPORT_BUNDLE_SCHEMA_VERSION {
        return Err(StorageError::UnsupportedSchemaVersion {
            found: bundle.schema_version,
            supported: EXPORT_BUNDLE_SCHEMA_VERSION,
        });
    }

    for profile in &bundle.peq_profiles {
        validate_peq_profile(profile)?;
    }
    for curve in &bundle.custom_target_curves {
        validate_custom_target_curve(curve)?;
    }
    for measurement in &bundle.room_measurements {
        validate_room_measurement(measurement)?;
    }
    for favorite in &bundle.community_favorites {
        validate_community_favorite(favorite)?;
    }
    for conv in &bundle.ai_conversations {
        validate_ai_conversation(&conv.conversation)?;
        for msg in &conv.messages {
            if msg.conversation_id != conv.conversation.id {
                return Err(StorageError::invalid_input(
                    "aiConversations.messages.conversationId",
                    format!(
                        "消息 `{}` 声明的 conversationId `{}` 与所属会话 `{}` 不一致",
                        msg.id, msg.conversation_id, conv.conversation.id
                    ),
                ));
            }
            validate_ai_message(msg)?;
        }
    }
    for (key, entry) in &bundle.kv_state {
        validate_kv_key(key)?;
        if !is_sensitive_key_name(key) {
            let serialized = serde_json::to_string(&entry.value).map_err(|source| {
                StorageError::Serialization {
                    context: "serialize kv_state value for secret scan",
                    source,
                }
            })?;
            assert_no_secret_leak(&serialized)?;
        }
    }
    Ok(())
}

pub(crate) fn build_export_bundle(
    conn: &Connection,
    app_version: &str,
    exported_at: &str,
    preferences: Option<&Value>,
) -> StorageResult<StorageExportBundleV1> {
    let peq_profiles = list_profiles(conn, None)?;
    let custom_target_curves = list_custom_target_curves(conn)?;
    let room_measurements = list_room_measurements(conn)?;
    let community_favorites = list_favorites(conn, None)?;

    let conversations = list_conversations(conn, None)?;
    let mut ai_conversations = Vec::with_capacity(conversations.len());
    for conv in conversations {
        let raw_messages = list_messages(conn, &conv.id)?;
        let safe_messages: Vec<AiMessage> = raw_messages
            .into_iter()
            .filter(|msg| {
                if detect_secret_leak(&msg.content).is_some() {
                    return false;
                }
                if let Some(structured) = &msg.structured_json {
                    if json_contains_sensitive_key(structured) {
                        return false;
                    }
                    if let Ok(serialized) = serde_json::to_string(structured)
                        && detect_secret_leak(&serialized).is_some()
                    {
                        return false;
                    }
                }
                true
            })
            .map(|mut msg| {
                msg.structured_json = msg.structured_json.as_ref().map(sanitize_json_value);
                msg
            })
            .collect();
        ai_conversations.push(ExportedAiConversation {
            conversation: conv,
            messages: safe_messages,
        });
    }

    let raw_kv = list_all_kv(conn)?;
    let mut kv_state = BTreeMap::new();
    for entry in raw_kv {
        if is_sensitive_key_name(&entry.key) {
            continue;
        }
        kv_state.insert(
            entry.key,
            ExportedKvEntry {
                namespace: entry.namespace,
                value: sanitize_json_value(&entry.value),
                updated_at: entry.updated_at,
            },
        );
    }

    let sanitized_prefs = preferences.map_or_else(default_empty_object, |v| {
        let cleaned = sanitize_json_value(v);
        if cleaned.is_object() {
            cleaned
        } else {
            default_empty_object()
        }
    });

    Ok(StorageExportBundleV1 {
        schema_version: EXPORT_BUNDLE_SCHEMA_VERSION,
        exported_at: exported_at.to_owned(),
        app_version: app_version.to_owned(),
        redacted: true,
        peq_profiles,
        custom_target_curves,
        room_measurements,
        community_favorites,
        ai_conversations,
        kv_state,
        preferences: sanitized_prefs,
    })
}

pub(crate) fn apply_import_bundle_tx(
    tx: &Transaction<'_>,
    bundle: &StorageExportBundleV1,
    mode: ImportMode,
) -> StorageResult<ImportReport> {
    let mut report = ImportReport::default();

    if mode == ImportMode::ReplaceAll {
        for sql in [
            "DELETE FROM ai_messages",
            "DELETE FROM ai_conversations",
            "DELETE FROM peq_profiles",
            "DELETE FROM custom_target_curves",
            "DELETE FROM room_measurements",
            "DELETE FROM community_favorites_cache",
            "DELETE FROM app_kv_state",
        ] {
            tx.execute(sql, [])
                .map_err(|err| StorageError::from_sqlite("clear table for ReplaceAll", err))?;
        }
    }

    for profile in &bundle.peq_profiles {
        if mode == ImportMode::ReplaceAll
            || should_apply_newer(
                tx,
                "peq_profiles",
                "id",
                "updated_at",
                &profile.id,
                profile.updated_at,
            )?
        {
            upsert_profile_tx(tx, profile)?;
            report.peq_profiles_applied += 1;
        }
    }

    for curve in &bundle.custom_target_curves {
        if mode == ImportMode::ReplaceAll
            || should_apply_newer(
                tx,
                "custom_target_curves",
                "id",
                "updated_at",
                &curve.id,
                curve.updated_at,
            )?
        {
            upsert_custom_target_curve_tx(tx, curve)?;
            report.custom_target_curves_applied += 1;
        }
    }

    for measurement in &bundle.room_measurements {
        if mode == ImportMode::ReplaceAll
            || should_apply_newer(
                tx,
                "room_measurements",
                "id",
                "updated_at",
                &measurement.id,
                measurement.updated_at,
            )?
        {
            upsert_room_measurement_tx(tx, measurement)?;
            report.room_measurements_applied += 1;
        }
    }

    for favorite in &bundle.community_favorites {
        if mode == ImportMode::ReplaceAll
            || should_apply_newer(
                tx,
                "community_favorites_cache",
                "preset_id",
                "synced_at",
                &favorite.preset_id,
                favorite.synced_at,
            )?
        {
            upsert_favorite_tx(tx, favorite)?;
            report.community_favorites_applied += 1;
        }
    }

    import_ai_conversations_tx(tx, &bundle.ai_conversations, mode, &mut report)?;
    import_kv_state_tx(tx, &bundle.kv_state, mode, &mut report)?;

    Ok(report)
}

fn import_ai_conversations_tx(
    tx: &Transaction<'_>,
    conversations: &[ExportedAiConversation],
    mode: ImportMode,
    report: &mut ImportReport,
) -> StorageResult<()> {
    for conv in conversations {
        if mode == ImportMode::ReplaceAll
            || should_apply_newer(
                tx,
                "ai_conversations",
                "id",
                "updated_at",
                &conv.conversation.id,
                conv.conversation.updated_at,
            )?
        {
            upsert_conversation_tx(tx, &conv.conversation)?;
            report.ai_conversations_applied += 1;
        }

        for msg in &conv.messages {
            let structured_str = match &msg.structured_json {
                Some(val) => Some(serde_json::to_string(val).map_err(|source| {
                    StorageError::Serialization {
                        context: "serialize imported ai_messages.structured_json",
                        source,
                    }
                })?),
                None => None,
            };
            let inserted = tx
                .execute(
                    "INSERT OR IGNORE INTO ai_messages ( \
                        id, conversation_id, role, content, source, structured_json, created_at \
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        msg.id,
                        msg.conversation_id,
                        msg.role.as_str(),
                        msg.content,
                        msg.source.as_str(),
                        structured_str,
                        msg.created_at,
                    ],
                )
                .map_err(|err| StorageError::from_sqlite("insert imported ai_message", err))?;
            if inserted > 0 {
                report.ai_messages_applied += 1;
            }
        }
    }
    Ok(())
}

fn import_kv_state_tx(
    tx: &Transaction<'_>,
    kv_state: &BTreeMap<String, ExportedKvEntry>,
    mode: ImportMode,
    report: &mut ImportReport,
) -> StorageResult<()> {
    for (key, entry) in kv_state {
        if is_sensitive_key_name(key) {
            report.kv_entries_redacted_skipped += 1;
            continue;
        }
        if mode == ImportMode::ReplaceAll
            || should_apply_newer(
                tx,
                "app_kv_state",
                "key",
                "updated_at",
                key,
                entry.updated_at,
            )?
        {
            let cleaned_val = sanitize_json_value(&entry.value);
            set_kv_tx(tx, key, entry.namespace, &cleaned_val, entry.updated_at)?;
            report.kv_entries_applied += 1;
        }
    }
    Ok(())
}

fn should_apply_newer(
    tx: &Transaction<'_>,
    table: &'static str,
    pk_col: &'static str,
    ts_col: &'static str,
    pk: &str,
    incoming_ts: i64,
) -> StorageResult<bool> {
    let sql = format!("SELECT {ts_col} FROM {table} WHERE {pk_col} = ?1");
    let existing: Option<i64> = tx
        .query_row(&sql, [pk], |row| row.get(0))
        .optional()
        .map_err(|err| StorageError::from_sqlite("query existing timestamp for merge", err))?;
    Ok(existing.is_none_or(|ts| incoming_ts > ts))
}
