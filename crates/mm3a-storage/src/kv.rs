//! 轻量结构化键值状态仓储（`app_kv_state` 表）。

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{StorageError, StorageResult};

/// 键值键名最大字符数。
pub const MAX_KV_KEY_CHARS: usize = 128;

/// 键值命名空间枚举（严格收口业务域，防止键名漂移）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum KvNamespace {
    Console,
    Mascot,
    Community,
    Theme,
    Ai,
    Desktop,
    Migration,
}

impl KvNamespace {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Console => "console",
            Self::Mascot => "mascot",
            Self::Community => "community",
            Self::Theme => "theme",
            Self::Ai => "ai",
            Self::Desktop => "desktop",
            Self::Migration => "migration",
        }
    }

    pub fn from_db_str(raw: &str) -> StorageResult<Self> {
        match raw {
            "console" => Ok(Self::Console),
            "mascot" => Ok(Self::Mascot),
            "community" => Ok(Self::Community),
            "theme" => Ok(Self::Theme),
            "ai" => Ok(Self::Ai),
            "desktop" => Ok(Self::Desktop),
            "migration" => Ok(Self::Migration),
            other => Err(StorageError::CorruptDatabase {
                detail: format!("app_kv_state.namespace 存在未知值 `{other}`"),
            }),
        }
    }
}

/// 单条轻量键值状态记录（对应 `app_kv_state` 表）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct KvEntry {
    pub key: String,
    pub namespace: KvNamespace,
    pub value: Value,
    pub updated_at: i64,
}

/// 校验 KV 键名。
pub fn validate_kv_key(key: &str) -> StorageResult<()> {
    let trimmed = key.trim();
    if trimmed.is_empty() || trimmed != key {
        return Err(StorageError::invalid_input(
            "key",
            "KV 键名不能为空且不得含首尾空白",
        ));
    }
    if key.chars().count() > MAX_KV_KEY_CHARS {
        return Err(StorageError::invalid_input(
            "key",
            format!("KV 键名长度不得超过 {MAX_KV_KEY_CHARS} 字符"),
        ));
    }
    Ok(())
}

pub(crate) fn get_kv(conn: &Connection, key: &str) -> StorageResult<Option<KvEntry>> {
    conn.query_row(
        "SELECT key, namespace, value_json, updated_at FROM app_kv_state WHERE key = ?1",
        [key],
        row_to_kv_entry,
    )
    .optional()
    .map_err(|err| StorageError::from_sqlite("get app_kv_state", err))?
    .transpose()
}

pub(crate) fn get_kv_namespace(
    conn: &Connection,
    namespace: KvNamespace,
) -> StorageResult<Vec<KvEntry>> {
    let mut stmt = conn
        .prepare(
            "SELECT key, namespace, value_json, updated_at \
             FROM app_kv_state WHERE namespace = ?1 ORDER BY key ASC",
        )
        .map_err(|err| StorageError::from_sqlite("prepare get_kv_namespace", err))?;
    let rows = stmt
        .query_map([namespace.as_str()], row_to_kv_entry)
        .map_err(|err| StorageError::from_sqlite("query get_kv_namespace", err))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|err| StorageError::from_sqlite("map kv_entry row", err))??);
    }
    Ok(out)
}

pub(crate) fn list_all_kv(conn: &Connection) -> StorageResult<Vec<KvEntry>> {
    let mut stmt = conn
        .prepare(
            "SELECT key, namespace, value_json, updated_at \
             FROM app_kv_state ORDER BY namespace ASC, key ASC",
        )
        .map_err(|err| StorageError::from_sqlite("prepare list_all_kv", err))?;
    let rows = stmt
        .query_map([], row_to_kv_entry)
        .map_err(|err| StorageError::from_sqlite("query list_all_kv", err))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|err| StorageError::from_sqlite("map kv_entry row", err))??);
    }
    Ok(out)
}

pub(crate) fn set_kv_tx(
    tx: &Transaction<'_>,
    key: &str,
    namespace: KvNamespace,
    value: &Value,
    updated_at: i64,
) -> StorageResult<()> {
    validate_kv_key(key)?;
    let value_json =
        serde_json::to_string(value).map_err(|source| StorageError::Serialization {
            context: "serialize app_kv_state.value_json",
            source,
        })?;

    tx.execute(
        "INSERT INTO app_kv_state (key, namespace, value_json, updated_at) \
         VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT(key) DO UPDATE SET \
            namespace = excluded.namespace, \
            value_json = excluded.value_json, \
            updated_at = excluded.updated_at",
        params![key, namespace.as_str(), value_json, updated_at],
    )
    .map_err(|err| StorageError::from_sqlite("upsert app_kv_state", err))?;

    Ok(())
}

pub(crate) fn delete_kv_tx(tx: &Transaction<'_>, key: &str) -> StorageResult<bool> {
    let affected = tx
        .execute("DELETE FROM app_kv_state WHERE key = ?1", [key])
        .map_err(|err| StorageError::from_sqlite("delete app_kv_state", err))?;
    Ok(affected > 0)
}

pub(crate) fn delete_kv_namespace_tx(
    tx: &Transaction<'_>,
    namespace: KvNamespace,
) -> StorageResult<usize> {
    tx.execute(
        "DELETE FROM app_kv_state WHERE namespace = ?1",
        [namespace.as_str()],
    )
    .map_err(|err| StorageError::from_sqlite("delete app_kv_state namespace", err))
}

fn row_to_kv_entry(row: &Row<'_>) -> rusqlite::Result<StorageResult<KvEntry>> {
    let key: String = row.get(0)?;
    let ns_raw: String = row.get(1)?;
    let value_json: String = row.get(2)?;
    let updated_at: i64 = row.get(3)?;

    let parsed = (|| -> StorageResult<KvEntry> {
        let namespace = KvNamespace::from_db_str(&ns_raw)?;
        let value: Value =
            serde_json::from_str(&value_json).map_err(|source| StorageError::Serialization {
                context: "deserialize app_kv_state.value_json",
                source,
            })?;
        Ok(KvEntry {
            key,
            namespace,
            value,
            updated_at,
        })
    })();

    Ok(parsed)
}
