//! 极克制单一职责存储启动维护与清理协调器（`MaintenanceCoordinator`）。
//!
//! 设计约束：
//! - 物理隔离 L4 密钥库：本模块严禁持有或触碰任何 Keyring、社区 Token、AI API Key 或 `config_dir` 凭据文件；
//! - 仅操作 `data_dir`（`mm3a.db`、`blobs/`、历史 `.bak` 备份）与 `cache_dir`（`offline-builds/`、`ota-receipt-*.json`）；
//! - 启动 4 步管线严格幂等，坏库自动隔离归档后干净重建，不吞错且零 `unsafe` / 零 `unwrap()`。

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::blobs::BlobBackend;
use crate::error::{StorageError, StorageResult};
use crate::kv::KvNamespace;
use crate::migrations;
use crate::paths::{DB_FILE_NAME, StoragePaths};
use crate::{StorageEngine, now_unix_ms};

/// 记录上次成功完成维护的应用版本号的 KV 键名（存放在 `app_kv_state`，`migration` 命名空间）。
pub const MAINTENANCE_APP_VERSION_KV_KEY: &str = "maintenance.last_app_version";
/// 常规维护清理 `cache_dir` 临时文件的过期阈值（7 天，单位秒）。
pub const STALE_CACHE_MAX_AGE_SECS: u64 = 7 * 24 * 60 * 60;
/// `data_dir` 下最多保留的数据库历史备份数量（`.pre-v*.bak` / `.pre-import.bak`）。
pub const MAX_RETAINED_DB_BACKUPS: usize = 2;
/// 仅清理超过此年龄的残留 `.blob-tmp-*.part` 临时文件，避免误删同刻并发写入中的分片。
const STALE_TEMP_BLOB_AGE_SECS: u64 = 5 * 60;

/// 8 张业务表的轻量行数与分级目录物理占用摘要。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StorageStats {
    pub peq_profiles: u64,
    pub custom_target_curves: u64,
    pub room_measurements: u64,
    pub community_favorites_cache: u64,
    pub ai_conversations: u64,
    pub ai_messages: u64,
    pub app_kv_state: u64,
    pub asset_blobs: u64,
    pub db_bytes: u64,
    pub blobs_bytes: u64,
    pub cache_bytes: u64,
}

/// 单次启动或手动维护的结构化执行报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceReport {
    pub ran_at_ms: i64,
    pub previous_app_version: Option<String>,
    pub current_app_version: String,
    pub schema_version: u32,
    pub db_integrity_ok: bool,
    pub corrupt_db_recovered: bool,
    pub upgrade_hooks_ran: Vec<String>,
    pub orphaned_blobs_removed: usize,
    pub stale_cache_files_removed: usize,
    pub stale_backups_pruned: usize,
    pub bytes_freed: u64,
    pub wal_checkpointed: bool,
    pub storage_stats: StorageStats,
}

struct UpgradeHook {
    id: &'static str,
    run: fn(&StorageEngine) -> StorageResult<u64>,
}

/// 声明式幂等版本升级钩子表（仅在 `maintenance.last_app_version` 变化时顺序执行）。
const UPGRADE_HOOKS: &[UpgradeHook] = &[
    UpgradeHook {
        id: "cleanup_interrupted_blob_temp_files",
        run: hook_cleanup_interrupted_blob_temp_files,
    },
    UpgradeHook {
        id: "cleanup_offline_build_temp_files",
        run: hook_cleanup_offline_build_temp_files,
    },
];

/// 单一职责存储维护协调器（零状态、零 L4 密钥引用）。
#[derive(Debug, Default, Clone, Copy)]
pub struct MaintenanceCoordinator;

impl MaintenanceCoordinator {
    /// 启动入口：执行 4 步幂等管线（坏库检测隔离自愈 → 打开与 Schema 迁移 → 版本跃迁清理钩子 → 孤儿 Blob/过期缓存/备份裁剪与轻量 WAL 整理）。
    pub fn open_with_maintenance(
        paths: StoragePaths,
        current_app_version: &str,
    ) -> StorageResult<(StorageEngine, MaintenanceReport)> {
        paths.ensure_dirs()?;
        let db_path = paths.db_path();

        let (conn, corrupt_db_recovered) = open_and_recover_if_corrupt(&db_path)?;
        let blobs = BlobBackend::disk(paths.blobs_dir());
        let engine = StorageEngine::from_parts(conn, Some(paths), blobs);

        let report = Self::execute_maintenance_pipeline(
            &engine,
            current_app_version,
            false,
            corrupt_db_recovered,
            true,
        )?;
        Ok((engine, report))
    }

    /// 手动维护入口：在已打开的 [`StorageEngine`] 上执行完整性体检、版本钩子、孤儿 Blob/缓存/备份清理与 WAL 整理。
    ///
    /// 当 `aggressive_cache_cleanup = true` 时，会清空 `cache_dir/offline-builds/` 全部可重建离线构建缓存并执行 `PRAGMA wal_checkpoint(TRUNCATE)`。
    pub fn run_maintenance_now(
        engine: &StorageEngine,
        current_app_version: &str,
        aggressive_cache_cleanup: bool,
    ) -> StorageResult<MaintenanceReport> {
        Self::execute_maintenance_pipeline(
            engine,
            current_app_version,
            aggressive_cache_cleanup,
            false,
            false,
        )
    }

    /// 采集 8 张业务表的轻量行数与磁盘空间占用摘要。
    pub fn collect_storage_stats(engine: &StorageEngine) -> StorageResult<StorageStats> {
        let mut stats = engine.with_read_conn(query_table_row_counts)?;
        if let Some(paths) = engine.paths() {
            stats.db_bytes = compute_db_files_bytes(&paths.db_path());
            stats.blobs_bytes = sum_dir_file_bytes(&paths.blobs_dir(), false);
            stats.cache_bytes = sum_dir_file_bytes(&paths.cache_dir, true);
        } else {
            stats.blobs_bytes = engine.in_memory_blobs_bytes()?;
        }
        Ok(stats)
    }

    fn execute_maintenance_pipeline(
        engine: &StorageEngine,
        current_app_version: &str,
        aggressive_cache_cleanup: bool,
        corrupt_db_recovered: bool,
        already_checked_on_open: bool,
    ) -> StorageResult<MaintenanceReport> {
        let ran_at_ms = now_unix_ms();
        let normalized_version = normalize_app_version(current_app_version);

        let db_integrity_ok = if already_checked_on_open {
            true
        } else {
            match engine.quick_check() {
                Ok(()) => true,
                Err(StorageError::CorruptDatabase { .. }) => false,
                Err(err) => return Err(err),
            }
        };
        if !db_integrity_ok {
            let storage_stats = Self::collect_storage_stats(engine).unwrap_or_default();
            return Ok(MaintenanceReport {
                ran_at_ms,
                previous_app_version: None,
                current_app_version: normalized_version,
                schema_version: 0,
                db_integrity_ok: false,
                corrupt_db_recovered,
                upgrade_hooks_ran: Vec::new(),
                orphaned_blobs_removed: 0,
                stale_cache_files_removed: 0,
                stale_backups_pruned: 0,
                bytes_freed: 0,
                wal_checkpointed: false,
                storage_stats,
            });
        }
        let schema_version = engine.schema_version()?;

        let (previous_app_version, upgrade_hooks_ran, hook_bytes_freed) =
            run_version_upgrade_hooks(engine, &normalized_version, ran_at_ms)?;

        let mut bytes_freed = hook_bytes_freed;
        let (orphaned_blobs_removed, orphan_bytes) = cleanup_orphaned_blobs(engine)?;
        bytes_freed = bytes_freed.saturating_add(orphan_bytes);

        let (stale_cache_files_removed, cache_bytes_freed) =
            cleanup_stale_cache_files(engine.paths(), aggressive_cache_cleanup)?;
        bytes_freed = bytes_freed.saturating_add(cache_bytes_freed);

        let (stale_backups_pruned, backup_bytes_freed) =
            prune_stale_db_backups(engine.paths(), MAX_RETAINED_DB_BACKUPS)?;
        bytes_freed = bytes_freed.saturating_add(backup_bytes_freed);

        let (wal_checkpointed, wal_bytes_freed) =
            run_wal_checkpoint_and_optimize(engine, aggressive_cache_cleanup)?;
        bytes_freed = bytes_freed.saturating_add(wal_bytes_freed);

        let storage_stats = Self::collect_storage_stats(engine)?;

        Ok(MaintenanceReport {
            ran_at_ms,
            previous_app_version,
            current_app_version: normalized_version,
            schema_version,
            db_integrity_ok,
            corrupt_db_recovered,
            upgrade_hooks_ran,
            orphaned_blobs_removed,
            stale_cache_files_removed,
            stale_backups_pruned,
            bytes_freed,
            wal_checkpointed,
            storage_stats,
        })
    }
}

fn normalize_app_version(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "0.0.0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// 尝试打开并迁移磁盘库；仅当明确检出 `CorruptDatabase` 时原子隔离为 `mm3a.db.corrupt-<ts>` 后重建。
///
/// 发现更高 Schema 版本（`UnsupportedSchemaVersion`）时严格 Fail-Closed 向上返回，绝不误判为坏库。
fn open_and_recover_if_corrupt(db_path: &Path) -> StorageResult<(Connection, bool)> {
    match migrations::open_disk_and_migrate(db_path) {
        Ok((conn, _)) => Ok((conn, false)),
        // 不在无锁路径检查 db_path.exists()：对端进程可能正处于 rename 旧坏库到重建新库的窗口期，
        // 必须先获取跨进程恢复锁再重检，确保等待对端重建完成后无缝复用健康库。
        Err(StorageError::CorruptDatabase { .. }) => {
            let _recovery_lock = migrations::acquire_db_dir_lock(db_path, ".mm3a-recovery.lock")?;
            match migrations::open_disk_and_migrate(db_path) {
                Ok((conn, _)) => Ok((conn, false)),
                Err(StorageError::CorruptDatabase { .. }) if db_path.exists() => {
                    quarantine_corrupt_database_files(db_path)?;
                    let (fresh_conn, _) = migrations::open_disk_and_migrate(db_path)?;
                    Ok((fresh_conn, true))
                }
                Err(err) => Err(err),
            }
        }
        Err(err) => Err(err),
    }
}

fn quarantine_corrupt_database_files(db_path: &Path) -> StorageResult<PathBuf> {
    let parent = db_path.parent().ok_or_else(|| StorageError::UnsafePath {
        reason: format!("无法解析数据库父目录：{}", db_path.display()),
    })?;
    let base_ts = now_unix_ms();
    let mut quarantine_path = parent.join(format!("{DB_FILE_NAME}.corrupt-{base_ts}"));
    let mut suffix = 1_u32;
    while quarantine_path.exists() {
        quarantine_path = parent.join(format!("{DB_FILE_NAME}.corrupt-{base_ts}-{suffix}"));
        suffix = suffix.saturating_add(1);
    }

    fs::rename(db_path, &quarantine_path)
        .map_err(|err| StorageError::io("quarantine corrupt sqlite database", err))?;

    // 同步隔离同源 -wal / -shm / -journal 伴生文件，防止新建空库误重放损坏日志。
    for sidecar in ["-wal", "-shm", "-journal"] {
        let src = sidecar_path(db_path, sidecar);
        if src.exists() {
            let dst = sidecar_path(&quarantine_path, sidecar);
            if let Err(err) = fs::rename(&src, &dst)
                && err.kind() != ErrorKind::NotFound
                && let Err(rm_err) = fs::remove_file(&src)
                && rm_err.kind() != ErrorKind::NotFound
            {
                return Err(StorageError::io("remove corrupt sqlite sidecar", rm_err));
            }
        }
    }

    Ok(quarantine_path)
}

fn run_version_upgrade_hooks(
    engine: &StorageEngine,
    current_app_version: &str,
    ran_at_ms: i64,
) -> StorageResult<(Option<String>, Vec<String>, u64)> {
    let previous = engine
        .get_kv(MAINTENANCE_APP_VERSION_KV_KEY)?
        .and_then(|entry| entry.value.as_str().map(str::to_owned));

    if previous.as_deref() == Some(current_app_version) {
        return Ok((previous, Vec::new(), 0));
    }

    let mut hooks_ran = Vec::with_capacity(UPGRADE_HOOKS.len());
    let mut freed = 0_u64;

    for hook in UPGRADE_HOOKS {
        let hook_freed = (hook.run)(engine)?;
        freed = freed.saturating_add(hook_freed);
        hooks_ran.push(hook.id.to_owned());
    }

    engine.set_kv(
        MAINTENANCE_APP_VERSION_KV_KEY,
        KvNamespace::Migration,
        &Value::String(current_app_version.to_owned()),
        ran_at_ms,
    )?;

    Ok((previous, hooks_ran, freed))
}

fn hook_cleanup_interrupted_blob_temp_files(engine: &StorageEngine) -> StorageResult<u64> {
    let Some(paths) = engine.paths() else {
        return Ok(0);
    };
    let blobs_dir = paths.blobs_dir();
    if !blobs_dir.is_dir() {
        return Ok(0);
    }

    let mut freed = 0_u64;
    for entry in fs::read_dir(&blobs_dir)
        .map_err(|err| StorageError::io("scan blobs_dir for temp parts", err))?
    {
        let entry = entry.map_err(|err| StorageError::io("read blobs_dir entry", err))?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !is_blob_temp_part_name(name) {
            continue;
        }
        let path = entry.path();
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
            && is_older_than(&meta, Duration::from_secs(STALE_TEMP_BLOB_AGE_SECS))
            && remove_file_ignoring_not_found(&path)?
        {
            freed = freed.saturating_add(meta.len());
        }
    }

    Ok(freed)
}

fn firmware_temp_scan_dirs(paths: &StoragePaths) -> [PathBuf; 3] {
    [
        paths.offline_builds_dir(),
        paths.data_dir.join("firmware").join("official"),
        paths.data_dir.join("firmware").join("patched"),
    ]
}

fn is_temp_artifact_name(name: &str) -> bool {
    name.contains(".tmp.") || has_extension_ci(name, "tmp") || has_extension_ci(name, "part")
}

fn cleanup_stale_temp_artifacts_in_dir(
    dir: &Path,
    max_age: Duration,
) -> StorageResult<(usize, u64)> {
    if !dir.is_dir() {
        return Ok((0, 0));
    }
    let mut removed = 0_usize;
    let mut freed = 0_u64;
    for entry in
        fs::read_dir(dir).map_err(|err| StorageError::io("scan dir for temp files", err))?
    {
        let entry = entry.map_err(|err| StorageError::io("read dir temp entry", err))?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !is_temp_artifact_name(name) {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
            && is_older_than(&meta, max_age)
            && remove_file_ignoring_not_found(&entry.path())?
        {
            removed = removed.saturating_add(1);
            freed = freed.saturating_add(meta.len());
        }
    }
    Ok((removed, freed))
}

fn hook_cleanup_offline_build_temp_files(engine: &StorageEngine) -> StorageResult<u64> {
    let Some(paths) = engine.paths() else {
        return Ok(0);
    };
    let max_age = Duration::from_secs(STALE_TEMP_BLOB_AGE_SECS);
    let mut freed = 0_u64;
    for dir in firmware_temp_scan_dirs(paths) {
        let (_, dir_freed) = cleanup_stale_temp_artifacts_in_dir(&dir, max_age)?;
        freed = freed.saturating_add(dir_freed);
    }
    Ok(freed)
}

/// 在 `BEGIN IMMEDIATE` 排他写事务内扫描 `data_dir/blobs/` 并清理孤儿文件，消除与 `put_blob`/`delete_blob` 的竞态。
fn cleanup_orphaned_blobs(engine: &StorageEngine) -> StorageResult<(usize, u64)> {
    let Some(paths) = engine.paths() else {
        return Ok((0, 0));
    };
    let blobs_dir = paths.blobs_dir();
    if !blobs_dir.is_dir() {
        return Ok((0, 0));
    }

    engine.with_write_tx(|tx| {
        let referenced = query_referenced_blob_rel_paths(tx)?;
        let mut removed = 0_usize;
        let mut freed = 0_u64;

        for entry in fs::read_dir(&blobs_dir)
            .map_err(|err| StorageError::io("scan blobs_dir for orphans", err))?
        {
            let entry = entry.map_err(|err| StorageError::io("read blobs_dir entry", err))?;
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(err) if err.kind() == ErrorKind::NotFound => continue,
                Err(err) => return Err(StorageError::io("stat blobs_dir entry", err)),
            };
            if !meta.is_file() {
                continue;
            }

            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if referenced.contains(name) {
                continue;
            }
            // 避免误删同刻并发写入中的临时分片文件。
            if is_blob_temp_part_name(name)
                && !is_older_than(&meta, Duration::from_secs(STALE_TEMP_BLOB_AGE_SECS))
            {
                continue;
            }

            if remove_file_ignoring_not_found(&entry.path())? {
                removed = removed.saturating_add(1);
                freed = freed.saturating_add(meta.len());
            }
        }

        Ok((removed, freed))
    })
}

/// 清理 `cache_dir/offline-builds/` 与 `cache_dir/ota-receipt-*.json` 过期临时缓存。
fn cleanup_stale_cache_files(
    paths: Option<&StoragePaths>,
    aggressive: bool,
) -> StorageResult<(usize, u64)> {
    let Some(paths) = paths else {
        return Ok((0, 0));
    };

    let max_age = Duration::from_secs(STALE_CACHE_MAX_AGE_SECS);
    let temp_max_age = Duration::from_secs(STALE_TEMP_BLOB_AGE_SECS);
    let mut removed = 0_usize;
    let mut freed = 0_u64;

    let offline_dir = paths.offline_builds_dir();
    if offline_dir.is_dir() {
        let (temp_count, temp_bytes) =
            cleanup_stale_temp_artifacts_in_dir(&offline_dir, temp_max_age)?;
        removed = removed.saturating_add(temp_count);
        freed = freed.saturating_add(temp_bytes);
        let (count, bytes) = cleanup_directory_files(&offline_dir, aggressive, max_age, false)?;
        removed = removed.saturating_add(count);
        freed = freed.saturating_add(bytes);
    }

    // 仅回收 data_dir/firmware/{official,patched} 下的过期崩溃临时文件，绝不删正式校验通过的 .fot 基线或补丁。
    for fw_subdir in [
        paths.data_dir.join("firmware").join("official"),
        paths.data_dir.join("firmware").join("patched"),
    ] {
        let (temp_count, temp_bytes) =
            cleanup_stale_temp_artifacts_in_dir(&fw_subdir, temp_max_age)?;
        removed = removed.saturating_add(temp_count);
        freed = freed.saturating_add(temp_bytes);
    }

    if paths.cache_dir.is_dir() {
        for entry in
            fs::read_dir(&paths.cache_dir).map_err(|err| StorageError::io("scan cache_dir", err))?
        {
            let entry = entry.map_err(|err| StorageError::io("read cache_dir entry", err))?;
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if !is_ota_receipt_file_name(name) {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(err) if err.kind() == ErrorKind::NotFound => continue,
                Err(err) => return Err(StorageError::io("stat ota receipt", err)),
            };
            if !meta.is_file() {
                continue;
            }
            if (aggressive || is_older_than(&meta, max_age))
                && remove_file_ignoring_not_found(&entry.path())?
            {
                removed = removed.saturating_add(1);
                freed = freed.saturating_add(meta.len());
            }
        }
    }

    Ok((removed, freed))
}

fn cleanup_directory_files(
    dir: &Path,
    aggressive: bool,
    max_age: Duration,
    remove_if_empty: bool,
) -> StorageResult<(usize, u64)> {
    let mut removed = 0_usize;
    let mut freed = 0_u64;

    for entry in fs::read_dir(dir).map_err(|err| StorageError::io("scan cache subdir", err))? {
        let entry = entry.map_err(|err| StorageError::io("read cache subdir entry", err))?;
        let path = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => return Err(StorageError::io("stat cache entry", err)),
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            let (sub_count, sub_bytes) = cleanup_directory_files(&path, aggressive, max_age, true)?;
            removed = removed.saturating_add(sub_count);
            freed = freed.saturating_add(sub_bytes);
            continue;
        }
        if meta.is_file()
            && (aggressive || is_older_than(&meta, max_age))
            && remove_file_ignoring_not_found(&path)?
        {
            removed = removed.saturating_add(1);
            freed = freed.saturating_add(meta.len());
        }
    }

    if remove_if_empty {
        let _ = fs::remove_dir(dir);
    }

    Ok((removed, freed))
}

/// 裁剪 `data_dir` 下过期的 `mm3a.db.pre-v*.bak` 与 `.pre-import.bak` 备份，仅保留最新 `keep` 份。
fn prune_stale_db_backups(
    paths: Option<&StoragePaths>,
    keep: usize,
) -> StorageResult<(usize, u64)> {
    let Some(paths) = paths else {
        return Ok((0, 0));
    };
    if !paths.data_dir.is_dir() {
        return Ok((0, 0));
    }

    let mut backups: Vec<(SystemTime, String, PathBuf, u64)> = Vec::new();
    for entry in fs::read_dir(&paths.data_dir)
        .map_err(|err| StorageError::io("scan data_dir for backups", err))?
    {
        let entry = entry.map_err(|err| StorageError::io("read data_dir entry", err))?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !is_prunable_db_backup_name(name) {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => return Err(StorageError::io("stat db backup", err)),
        };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        backups.push((modified, name.to_owned(), entry.path(), meta.len()));
    }

    if backups.len() <= keep {
        return Ok((0, 0));
    }

    // 最新的排在前面，保留前 `keep` 份，其余按旧到新清理。
    backups.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let mut pruned = 0_usize;
    let mut freed = 0_u64;
    for (_, _, path, size) in backups.into_iter().skip(keep) {
        if remove_file_ignoring_not_found(&path)? {
            pruned = pruned.saturating_add(1);
            freed = freed.saturating_add(size);
        }
    }

    Ok((pruned, freed))
}

fn run_wal_checkpoint_and_optimize(
    engine: &StorageEngine,
    truncate: bool,
) -> StorageResult<(bool, u64)> {
    let wal_path = engine
        .paths()
        .map(|paths| sidecar_path(&paths.db_path(), "-wal"));
    let wal_before = wal_path
        .as_deref()
        .and_then(|path| fs::metadata(path).ok())
        .map_or(0, |meta| meta.len());

    let checkpoint_sql = if truncate {
        "PRAGMA wal_checkpoint(TRUNCATE)"
    } else {
        "PRAGMA wal_checkpoint(PASSIVE)"
    };

    let checkpointed = engine.with_read_conn(|conn| {
        let (busy, log_frames, _checkpointed_frames): (i64, i64, i64) = conn
            .query_row(checkpoint_sql, [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(|err| StorageError::from_sqlite("pragma wal_checkpoint", err))?;

        conn.execute_batch("PRAGMA optimize;")
            .map_err(|err| StorageError::from_sqlite("pragma optimize", err))?;

        Ok(busy == 0 && log_frames >= 0)
    })?;

    let wal_after = wal_path
        .as_deref()
        .and_then(|path| fs::metadata(path).ok())
        .map_or(0, |meta| meta.len());
    let wal_freed = wal_before.saturating_sub(wal_after);

    Ok((checkpointed, wal_freed))
}

fn query_referenced_blob_rel_paths(conn: &Connection) -> StorageResult<HashSet<String>> {
    let mut stmt = conn
        .prepare("SELECT DISTINCT rel_path FROM asset_blobs")
        .map_err(|err| StorageError::from_sqlite("prepare query asset_blobs rel_paths", err))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|err| StorageError::from_sqlite("query asset_blobs rel_paths", err))?;
    let mut set = HashSet::new();
    for row in rows {
        set.insert(row.map_err(|err| StorageError::from_sqlite("read blob rel_path", err))?);
    }
    Ok(set)
}

fn query_table_row_counts(conn: &Connection) -> StorageResult<StorageStats> {
    Ok(StorageStats {
        peq_profiles: count_table(conn, "SELECT COUNT(*) FROM peq_profiles")?,
        custom_target_curves: count_table(conn, "SELECT COUNT(*) FROM custom_target_curves")?,
        room_measurements: count_table(conn, "SELECT COUNT(*) FROM room_measurements")?,
        community_favorites_cache: count_table(
            conn,
            "SELECT COUNT(*) FROM community_favorites_cache",
        )?,
        ai_conversations: count_table(conn, "SELECT COUNT(*) FROM ai_conversations")?,
        ai_messages: count_table(conn, "SELECT COUNT(*) FROM ai_messages")?,
        app_kv_state: count_table(conn, "SELECT COUNT(*) FROM app_kv_state")?,
        asset_blobs: count_table(conn, "SELECT COUNT(*) FROM asset_blobs")?,
        db_bytes: 0,
        blobs_bytes: 0,
        cache_bytes: 0,
    })
}

fn count_table(conn: &Connection, sql: &'static str) -> StorageResult<u64> {
    let raw: i64 = conn
        .query_row(sql, [], |row| row.get(0))
        .map_err(|err| StorageError::from_sqlite("count storage table rows", err))?;
    Ok(u64::try_from(raw).unwrap_or(0))
}

fn sidecar_path(base: &Path, suffix: &str) -> PathBuf {
    let mut os = base.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn compute_db_files_bytes(db_path: &Path) -> u64 {
    let mut total = fs::metadata(db_path).ok().map_or(0, |meta| meta.len());
    for sidecar in ["-wal", "-shm", "-journal"] {
        let path = sidecar_path(db_path, sidecar);
        if let Ok(meta) = fs::metadata(&path) {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn sum_dir_file_bytes(dir: &Path, recursive: bool) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if recursive && meta.is_dir() {
            total = total.saturating_add(sum_dir_file_bytes(&path, true));
        }
    }
    total
}

fn has_extension_ci(name: &str, expected: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

fn is_blob_temp_part_name(name: &str) -> bool {
    name.starts_with(".blob-tmp-") && has_extension_ci(name, "part")
}

fn is_ota_receipt_file_name(name: &str) -> bool {
    name.starts_with("ota-receipt-") && has_extension_ci(name, "json")
}

fn is_prunable_db_backup_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(&format!("{DB_FILE_NAME}.")) else {
        return false;
    };
    if !has_extension_ci(rest, "bak") {
        return false;
    }
    rest.starts_with("pre-v") || rest == "pre-import.bak" || rest.ends_with(".pre-import.bak")
}

fn is_older_than(meta: &fs::Metadata, max_age: Duration) -> bool {
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .is_ok_and(|age| age > max_age)
}

fn remove_file_ignoring_not_found(path: &Path) -> StorageResult<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(StorageError::io("remove stale storage file", err)),
    }
}

#[cfg(test)]
#[path = "maintenance_tests.rs"]
mod w115b_tests;
