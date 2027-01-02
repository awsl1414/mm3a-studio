//! MM3A 跨 5 端与多进程四层分级存储引擎核心 Crate。
//!
//! 统一提供：
//! - 跨 5 端（macOS / Windows / Linux / iOS / Android）与多进程共享路径解析（[`StoragePaths`]）；
//! - SQLite `WAL` + `STRICT` 8 表业务数据库与 `PRAGMA user_version` Fail-Closed 顺序迁移；
//! - `data_dir/blobs/` 独立二进制资产目录（Magic Bytes 校验、安全 SVG 过滤、SHA-256 寻址与引用计数 GC）；
//! - AI 对话历史防明文密钥泄漏护栏；
//! - 物理隔离 L4 密钥的脱敏整库导出与幂等导入（[`StorageExportBundleV1`]）。
//!
//! # 异步执行边界
//!
//! 本 crate 刻意保持纯同步实现（不引入异步运行时依赖），内部 `SQLITE_BUSY` 退避重试使用
//! `std::thread::sleep`。在 `Tokio` / `Tauri` 等异步上下文中调用 [`StorageEngine`] 方法时，
//! 必须通过 `tokio::task::spawn_blocking` 移交至阻塞线程池，严禁直接阻塞 async worker 线程。

pub mod ai_history;
pub mod blobs;
pub mod community_cache;
pub mod curves;
pub mod error;
pub mod export;
pub mod kv;
pub mod maintenance;
pub mod migrations;
pub mod paths;
pub mod peq;
mod svg_guard;

use std::path::Path;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde_json::Value;

pub use ai_history::{
    AiConversation, AiMessage, AiMessageRole, AiMessageSource, AiScene,
    MAX_AI_CONVERSATION_TITLE_CHARS, assert_no_secret_leak, detect_secret_leak,
    validate_ai_conversation, validate_ai_message,
};
pub use blobs::{
    AssetBlobMeta, BlobPurpose, MAX_ASSET_BLOB_BYTES, SniffedAssetType, compute_sha256_hex,
    encode_base64_standard, format_blob_data_url, sniff_and_validate_asset, validate_blob_rel_path,
};
pub use community_cache::{
    CachedCommunityRegion, CommunityFavoriteCacheEntry, validate_community_favorite,
};
pub use curves::{
    CustomTargetCurve, MAX_CURVE_NAME_CHARS, MIN_CURVE_POINTS, MeasurementChannelMode,
    RoomMeasurement, StoredFrPoint, validate_custom_target_curve, validate_fr_points,
    validate_room_measurement,
};
pub use error::{StorageError, StorageErrorCode, StorageResult};
pub use export::{
    EXPORT_BUNDLE_SCHEMA_VERSION, ExportedAiConversation, ExportedKvEntry, ImportMode,
    ImportReport, StorageExportBundleV1, format_unix_secs_iso8601, is_sensitive_key_name,
    sanitize_json_value, validate_export_bundle,
};
pub use kv::{KvEntry, KvNamespace, MAX_KV_KEY_CHARS, validate_kv_key};
pub use maintenance::{
    MAINTENANCE_APP_VERSION_KV_KEY, MAX_RETAINED_DB_BACKUPS, MaintenanceCoordinator,
    MaintenanceReport, STALE_CACHE_MAX_AGE_SECS, StorageStats,
};
pub use migrations::{
    DEFAULT_BUSY_TIMEOUT_MS, DEFAULT_CACHE_SIZE_KIB, LATEST_SCHEMA_VERSION, MAX_MIGRATION_BACKUPS,
    MigrationReport, PragmaDiagnostics, backup_database_to, read_pragma_diagnostics,
    read_user_version, run_quick_check,
};
pub use paths::{
    APP_BUNDLE_ID, BLOBS_DIR_NAME, DB_FILE_NAME, ENV_CACHE_DIR, ENV_CONFIG_DIR, ENV_DATA_DIR,
    OFFLINE_BUILDS_DIR_NAME, PREFERENCES_FILE_NAME, StoragePaths, TargetPlatform, XDG_APP_NAME,
};
pub use peq::{
    MAX_PEQ_BAND_COUNT, MAX_PEQ_PROFILE_NAME_CHARS, MIN_PEQ_BAND_COUNT, PeqProfile, PeqProfileKind,
    PeqSourceKind, StoredPeqBand, validate_peq_profile, validate_pre_gain_db,
    validate_stored_peq_bands,
};

use blobs::BlobBackend;

/// `SQLITE_BUSY` 有界退避重试间隔序列（最多重试 3 次：20 ms / 50 ms / 120 ms）。
///
/// 设计约束：仅作为 `PRAGMA busy_timeout` 之外的二次有界退避保护（例如写事务升级争用）。
/// 此处的 `std::thread::sleep` 必须运行在同步线程或 `spawn_blocking` 阻塞线程池内，
/// 不得在异步执行器工作线程上直接调用。
const BUSY_RETRY_BACKOFF_MS: [u64; 3] = [20, 50, 120];

/// 获取当前系统 Unix 毫秒时间戳（无 `unwrap`）。
pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|dur| i64::try_from(dur.as_millis()).ok())
        .unwrap_or(0)
}

/// 获取当前系统 Unix 秒级时间戳（无 `unwrap`）。
pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|dur| i64::try_from(dur.as_secs()).ok())
        .unwrap_or(0)
}

/// 多进程与跨窗共享的分级存储引擎主门面（`Send + Sync`，可由 `Arc<StorageEngine>` 跨窗共享）。
#[derive(Debug)]
pub struct StorageEngine {
    conn: Mutex<Connection>,
    paths: Option<StoragePaths>,
    blobs: BlobBackend,
}

impl StorageEngine {
    /// 打开磁盘分级存储引擎，自动创建各级目录、初始化 WAL/PRAGMA、执行顺序迁移与一致性体检。
    pub fn open(paths: StoragePaths) -> StorageResult<Self> {
        paths.ensure_dirs()?;
        let db_path = paths.db_path();
        let (conn, _) = migrations::open_disk_and_migrate(&db_path)?;

        let blobs = BlobBackend::disk(paths.blobs_dir());
        Ok(Self {
            conn: Mutex::new(conn),
            paths: Some(paths),
            blobs,
        })
    }

    /// 启动阶段打开磁盘分级存储引擎并执行 4 步幂等维护管线（坏库自愈、迁移、版本钩子、孤儿与缓存整理）。
    pub fn open_with_maintenance(
        paths: StoragePaths,
        current_app_version: &str,
    ) -> StorageResult<(Self, MaintenanceReport)> {
        MaintenanceCoordinator::open_with_maintenance(paths, current_app_version)
    }

    /// 在已打开的存储引擎上立即执行维护与清理整理。
    ///
    /// 当 `aggressive_cache_cleanup = true` 时，会一并清空 `cache_dir/offline-builds/` 全部可重建缓存并执行 `PRAGMA wal_checkpoint(TRUNCATE)`。
    pub fn run_maintenance_now(
        &self,
        current_app_version: &str,
        aggressive_cache_cleanup: bool,
    ) -> StorageResult<MaintenanceReport> {
        MaintenanceCoordinator::run_maintenance_now(
            self,
            current_app_version,
            aggressive_cache_cleanup,
        )
    }

    /// 采集 8 张业务表的轻量行数与磁盘占用摘要。
    pub fn collect_storage_stats(&self) -> StorageResult<StorageStats> {
        MaintenanceCoordinator::collect_storage_stats(self)
    }

    pub(crate) fn from_parts(
        conn: Connection,
        paths: Option<StoragePaths>,
        blobs: BlobBackend,
    ) -> Self {
        Self {
            conn: Mutex::new(conn),
            paths,
            blobs,
        }
    }

    pub(crate) fn in_memory_blobs_bytes(&self) -> StorageResult<u64> {
        self.blobs.in_memory_total_bytes()
    }

    /// 打开纯内存分级存储引擎（含内存 Blob 后端，适用于无盘单测与沙盒验证）。
    pub fn open_in_memory() -> StorageResult<Self> {
        let mut conn = Connection::open_in_memory()
            .map_err(|err| StorageError::from_sqlite("open in-memory sqlite database", err))?;
        migrations::open_and_migrate(&mut conn, None)?;
        Ok(Self {
            conn: Mutex::new(conn),
            paths: None,
            blobs: BlobBackend::memory(),
        })
    }

    /// 返回磁盘模式关联的 [`StoragePaths`]（内存模式返回 `None`）。
    pub const fn paths(&self) -> Option<&StoragePaths> {
        self.paths.as_ref()
    }

    /// 返回当前数据库 `PRAGMA user_version`。
    pub fn schema_version(&self) -> StorageResult<u32> {
        self.with_read_conn(migrations::read_user_version)
    }

    /// 读取当前 SQLite 连接的 PRAGMA 诊断信息。
    pub fn pragma_diagnostics(&self) -> StorageResult<PragmaDiagnostics> {
        self.with_read_conn(migrations::read_pragma_diagnostics)
    }

    /// 执行一次 `PRAGMA quick_check(1)` 一致性体检。
    pub fn quick_check(&self) -> StorageResult<()> {
        self.with_read_conn(migrations::run_quick_check)
    }

    /// 使用 SQLite 在线备份 API 将主库一致备份至指定文件路径。
    pub fn backup_to(&self, dest_path: &Path) -> StorageResult<()> {
        self.with_read_conn(|conn| migrations::backup_database_to(conn, dest_path))
    }

    // -------------------------------------------------------------------------
    // PEQ Profiles (peq_profiles)
    // -------------------------------------------------------------------------

    pub fn list_peq_profiles(
        &self,
        kind: Option<PeqProfileKind>,
    ) -> StorageResult<Vec<PeqProfile>> {
        self.with_read_conn(|conn| peq::list_profiles(conn, kind))
    }

    pub fn list_pinned_console_peq_profiles(&self) -> StorageResult<Vec<PeqProfile>> {
        self.with_read_conn(peq::list_pinned_console_profiles)
    }

    pub fn get_peq_profile(&self, id: &str) -> StorageResult<Option<PeqProfile>> {
        self.with_read_conn(|conn| peq::get_profile(conn, id))
    }

    pub fn upsert_peq_profile(&self, profile: &PeqProfile) -> StorageResult<()> {
        peq::validate_peq_profile(profile)?;
        self.with_write_tx(|tx| peq::upsert_profile_tx(tx, profile))
    }

    pub fn delete_peq_profile(&self, id: &str) -> StorageResult<bool> {
        self.with_write_tx(|tx| peq::delete_profile_tx(tx, id))
    }

    pub fn reorder_peq_profiles(
        &self,
        ordered_ids: &[String],
        updated_at: i64,
    ) -> StorageResult<()> {
        self.with_write_tx(|tx| peq::reorder_profiles_tx(tx, ordered_ids, updated_at))
    }

    // -------------------------------------------------------------------------
    // Custom Target Curves (custom_target_curves) & Room Measurements (room_measurements)
    // -------------------------------------------------------------------------

    pub fn list_custom_target_curves(&self) -> StorageResult<Vec<CustomTargetCurve>> {
        self.with_read_conn(curves::list_custom_target_curves)
    }

    pub fn get_custom_target_curve(&self, id: &str) -> StorageResult<Option<CustomTargetCurve>> {
        self.with_read_conn(|conn| curves::get_custom_target_curve(conn, id))
    }

    pub fn upsert_custom_target_curve(&self, curve: &CustomTargetCurve) -> StorageResult<()> {
        curves::validate_custom_target_curve(curve)?;
        self.with_write_tx(|tx| curves::upsert_custom_target_curve_tx(tx, curve))
    }

    pub fn delete_custom_target_curve(&self, id: &str) -> StorageResult<bool> {
        self.with_write_tx(|tx| curves::delete_custom_target_curve_tx(tx, id))
    }

    pub fn list_room_measurements(&self) -> StorageResult<Vec<RoomMeasurement>> {
        self.with_read_conn(curves::list_room_measurements)
    }

    pub fn get_room_measurement(&self, id: &str) -> StorageResult<Option<RoomMeasurement>> {
        self.with_read_conn(|conn| curves::get_room_measurement(conn, id))
    }

    pub fn upsert_room_measurement(&self, measurement: &RoomMeasurement) -> StorageResult<()> {
        curves::validate_room_measurement(measurement)?;
        self.with_write_tx(|tx| curves::upsert_room_measurement_tx(tx, measurement))
    }

    pub fn delete_room_measurement(&self, id: &str) -> StorageResult<bool> {
        self.with_write_tx(|tx| curves::delete_room_measurement_tx(tx, id))
    }

    // -------------------------------------------------------------------------
    // Community Favorites Cache (community_favorites_cache)
    // -------------------------------------------------------------------------

    pub fn list_community_favorites(
        &self,
        region: Option<CachedCommunityRegion>,
    ) -> StorageResult<Vec<CommunityFavoriteCacheEntry>> {
        self.with_read_conn(|conn| community_cache::list_favorites(conn, region))
    }

    pub fn get_community_favorite(
        &self,
        preset_id: &str,
    ) -> StorageResult<Option<CommunityFavoriteCacheEntry>> {
        self.with_read_conn(|conn| community_cache::get_favorite(conn, preset_id))
    }

    pub fn upsert_community_favorite(
        &self,
        entry: &CommunityFavoriteCacheEntry,
    ) -> StorageResult<()> {
        community_cache::validate_community_favorite(entry)?;
        self.with_write_tx(|tx| community_cache::upsert_favorite_tx(tx, entry))
    }

    pub fn sync_community_favorites(
        &self,
        entries: &[CommunityFavoriteCacheEntry],
        replace_region: Option<CachedCommunityRegion>,
    ) -> StorageResult<()> {
        for entry in entries {
            community_cache::validate_community_favorite(entry)?;
        }
        self.with_write_tx(|tx| community_cache::sync_favorites_tx(tx, entries, replace_region))
    }

    pub fn reorder_community_favorites(&self, ordered_preset_ids: &[String]) -> StorageResult<()> {
        self.with_write_tx(|tx| community_cache::reorder_favorites_tx(tx, ordered_preset_ids))
    }

    pub fn delete_community_favorite(&self, preset_id: &str) -> StorageResult<bool> {
        self.with_write_tx(|tx| community_cache::delete_favorite_tx(tx, preset_id))
    }

    // -------------------------------------------------------------------------
    // AI Conversations & Messages (ai_conversations, ai_messages)
    // -------------------------------------------------------------------------

    pub fn list_ai_conversations(
        &self,
        scene: Option<AiScene>,
    ) -> StorageResult<Vec<AiConversation>> {
        self.with_read_conn(|conn| ai_history::list_conversations(conn, scene))
    }

    pub fn get_ai_conversation(&self, id: &str) -> StorageResult<Option<AiConversation>> {
        self.with_read_conn(|conn| ai_history::get_conversation(conn, id))
    }

    pub fn upsert_ai_conversation(&self, conv: &AiConversation) -> StorageResult<()> {
        ai_history::validate_ai_conversation(conv)?;
        self.with_write_tx(|tx| ai_history::upsert_conversation_tx(tx, conv))
    }

    pub fn delete_ai_conversation(&self, id: &str) -> StorageResult<bool> {
        self.with_write_tx(|tx| ai_history::delete_conversation_tx(tx, id))
    }

    pub fn list_ai_messages(&self, conversation_id: &str) -> StorageResult<Vec<AiMessage>> {
        self.with_read_conn(|conn| ai_history::list_messages(conn, conversation_id))
    }

    pub fn append_ai_message(&self, msg: &AiMessage) -> StorageResult<()> {
        ai_history::validate_ai_message(msg)?;
        self.with_write_tx(|tx| ai_history::append_message_tx(tx, msg))
    }

    // -------------------------------------------------------------------------
    // Key-Value State (app_kv_state)
    // -------------------------------------------------------------------------

    pub fn get_kv(&self, key: &str) -> StorageResult<Option<KvEntry>> {
        self.with_read_conn(|conn| kv::get_kv(conn, key))
    }

    pub fn get_kv_namespace(&self, namespace: KvNamespace) -> StorageResult<Vec<KvEntry>> {
        self.with_read_conn(|conn| kv::get_kv_namespace(conn, namespace))
    }

    pub fn list_all_kv(&self) -> StorageResult<Vec<KvEntry>> {
        self.with_read_conn(kv::list_all_kv)
    }

    pub fn set_kv(
        &self,
        key: &str,
        namespace: KvNamespace,
        value: &Value,
        updated_at: i64,
    ) -> StorageResult<()> {
        kv::validate_kv_key(key)?;
        self.with_write_tx(|tx| kv::set_kv_tx(tx, key, namespace, value, updated_at))
    }

    pub fn delete_kv(&self, key: &str) -> StorageResult<bool> {
        self.with_write_tx(|tx| kv::delete_kv_tx(tx, key))
    }

    pub fn delete_kv_namespace(&self, namespace: KvNamespace) -> StorageResult<usize> {
        self.with_write_tx(|tx| kv::delete_kv_namespace_tx(tx, namespace))
    }

    // -------------------------------------------------------------------------
    // Asset Blobs (asset_blobs + data_dir/blobs/)
    // -------------------------------------------------------------------------

    /// 校验、按 SHA-256 原子落盘并登记二进制资产，在 `BEGIN IMMEDIATE` 内串行完成写盘与孤儿清理。
    pub fn put_blob(
        &self,
        id: &str,
        purpose: BlobPurpose,
        bytes: &[u8],
        updated_at: i64,
    ) -> StorageResult<AssetBlobMeta> {
        if id.trim().is_empty() {
            return Err(StorageError::invalid_input("id", "二进制资产 ID 不能为空"));
        }
        let sniffed = blobs::sniff_and_validate_asset(bytes)?;
        let sha256 = blobs::compute_sha256_hex(bytes);
        let rel_path = format!("{sha256}.{}", sniffed.extension);

        let meta = AssetBlobMeta {
            id: id.to_owned(),
            purpose,
            mime_type: sniffed.mime_type.to_owned(),
            byte_size: bytes.len(),
            sha256,
            rel_path,
            updated_at,
        };

        // 两阶段提交后回收：Phase 1 仅写新文件并提交元数据，绝不在 tx.commit() 前删除旧物理文件，
        // 避免事务回滚或 I/O 异常导致已提交资产永久丢失。
        let (committed_meta, candidate_orphans) = self.with_write_tx(|tx| {
            self.blobs
                .write_if_missing(&meta.rel_path, bytes, &meta.sha256)?;
            let orphans = match blobs::upsert_blob_meta_tx(tx, &meta) {
                Ok(orphans) => orphans,
                Err(err) => {
                    let ref_count = blobs::count_blob_references_by_rel_path_tx(tx, &meta.rel_path)
                        .unwrap_or(1);
                    if ref_count == 0 {
                        let _ = self.blobs.remove_if_exists(&meta.rel_path);
                    }
                    return Err(err);
                }
            };
            Ok((meta.clone(), orphans))
        })?;
        self.reap_unreferenced_blobs(&candidate_orphans)?;
        Ok(committed_meta)
    }

    pub fn get_blob_meta(&self, id: &str) -> StorageResult<Option<AssetBlobMeta>> {
        self.with_read_conn(|conn| blobs::get_blob_meta(conn, id))
    }

    pub fn get_blob_meta_by_purpose(
        &self,
        purpose: BlobPurpose,
    ) -> StorageResult<Option<AssetBlobMeta>> {
        self.with_read_conn(|conn| blobs::get_blob_meta_by_purpose(conn, purpose))
    }

    pub fn list_blob_metas(
        &self,
        purpose: Option<BlobPurpose>,
    ) -> StorageResult<Vec<AssetBlobMeta>> {
        self.with_read_conn(|conn| blobs::list_blob_metas(conn, purpose))
    }

    /// 按资产 ID 读取原始字节，并核验磁盘内容 SHA-256 与索引一致。
    pub fn read_blob_bytes(&self, id: &str) -> StorageResult<(AssetBlobMeta, Vec<u8>)> {
        let meta = self
            .get_blob_meta(id)?
            .ok_or_else(|| StorageError::not_found("asset_blob", id))?;
        let bytes = self.read_and_verify_blob(&meta)?;
        Ok((meta, bytes))
    }

    /// 按用途读取最新资产原始字节（例如 `BlobPurpose::AssistantAvatar`）。
    pub fn read_blob_bytes_by_purpose(
        &self,
        purpose: BlobPurpose,
    ) -> StorageResult<Option<(AssetBlobMeta, Vec<u8>)>> {
        let Some(meta) = self.get_blob_meta_by_purpose(purpose)? else {
            return Ok(None);
        };
        let bytes = self.read_and_verify_blob(&meta)?;
        Ok(Some((meta, bytes)))
    }

    /// 按资产 ID 读取并格式化为前端 CSP 安全 `data:<mime>;base64,...` 字符串。
    pub fn read_blob_data_url(&self, id: &str) -> StorageResult<String> {
        let (meta, bytes) = self.read_blob_bytes(id)?;
        Ok(blobs::format_blob_data_url(&meta.mime_type, &bytes))
    }

    /// 按用途读取并格式化为前端 CSP 安全 `data:<mime>;base64,...` 字符串。
    pub fn read_blob_data_url_by_purpose(
        &self,
        purpose: BlobPurpose,
    ) -> StorageResult<Option<String>> {
        let Some((meta, bytes)) = self.read_blob_bytes_by_purpose(purpose)? else {
            return Ok(None);
        };
        Ok(Some(blobs::format_blob_data_url(&meta.mime_type, &bytes)))
    }

    /// 删除指定资产索引；仅在事务提交成功后二次复核引用计数归零再删除物理文件。
    pub fn delete_blob(&self, id: &str) -> StorageResult<bool> {
        let (deleted, orphans) = self.with_write_tx(|tx| blobs::delete_blob_meta_tx(tx, id))?;
        self.reap_unreferenced_blobs(&orphans)?;
        Ok(deleted)
    }

    /// 按用途删除资产索引；仅在事务提交成功后二次复核引用计数归零再删除物理文件。
    pub fn delete_blobs_by_purpose(&self, purpose: BlobPurpose) -> StorageResult<usize> {
        let (deleted, orphans) =
            self.with_write_tx(|tx| blobs::delete_blobs_by_purpose_tx(tx, purpose))?;
        self.reap_unreferenced_blobs(&orphans)?;
        Ok(deleted)
    }

    fn reap_unreferenced_blobs(&self, candidates: &[String]) -> StorageResult<()> {
        if candidates.is_empty() {
            return Ok(());
        }
        // 在独立 BEGIN IMMEDIATE 事务内复核引用计数，与并发同 SHA put_blob 严格串行化。
        self.with_write_tx(|tx| {
            for rel_path in candidates {
                if blobs::count_blob_references_by_rel_path_tx(tx, rel_path)? == 0 {
                    self.blobs.remove_if_exists(rel_path)?;
                }
            }
            Ok(())
        })
    }

    fn read_and_verify_blob(&self, meta: &AssetBlobMeta) -> StorageResult<Vec<u8>> {
        let bytes = self.blobs.read(&meta.rel_path)?;
        let actual_sha = blobs::compute_sha256_hex(&bytes);
        if actual_sha != meta.sha256 {
            return Err(StorageError::CorruptDatabase {
                detail: format!(
                    "资产 `{}` 物理文件校验失败：期望 SHA-256 `{}`，实际 `{actual_sha}`",
                    meta.rel_path, meta.sha256
                ),
            });
        }
        Ok(bytes)
    }

    // -------------------------------------------------------------------------
    // Redacted Export & Idempotent Import (StorageExportBundleV1)
    // -------------------------------------------------------------------------

    /// 导出脱敏整库备份结构（物理上不触碰任何 L4 密钥）。
    pub fn export_bundle(
        &self,
        app_version: &str,
        exported_at_iso: &str,
        preferences: Option<&Value>,
    ) -> StorageResult<StorageExportBundleV1> {
        self.with_read_conn(|conn| {
            export::build_export_bundle(conn, app_version, exported_at_iso, preferences)
        })
    }

    /// 使用当前 UTC 时间戳导出脱敏整库备份结构。
    pub fn export_bundle_now(
        &self,
        app_version: &str,
        preferences: Option<&Value>,
    ) -> StorageResult<StorageExportBundleV1> {
        let exported_at = export::format_unix_secs_iso8601(now_unix_secs());
        self.export_bundle(app_version, &exported_at, preferences)
    }

    /// 导出格式化后的脱敏整库备份 JSON 字符串。
    pub fn export_bundle_json(
        &self,
        app_version: &str,
        exported_at_iso: &str,
        preferences: Option<&Value>,
    ) -> StorageResult<String> {
        let bundle = self.export_bundle(app_version, exported_at_iso, preferences)?;
        serde_json::to_string_pretty(&bundle).map_err(|source| StorageError::Serialization {
            context: "serialize StorageExportBundleV1",
            source,
        })
    }

    /// 导入脱敏整库备份；导入前强制全量校验，`ReplaceAll` 模式会自动先备份磁盘库。
    pub fn import_bundle(
        &self,
        bundle: &StorageExportBundleV1,
        mode: ImportMode,
    ) -> StorageResult<ImportReport> {
        export::validate_export_bundle(bundle)?;

        let backup_path = if mode == ImportMode::ReplaceAll {
            if let Some(paths) = &self.paths {
                let target = paths.db_backup_path("pre-import.bak");
                self.backup_to(&target)?;
                Some(target.display().to_string())
            } else {
                None
            }
        } else {
            None
        };

        let mut report =
            self.with_write_tx(|tx| export::apply_import_bundle_tx(tx, bundle, mode))?;
        report.backup_path = backup_path;
        Ok(report)
    }

    /// 从 JSON 字符串反序列化并导入备份包。
    pub fn import_bundle_json(&self, json: &str, mode: ImportMode) -> StorageResult<ImportReport> {
        let bundle: StorageExportBundleV1 =
            serde_json::from_str(json).map_err(|source| StorageError::Serialization {
                context: "deserialize StorageExportBundleV1",
                source,
            })?;
        self.import_bundle(&bundle, mode)
    }

    // -------------------------------------------------------------------------
    // Transaction & Bounded SQLITE_BUSY Retry Primitives
    // -------------------------------------------------------------------------

    /// 在 `BEGIN IMMEDIATE` 写事务内执行闭包，遇 `SQLITE_BUSY` 最多退避重试 3 次。
    ///
    /// 调用约束：内部退避睡眠位于同步阻塞上下文，异步调用方必须经 `spawn_blocking` 调度。
    fn with_write_tx<T, F>(&self, mut op: F) -> StorageResult<T>
    where
        F: FnMut(&Transaction<'_>) -> StorageResult<T>,
    {
        retry_on_busy(|| {
            let mut conn = self.conn.lock().map_err(|_| StorageError::LockPoisoned {
                context: "acquire sqlite write connection",
            })?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|err| StorageError::from_sqlite("begin immediate transaction", err))?;
            let value = op(&tx)?;
            tx.commit()
                .map(|()| value)
                .map_err(|err| StorageError::from_sqlite("commit transaction", err))
        })
    }

    /// 在只读连接上执行闭包，遇 `SQLITE_BUSY` 最多退避重试 3 次。
    ///
    /// 调用约束：内部退避睡眠位于同步阻塞上下文，异步调用方必须经 `spawn_blocking` 调度。
    pub(crate) fn with_read_conn<T, F>(&self, mut op: F) -> StorageResult<T>
    where
        F: FnMut(&Connection) -> StorageResult<T>,
    {
        retry_on_busy(|| {
            let conn = self.conn.lock().map_err(|_| StorageError::LockPoisoned {
                context: "acquire sqlite read connection",
            })?;
            op(&conn)
        })
    }
}

/// 针对 `SQLITE_BUSY` 执行有界同步退避重试（20 ms / 50 ms / 120 ms）。
///
/// 之所以使用 `std::thread::sleep` 而非异步定时器：
/// 1. `mm3a-storage` 静态打包 `rusqlite` 且零异步运行时依赖，供桌面 / 移动 / CLI 多端统一复用；
/// 2. 每次重试前均已释放 `Mutex<Connection>` 锁，避免持锁睡眠扩大争用窗口；
/// 3. 异步宿主（如 Tauri `commands/storage.rs`、`ai.rs`、`automation_runtime.rs` 与 `dev_debug.rs`）
///    统一经 `tokio::task::spawn_blocking` 将本路径隔离在阻塞线程池内执行。
fn retry_on_busy<T, F>(mut op: F) -> StorageResult<T>
where
    F: FnMut() -> StorageResult<T>,
{
    let max_attempts = BUSY_RETRY_BACKOFF_MS.len() + 1;
    let max_attempts_u8 = u8::try_from(max_attempts).unwrap_or(u8::MAX);
    for attempt in 0..max_attempts {
        match op() {
            Ok(val) => return Ok(val),
            Err(StorageError::Busy { detail, .. }) => {
                if let Some(&delay_ms) = BUSY_RETRY_BACKOFF_MS.get(attempt) {
                    thread::sleep(Duration::from_millis(delay_ms));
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
        detail: "SQLITE_BUSY retry loop exhausted".to_owned(),
    })
}

#[cfg(test)]
mod busy_retry_tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use super::*;

    #[test]
    fn retry_on_busy_recovers_after_transient_contention_and_respects_attempt_cap() {
        let calls = AtomicUsize::new(0);
        let start = Instant::now();
        let value = retry_on_busy(|| {
            let idx = calls.fetch_add(1, Ordering::SeqCst);
            if idx < 2 {
                Err(StorageError::Busy {
                    attempts: 1,
                    detail: "simulated transient SQLITE_BUSY".to_owned(),
                })
            } else {
                Ok("recovered")
            }
        })
        .expect("前两次忙等重试后应成功恢复");
        assert_eq!(value, "recovered");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        // 前两次退避分别为 20 ms + 50 ms = 70 ms
        assert!(start.elapsed() >= Duration::from_millis(60));

        let exhausted_calls = AtomicUsize::new(0);
        let err = retry_on_busy::<(), _>(|| {
            exhausted_calls.fetch_add(1, Ordering::SeqCst);
            Err(StorageError::Busy {
                attempts: 1,
                detail: "persistent lock".to_owned(),
            })
        })
        .expect_err("持续 SQLITE_BUSY 必须在有限次重试后返回错误");
        assert_eq!(exhausted_calls.load(Ordering::SeqCst), 4);
        assert!(matches!(err, StorageError::Busy { attempts: 4, .. }));
    }

    #[test]
    fn retry_on_busy_does_not_sleep_on_non_busy_errors_and_leaves_peer_thread_responsive() {
        let peer_ticks = Arc::new(AtomicUsize::new(0));
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ticks_worker = Arc::clone(&peer_ticks);
        let done_worker = Arc::clone(&done);

        // 模拟异步执行器工作线程持续推进，验证阻塞线程上的退避睡眠不会拖住同进程其他工作线程。
        let peer = thread::spawn(move || {
            while !done_worker.load(Ordering::Relaxed) {
                ticks_worker.fetch_add(1, Ordering::Relaxed);
                thread::sleep(Duration::from_millis(5));
            }
        });

        let attempts = AtomicUsize::new(0);
        let res = retry_on_busy(|| {
            if attempts.fetch_add(1, Ordering::SeqCst) < 2 {
                Err(StorageError::Busy {
                    attempts: 1,
                    detail: "contended".to_owned(),
                })
            } else {
                Ok(42)
            }
        });
        done.store(true, Ordering::Relaxed);
        peer.join().expect("peer worker join");
        assert_eq!(res.expect("应成功"), 42);
        assert!(
            peer_ticks.load(Ordering::Relaxed) >= 4,
            "阻塞重试期间并行工作线程应持续推进，实际 tick={}",
            peer_ticks.load(Ordering::Relaxed)
        );

        let non_busy_calls = AtomicUsize::new(0);
        let err = retry_on_busy::<(), _>(|| {
            non_busy_calls.fetch_add(1, Ordering::SeqCst);
            Err(StorageError::LockPoisoned {
                context: "test non-busy",
            })
        })
        .expect_err("非忙等错误不得触发退避重试");
        assert_eq!(non_busy_calls.load(Ordering::SeqCst), 1);
        assert!(matches!(err, StorageError::LockPoisoned { .. }));
    }
}
