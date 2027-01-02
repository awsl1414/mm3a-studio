//! SQLite 连接 PRAGMA 初始化、`PRAGMA user_version` 显式顺序迁移、升级前备份与一致性体检。

use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::backup::Backup;
use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::error::{StorageError, StorageResult, is_sqlite_busy, is_sqlite_corrupt};
use crate::paths::DB_FILE_NAME;

static BACKUP_TEMP_SEQ: AtomicU64 = AtomicU64::new(0);
static BUSY_JITTER_SEQ: AtomicU64 = AtomicU64::new(0);

/// 当前引擎支持的最高 Schema 版本号。
pub const LATEST_SCHEMA_VERSION: u32 = 1;
/// 升级前保留的 `mm3a.db.pre-v*.bak` 历史备份数量上限。
pub const MAX_MIGRATION_BACKUPS: usize = 2;
/// 多进程 WAL 锁竞争默认超时（毫秒）。
pub const DEFAULT_BUSY_TIMEOUT_MS: u32 = 5_000;
/// 默认页面缓存大小（负值表示 KiB，`-8000` 约 8 MB）。
pub const DEFAULT_CACHE_SIZE_KIB: i32 = -8_000;
/// 并发打开、PRAGMA 初始化、迁移与启动体检遇到 `SQLITE_BUSY` / `SQLITE_LOCKED` 时的有界退避序列（毫秒）。
///
/// 即使已先设置 `PRAGMA busy_timeout`，多个连接同时将新库从 `DELETE` 切换至 `WAL`
/// 或在共享锁下升级 `BEGIN IMMEDIATE` 时，SQLite 为避免死锁会立即返回 `SQLITE_BUSY`
/// 而不等待 `busy_timeout`；此处叠加带抖动指数退避以消除启动期并发竞态。
const OPEN_BUSY_RETRY_BACKOFF_MS: [u64; 7] = [15, 30, 60, 120, 200, 320, 500];

/// v1 核心业务 Schema（8 张 `STRICT` 表与查询索引）。
const MIGRATION_V1_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS peq_profiles (
    id                 TEXT    PRIMARY KEY NOT NULL,
    kind               TEXT    NOT NULL CHECK (kind IN ('stash', 'quick_peq', 'user_preset')),
    name               TEXT    NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 64),
    source_kind        TEXT    NOT NULL DEFAULT 'custom' CHECK (source_kind IN ('custom', 'curated', 'community', 'ai', 'autoeq')),
    source_id          TEXT,
    band_count         INTEGER NOT NULL CHECK (band_count BETWEEN 1 AND 32),
    pre_gain_db        REAL    NOT NULL CHECK (pre_gain_db >= -128.0 AND pre_gain_db <= 0.0),
    bands_json         TEXT    NOT NULL,
    tags_json          TEXT    NOT NULL DEFAULT '[]',
    sort_order         INTEGER NOT NULL DEFAULT 0,
    is_pinned_console  INTEGER NOT NULL DEFAULT 0 CHECK (is_pinned_console IN (0, 1)),
    created_at         INTEGER NOT NULL,
    updated_at         INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_peq_profiles_kind_order
    ON peq_profiles (kind, sort_order ASC, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_peq_profiles_pinned
    ON peq_profiles (is_pinned_console, sort_order ASC) WHERE is_pinned_console = 1;
CREATE INDEX IF NOT EXISTS idx_peq_profiles_source
    ON peq_profiles (source_kind, source_id) WHERE source_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS custom_target_curves (
    id          TEXT    PRIMARY KEY NOT NULL,
    name        TEXT    NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 64),
    points_json TEXT    NOT NULL,
    tags_json   TEXT    NOT NULL DEFAULT '["Custom"]',
    source_note TEXT    NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_custom_target_curves_updated
    ON custom_target_curves (updated_at DESC);

CREATE TABLE IF NOT EXISTS room_measurements (
    id                TEXT    PRIMARY KEY NOT NULL,
    name              TEXT    NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 64),
    room_label        TEXT    NOT NULL DEFAULT '',
    channel_mode      TEXT    NOT NULL DEFAULT 'stereo' CHECK (channel_mode IN ('stereo', 'left', 'right')),
    sample_rate_hz    INTEGER NOT NULL CHECK (sample_rate_hz > 0),
    smoothing_oct     INTEGER NOT NULL DEFAULT 6,
    points_json       TEXT    NOT NULL,
    ir_summary_json   TEXT    NOT NULL DEFAULT '{}',
    mic_cal_name      TEXT,
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_room_measurements_updated
    ON room_measurements (updated_at DESC);

CREATE TABLE IF NOT EXISTS community_favorites_cache (
    preset_id        TEXT    PRIMARY KEY NOT NULL,
    region           TEXT    NOT NULL DEFAULT 'cn' CHECK (region IN ('cn', 'en', 'jp', 'kr')),
    title            TEXT    NOT NULL,
    author           TEXT    NOT NULL DEFAULT '',
    summary          TEXT    NOT NULL DEFAULT '',
    pre_gain_db      REAL    NOT NULL CHECK (pre_gain_db >= -128.0 AND pre_gain_db <= 0.0),
    bands_json       TEXT    NOT NULL,
    tags_json        TEXT    NOT NULL DEFAULT '[]',
    remote_meta_json TEXT    NOT NULL DEFAULT '{}',
    sort_order       INTEGER NOT NULL DEFAULT 0,
    synced_at        INTEGER NOT NULL,
    created_at       INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_community_favorites_order
    ON community_favorites_cache (sort_order ASC, synced_at DESC);

CREATE TABLE IF NOT EXISTS ai_conversations (
    id          TEXT    PRIMARY KEY NOT NULL,
    scene       TEXT    NOT NULL CHECK (scene IN ('peq_tuning', 'mascot_chat', 'diagnostics')),
    title       TEXT    NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 120),
    provider_id TEXT    NOT NULL DEFAULT 'offline_rule',
    model_id    TEXT    NOT NULL DEFAULT '',
    pinned      INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_ai_conversations_scene_updated
    ON ai_conversations (scene, pinned DESC, updated_at DESC);

CREATE TABLE IF NOT EXISTS ai_messages (
    id               TEXT    PRIMARY KEY NOT NULL,
    conversation_id  TEXT    NOT NULL REFERENCES ai_conversations(id) ON DELETE CASCADE,
    role             TEXT    NOT NULL CHECK (role IN ('user', 'assistant', 'system')),
    content          TEXT    NOT NULL,
    source           TEXT    NOT NULL DEFAULT 'local_rule_fallback'
                             CHECK (source IN ('remote_llm', 'local_rule_fallback', 'user_input')),
    structured_json  TEXT,
    created_at       INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_ai_messages_conv_created
    ON ai_messages (conversation_id, created_at ASC);

CREATE TABLE IF NOT EXISTS app_kv_state (
    key         TEXT    PRIMARY KEY NOT NULL,
    namespace   TEXT    NOT NULL,
    value_json  TEXT    NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_app_kv_state_ns ON app_kv_state (namespace);

CREATE TABLE IF NOT EXISTS asset_blobs (
    id          TEXT    PRIMARY KEY NOT NULL,
    purpose     TEXT    NOT NULL CHECK (purpose IN ('assistant_avatar', 'custom_theme_bg', 'measurement_raw')),
    mime_type   TEXT    NOT NULL,
    byte_size   INTEGER NOT NULL CHECK (byte_size > 0 AND byte_size <= 2097152),
    sha256      TEXT    NOT NULL CHECK (length(sha256) = 64),
    rel_path    TEXT    NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_asset_blobs_purpose_singleton
    ON asset_blobs (purpose) WHERE purpose = 'assistant_avatar';
CREATE INDEX IF NOT EXISTS idx_asset_blobs_sha256 ON asset_blobs (sha256);
"#;

/// 显式顺序迁移注册表（版本号严格递增）。
const MIGRATIONS: &[(u32, &str)] = &[(1, MIGRATION_V1_SQL)];

/// 连接 PRAGMA 实时状态快照（供诊断与测试核验）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PragmaDiagnostics {
    pub busy_timeout_ms: i64,
    pub journal_mode: String,
    pub synchronous: i64,
    pub foreign_keys: bool,
    pub temp_store: i64,
    pub cache_size: i64,
    pub user_version: u32,
}

/// 单次迁移执行摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    pub previous_version: u32,
    pub current_version: u32,
    pub backup_path: Option<PathBuf>,
}

/// 按固定顺序初始化 SQLite 连接 PRAGMA。
///
/// `busy_timeout` 必须早于 `journal_mode = WAL` 设置，避免多进程首次建 WAL 时立即触发 `SQLITE_BUSY`。
pub fn apply_connection_pragmas(conn: &Connection, is_in_memory: bool) -> StorageResult<()> {
    conn.pragma_update(None, "busy_timeout", DEFAULT_BUSY_TIMEOUT_MS)
        .map_err(|err| StorageError::from_sqlite("pragma busy_timeout", err))?;

    if !is_in_memory {
        // 先读取当前日志模式；已处于 WAL 时跳过写头操作，降低多连接并发打开时的锁升级争用。
        let current_mode: String = conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .map_err(|err| StorageError::from_sqlite("query journal_mode", err))?;
        if !current_mode.eq_ignore_ascii_case("wal") {
            let journal_mode: String = conn
                .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))
                .map_err(|err| StorageError::from_sqlite("pragma journal_mode", err))?;
            if !journal_mode.eq_ignore_ascii_case("wal") {
                return Err(StorageError::MigrationFailed {
                    target_version: LATEST_SCHEMA_VERSION,
                    detail: format!("磁盘数据库启用 WAL 模式失败，SQLite 返回 `{journal_mode}`"),
                });
            }
        }
    }

    conn.pragma_update(None, "synchronous", "NORMAL")
        .map_err(|err| StorageError::from_sqlite("pragma synchronous", err))?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(|err| StorageError::from_sqlite("pragma foreign_keys", err))?;
    conn.pragma_update(None, "temp_store", "MEMORY")
        .map_err(|err| StorageError::from_sqlite("pragma temp_store", err))?;
    conn.pragma_update(None, "cache_size", DEFAULT_CACHE_SIZE_KIB)
        .map_err(|err| StorageError::from_sqlite("pragma cache_size", err))?;

    Ok(())
}

/// 读取当前连接的 PRAGMA 诊断快照。
pub fn read_pragma_diagnostics(conn: &Connection) -> StorageResult<PragmaDiagnostics> {
    let busy_timeout_ms: i64 = conn
        .pragma_query_value(None, "busy_timeout", |row| row.get(0))
        .map_err(|err| StorageError::from_sqlite("query busy_timeout", err))?;
    let journal_mode: String = conn
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .map_err(|err| StorageError::from_sqlite("query journal_mode", err))?;
    let synchronous: i64 = conn
        .pragma_query_value(None, "synchronous", |row| row.get(0))
        .map_err(|err| StorageError::from_sqlite("query synchronous", err))?;
    let foreign_keys_raw: i64 = conn
        .pragma_query_value(None, "foreign_keys", |row| row.get(0))
        .map_err(|err| StorageError::from_sqlite("query foreign_keys", err))?;
    let temp_store: i64 = conn
        .pragma_query_value(None, "temp_store", |row| row.get(0))
        .map_err(|err| StorageError::from_sqlite("query temp_store", err))?;
    let cache_size: i64 = conn
        .pragma_query_value(None, "cache_size", |row| row.get(0))
        .map_err(|err| StorageError::from_sqlite("query cache_size", err))?;
    let user_version = read_user_version(conn)?;

    Ok(PragmaDiagnostics {
        busy_timeout_ms,
        journal_mode,
        synchronous,
        foreign_keys: foreign_keys_raw != 0,
        temp_store,
        cache_size,
        user_version,
    })
}

/// 读取当前数据库 `PRAGMA user_version`。
pub fn read_user_version(conn: &Connection) -> StorageResult<u32> {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|err| StorageError::from_sqlite("query user_version", err))
}

/// 执行 `PRAGMA quick_check(1)` 启动快速一致性体检。
pub fn run_quick_check(conn: &Connection) -> StorageResult<()> {
    let result: String = conn
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(|err| StorageError::from_sqlite("pragma quick_check(1)", err))?;

    if result.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        Err(StorageError::CorruptDatabase {
            detail: format!("PRAGMA quick_check(1) 返回异常：{result}"),
        })
    }
}

/// 使用 SQLite 在线备份 API 将当前数据库写入同目录临时文件并原子重命名至目标路径。
pub fn backup_database_to(conn: &Connection, dest_path: &Path) -> StorageResult<()> {
    let parent = dest_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|err| StorageError::io("create backup dir", err))?;

    let seq = BACKUP_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let tmp_path = parent.join(format!(".backup-tmp-{pid}-{seq}.db"));

    let backup_res = (|| -> StorageResult<()> {
        let mut dst_conn = Connection::open(&tmp_path)
            .map_err(|err| StorageError::from_sqlite("open backup destination", err))?;
        let backup = Backup::new(conn, &mut dst_conn)
            .map_err(|err| StorageError::from_sqlite("init sqlite backup", err))?;
        backup
            .run_to_completion(100, Duration::from_millis(5), None)
            .map_err(|err| StorageError::from_sqlite("run sqlite backup", err))?;
        drop(backup);
        drop(dst_conn);
        // Windows 的 FlushFileBuffers（File::sync_all）要求具备 GENERIC_WRITE 权限，
        // 若以只读 File::open 打开会确定性返回 ERROR_ACCESS_DENIED。
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&tmp_path)
            .map_err(|err| StorageError::io("open temp backup file", err))?;
        file.sync_all()
            .map_err(|err| StorageError::io("sync temp backup file", err))?;
        Ok(())
    })();

    if let Err(err) = backup_res {
        cleanup_backup_temp_files(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, dest_path) {
        cleanup_backup_temp_files(&tmp_path);
        return Err(StorageError::io("rename temp backup file", err));
    }
    cleanup_backup_sidecars(&tmp_path);
    Ok(())
}

fn cleanup_backup_temp_files(tmp_path: &Path) {
    let _ = fs::remove_file(tmp_path);
    cleanup_backup_sidecars(tmp_path);
}

fn cleanup_backup_sidecars(base: &Path) {
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut os = base.as_os_str().to_os_string();
        os.push(suffix);
        let _ = fs::remove_file(PathBuf::from(os));
    }
}

fn map_migration_err(target_version: u32, err: &rusqlite::Error) -> StorageError {
    if is_sqlite_corrupt(err) {
        return StorageError::CorruptDatabase {
            detail: format!("migration v{target_version}: {err}"),
        };
    }
    if is_sqlite_busy(err) {
        return StorageError::Busy {
            attempts: 1,
            detail: err.to_string(),
        };
    }
    StorageError::MigrationFailed {
        target_version,
        detail: err.to_string(),
    }
}

fn busy_backoff_delay(base_ms: u64) -> Duration {
    let seq = BUSY_JITTER_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = u64::from(std::process::id());
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |dur| u64::from(dur.subsec_nanos()));
    let spread = (base_ms / 2).max(5);
    let jitter = seq.wrapping_mul(31).wrapping_add(pid).wrapping_add(nanos) % spread;
    Duration::from_millis(base_ms.saturating_add(jitter))
}

/// 针对打开、PRAGMA 初始化、迁移事务与启动 `quick_check` 的有界指数退避重试。
///
/// 仅在 `StorageError::Busy`（涵盖 `SQLITE_BUSY` / `SQLITE_LOCKED`）时退避重试，
/// 严格透传 `CorruptDatabase`、`UnsupportedSchemaVersion` 与其他致命错误。
fn retry_open_on_busy<T, F>(mut op: F) -> StorageResult<T>
where
    F: FnMut() -> StorageResult<T>,
{
    let max_attempts = OPEN_BUSY_RETRY_BACKOFF_MS.len() + 1;
    let max_attempts_u8 = u8::try_from(max_attempts).unwrap_or(u8::MAX);
    for attempt in 0..max_attempts {
        match op() {
            Ok(val) => return Ok(val),
            Err(StorageError::Busy { detail, .. }) => {
                if let Some(&base_ms) = OPEN_BUSY_RETRY_BACKOFF_MS.get(attempt) {
                    thread::sleep(busy_backoff_delay(base_ms));
                    continue;
                }
                return Err(StorageError::Busy {
                    attempts: max_attempts_u8,
                    detail,
                });
            }
            Err(err) => return Err(err),
        }
    }

    Err(StorageError::Busy {
        attempts: max_attempts_u8,
        detail: "SQLITE_BUSY open/migrate retry loop exhausted".to_owned(),
    })
}

/// 打开磁盘 SQLite 文件并执行 PRAGMA 初始化、顺序迁移与启动一致性体检（单层有界 `BUSY` 重试）。
pub(crate) fn open_disk_and_migrate(
    db_path: &Path,
) -> StorageResult<(Connection, MigrationReport)> {
    let mut backup_path = None;
    retry_open_on_busy(|| {
        let mut conn = Connection::open(db_path)
            .map_err(|err| StorageError::from_sqlite("open disk sqlite database", err))?;
        let report = open_and_migrate_once(&mut conn, Some(db_path), &mut backup_path)?;
        Ok((conn, report))
    })
}

/// 执行 `PRAGMA user_version` 显式顺序迁移与启动一致性体检。
///
/// 当发现 `user_version > LATEST_SCHEMA_VERSION` 时，严格 Fail-Closed 拒绝降级；
/// 对并发启动期的 `SQLITE_BUSY` / `SQLITE_LOCKED` 执行单层有界指数退避重试。
pub fn open_and_migrate(
    conn: &mut Connection,
    db_path: Option<&Path>,
) -> StorageResult<MigrationReport> {
    let mut backup_path = None;
    retry_open_on_busy(|| open_and_migrate_once(conn, db_path, &mut backup_path))
}

/// 在数据库同目录获取跨进程独占文件锁，用于串行化坏库隔离重建与 Schema 升级前备份。
pub(crate) fn acquire_db_dir_lock(db_path: &Path, lock_file_name: &str) -> StorageResult<File> {
    let parent = db_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|err| StorageError::io("create db lock dir", err))?;
    let lock_path = parent.join(lock_file_name);
    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|err| StorageError::io("open db advisory lock file", err))?;
    lock_file
        .lock()
        .map_err(|err| StorageError::io("acquire db advisory lock", err))?;
    Ok(lock_file)
}

/// 在调用方已持有迁移目录锁的前提下，重读 `user_version` 并在尚无同版本备份时创建升级前快照。
///
/// 防止多进程并发升级时晚到进程将已升级的库覆盖写入 `mm3a.db.pre-v{N}.bak`。
pub(crate) fn backup_pre_migration_if_needed(
    conn: &Connection,
    db_path: &Path,
    expected_ver: u32,
    latest_ver: u32,
) -> StorageResult<Option<PathBuf>> {
    let locked_ver = read_user_version(conn)?;
    if locked_ver > latest_ver {
        return Err(StorageError::UnsupportedSchemaVersion {
            found: locked_ver,
            supported: latest_ver,
        });
    }
    if locked_ver == 0 || locked_ver >= latest_ver || locked_ver != expected_ver {
        return Ok(None);
    }
    let Some(parent) = db_path.parent() else {
        return Ok(None);
    };
    let next_ver = locked_ver + 1;
    let target = parent.join(format!("{DB_FILE_NAME}.pre-v{next_ver}.bak"));
    if !target.exists() {
        backup_database_to(conn, &target)?;
        prune_old_migration_backups(parent, MAX_MIGRATION_BACKUPS)?;
    }
    Ok(Some(target))
}

fn open_and_migrate_once(
    conn: &mut Connection,
    db_path: Option<&Path>,
    backup_path: &mut Option<PathBuf>,
) -> StorageResult<MigrationReport> {
    apply_connection_pragmas(conn, db_path.is_none())?;
    let current_ver = read_user_version(conn)?;

    if current_ver > LATEST_SCHEMA_VERSION {
        return Err(StorageError::UnsupportedSchemaVersion {
            found: current_ver,
            supported: LATEST_SCHEMA_VERSION,
        });
    }

    if current_ver < LATEST_SCHEMA_VERSION {
        // 已有磁盘库跨版本升级时持目录锁串行化「升级前备份 + DDL 迁移」，
        // 避免并发进程在完成升级后覆写 pre-v{N}.bak。
        let migration_lock = match db_path {
            Some(path) if current_ver > 0 => {
                Some(acquire_db_dir_lock(path, ".mm3a-migration.lock")?)
            }
            _ => None,
        };
        let effective_ver = if migration_lock.is_some() {
            read_user_version(conn)?
        } else {
            current_ver
        };
        if effective_ver > LATEST_SCHEMA_VERSION {
            return Err(StorageError::UnsupportedSchemaVersion {
                found: effective_ver,
                supported: LATEST_SCHEMA_VERSION,
            });
        }
        if let Some(path) = db_path
            && effective_ver > 0
            && effective_ver < LATEST_SCHEMA_VERSION
            && backup_path.is_none()
        {
            *backup_path =
                backup_pre_migration_if_needed(conn, path, effective_ver, LATEST_SCHEMA_VERSION)?;
        }

        for &(target_ver, sql) in MIGRATIONS {
            if target_ver <= effective_ver {
                continue;
            }
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|err| map_migration_err(target_ver, &err))?;
            // 事务内重读 user_version，防止多进程并发迁移重复执行 DDL 或回退版本。
            let tx_ver: u32 = tx
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .map_err(|err| map_migration_err(target_ver, &err))?;
            if tx_ver > LATEST_SCHEMA_VERSION {
                return Err(StorageError::UnsupportedSchemaVersion {
                    found: tx_ver,
                    supported: LATEST_SCHEMA_VERSION,
                });
            }
            if tx_ver >= target_ver {
                continue;
            }
            tx.execute_batch(sql)
                .map_err(|err| map_migration_err(target_ver, &err))?;
            tx.pragma_update(None, "user_version", target_ver)
                .map_err(|err| map_migration_err(target_ver, &err))?;
            tx.commit()
                .map_err(|err| map_migration_err(target_ver, &err))?;
        }
    }

    run_quick_check(conn)?;

    Ok(MigrationReport {
        previous_version: current_ver,
        current_version: read_user_version(conn)?,
        backup_path: backup_path.clone(),
    })
}

/// 仅保留最近 `keep` 份 `mm3a.db.pre-v*.bak` 迁移前备份文件。
fn prune_old_migration_backups(dir: &Path, keep: usize) -> StorageResult<()> {
    let prefix = format!("{DB_FILE_NAME}.pre-v");
    let mut entries: Vec<(u32, PathBuf)> = Vec::new();

    for entry in fs::read_dir(dir).map_err(|err| StorageError::io("read backup dir", err))? {
        let entry = entry.map_err(|err| StorageError::io("read backup dir entry", err))?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if let Some(rest) = name.strip_prefix(&prefix)
            && let Some(ver_str) = rest.strip_suffix(".bak")
            && let Ok(ver) = ver_str.parse::<u32>()
        {
            entries.push((ver, entry.path()));
        }
    }

    if entries.len() <= keep {
        return Ok(());
    }

    entries.sort_by_key(|(ver, _)| *ver);
    let remove_count = entries.len().saturating_sub(keep);
    for (_, path) in entries.into_iter().take(remove_count) {
        if let Err(err) = fs::remove_file(&path)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(StorageError::io("prune old migration backup", err));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Barrier};

    use super::*;

    #[test]
    fn retry_open_on_busy_retries_until_success_and_reports_exact_attempts_on_exhaustion() {
        let mut calls = 0_usize;
        let value = retry_open_on_busy(|| {
            calls += 1;
            if calls < 3 {
                Err(StorageError::Busy {
                    attempts: 1,
                    detail: "simulated wal race".to_owned(),
                })
            } else {
                Ok("ok")
            }
        })
        .expect("transient busy must recover");
        assert_eq!(value, "ok");
        assert_eq!(calls, 3);

        let mut exhausted = 0_usize;
        let err = retry_open_on_busy::<(), _>(|| {
            exhausted += 1;
            Err(StorageError::Busy {
                attempts: 1,
                detail: "persistent lock".to_owned(),
            })
        })
        .expect_err("persistent busy must fail after cap");
        let expected = u8::try_from(OPEN_BUSY_RETRY_BACKOFF_MS.len() + 1).expect("fits u8");
        assert_eq!(usize::from(expected), exhausted);
        assert!(matches!(err, StorageError::Busy { attempts, .. } if attempts == expected));

        let mut non_busy = 0_usize;
        let err = retry_open_on_busy::<(), _>(|| {
            non_busy += 1;
            Err(StorageError::CorruptDatabase {
                detail: "corrupt page".to_owned(),
            })
        })
        .expect_err("non-busy error must not retry");
        assert_eq!(non_busy, 1);
        assert!(matches!(err, StorageError::CorruptDatabase { .. }));
    }

    #[test]
    fn open_disk_and_migrate_handles_barrier_synchronized_concurrent_wal_bootstrap() {
        let dir = std::env::temp_dir().join(format!(
            "mm3a-migrations-barrier-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        let db_path = dir.join(DB_FILE_NAME);

        let workers = 8_usize;
        let barrier = Arc::new(Barrier::new(workers));
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let p = db_path.clone();
            let b = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                b.wait();
                let (conn, report) =
                    open_disk_and_migrate(&p).expect("concurrent open_disk_and_migrate must pass");
                assert_eq!(report.current_version, LATEST_SCHEMA_VERSION);
                let diag = read_pragma_diagnostics(&conn).expect("read pragmas");
                assert_eq!(diag.busy_timeout_ms, i64::from(DEFAULT_BUSY_TIMEOUT_MS));
                assert_eq!(diag.journal_mode.to_ascii_lowercase(), "wal");
            }));
        }
        for handle in handles {
            handle.join().expect("join barrier worker");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_database_to_and_pre_migration_lock_preserve_v1_snapshot_under_concurrent_upgrade() {
        let dir = std::env::temp_dir().join(format!(
            "mm3a-migrations-m05-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        let db_path = dir.join(DB_FILE_NAME);

        // 初始化 v1 磁盘库并写入 v1 特征键。
        let (conn_a, _) = open_disk_and_migrate(&db_path).expect("open v1 db");
        conn_a
            .execute(
                "INSERT INTO app_kv_state (key, namespace, value_json, updated_at) \
                 VALUES ('schema_marker', 'migration', '\"v1\"', 100)",
                [],
            )
            .expect("seed v1 marker");

        // H-01: 直接校验 backup_database_to 可读写句柄 sync_all + 原子落盘。
        let manual_bak = dir.join("manual-sync-check.bak");
        backup_database_to(&conn_a, &manual_bak).expect("backup_database_to must pass");
        let manual_conn = Connection::open(&manual_bak).expect("open manual backup");
        run_quick_check(&manual_conn).expect("manual backup quick_check");

        // M-05: 模拟并发 v1 -> v2 升级，进程 A 持锁创建 pre-v2.bak 并升级至 v2；
        // 进程 B（持有陈旧 expected_ver=1）等待锁释放后进入，绝不得将 v2 库覆写至 pre-v2.bak。
        let lock_a = acquire_db_dir_lock(&db_path, ".mm3a-migration.lock").expect("lock A");
        let bak_a = backup_pre_migration_if_needed(&conn_a, &db_path, 1, 2)
            .expect("backup A")
            .expect("A must create pre-v2.bak");
        conn_a
            .execute(
                "UPDATE app_kv_state SET value_json = '\"v2\"' WHERE key = 'schema_marker'",
                [],
            )
            .expect("write v2 marker");
        conn_a
            .pragma_update(None, "user_version", 2_u32)
            .expect("bump user_version to 2");

        let db_path_b = db_path.clone();
        let peer = thread::spawn(move || {
            let conn_b = Connection::open(&db_path_b).expect("open peer conn");
            let _lock_b = acquire_db_dir_lock(&db_path_b, ".mm3a-migration.lock").expect("lock B");
            backup_pre_migration_if_needed(&conn_b, &db_path_b, 1, 2).expect("peer backup check")
        });

        thread::sleep(Duration::from_millis(25));
        drop(lock_a);

        let peer_result = peer.join().expect("join peer");
        assert!(
            peer_result.is_none(),
            "已升级至 v2 后，晚到进程不得重复创建或覆写 pre-v2.bak"
        );

        let bak_conn = Connection::open(&bak_a).expect("open pre-v2.bak");
        assert_eq!(read_user_version(&bak_conn).expect("bak ver"), 1);
        let marker: String = bak_conn
            .query_row(
                "SELECT value_json FROM app_kv_state WHERE key = 'schema_marker'",
                [],
                |row| row.get(0),
            )
            .expect("read backup marker");
        assert_eq!(marker, "\"v1\"", "pre-v2.bak 必须完整保留升级前的 v1 数据");

        let _ = fs::remove_dir_all(&dir);
    }
}
