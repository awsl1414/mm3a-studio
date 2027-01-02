//! `MaintenanceCoordinator` 启动自愈、孤儿资产清理、过期缓存/备份裁剪、版本钩子幂等与零密钥触碰集成测试。

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use mm3a_protocol::FilterType;
use mm3a_storage::{
    BlobPurpose, LATEST_SCHEMA_VERSION, MAINTENANCE_APP_VERSION_KV_KEY, MAX_RETAINED_DB_BACKUPS,
    PeqProfile, PeqProfileKind, PeqSourceKind, STALE_CACHE_MAX_AGE_SECS, StorageEngine,
    StorageError, StoragePaths, StoredPeqBand,
};

static MAINT_TEST_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    root: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let seq = MAINT_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("mm3a-maint-test-{label}-{pid}-{seq}"));
        fs::create_dir_all(&root).expect("create temp test root");
        Self { root }
    }

    fn paths(&self) -> StoragePaths {
        StoragePaths::under_root(&self.root)
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn minimal_png_bytes(tag: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec();
    bytes.push(tag);
    bytes.extend_from_slice(&[0, 0, 1, 0, 0, 1, 8, 6, 0, 0, 0]);
    bytes
}

fn sample_peq_profile(id: &str) -> PeqProfile {
    PeqProfile {
        id: id.to_owned(),
        kind: PeqProfileKind::UserPreset,
        name: format!("Preset {id}"),
        source_kind: PeqSourceKind::Custom,
        source_id: None,
        band_count: 1,
        pre_gain_db: -2.0,
        bands: vec![StoredPeqBand {
            index: 0,
            freq_hz: 120,
            q: 1.4,
            gain_db: 2.0,
            filter_type: FilterType::Peaking,
            enabled: true,
        }],
        tags: vec!["Desk".to_owned()],
        sort_order: 0,
        is_pinned_console: false,
        created_at: 1_000,
        updated_at: 1_000,
    }
}

fn set_file_mtime(path: &Path, mtime: SystemTime) {
    let file = OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open file for mtime update");
    file.set_modified(mtime).expect("set modified timestamp");
}

#[test]
fn corrupt_database_is_quarantined_and_rebuilt_cleanly() {
    let ws = TempWorkspace::new("corrupt-recovery");
    let paths = ws.paths();
    paths.ensure_dirs().expect("ensure dirs");

    // 写入非 SQLite 损坏载荷与伴生 WAL，模拟断电或磁盘损坏。
    let corrupt_payload = b"THIS-IS-NOT-A-VALID-SQLITE-HEADER-CORRUPT-PAYLOAD-0001";
    fs::write(paths.db_path(), corrupt_payload).expect("write corrupt db");
    let corrupt_wal = PathBuf::from(format!("{}-wal", paths.db_path().display()));
    fs::write(&corrupt_wal, b"corrupt-wal-bytes").expect("write corrupt wal");

    let (engine, report) =
        StorageEngine::open_with_maintenance(paths.clone(), "0.2.0").expect("recover corrupt db");

    assert!(report.db_integrity_ok);
    assert!(report.corrupt_db_recovered);
    assert_eq!(report.schema_version, LATEST_SCHEMA_VERSION);
    assert_eq!(report.current_app_version, "0.2.0");
    assert!(report.wal_checkpointed);

    // 确认原损坏文件被保留为 mm3a.db.corrupt-* 隔离归档且内容完整。
    let quarantined: Vec<PathBuf> = fs::read_dir(&paths.data_dir)
        .expect("read data_dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("mm3a.db.corrupt-")
                        && !name.ends_with("-wal")
                        && !name.ends_with("-shm")
                })
        })
        .collect();
    assert_eq!(quarantined.len(), 1);
    assert_eq!(
        fs::read(&quarantined[0]).expect("read quarantined payload"),
        corrupt_payload
    );

    // 新建库可正常读写并通过 quick_check。
    engine
        .upsert_peq_profile(&sample_peq_profile("recovered-1"))
        .expect("write after recovery");
    engine.quick_check().expect("quick check after recovery");
}

#[test]
fn unsupported_future_schema_is_not_mistaken_for_corrupt_db() {
    let ws = TempWorkspace::new("future-schema");
    let paths = ws.paths();
    paths.ensure_dirs().expect("ensure dirs");

    {
        let conn = rusqlite::Connection::open(paths.db_path()).expect("open raw sqlite");
        conn.pragma_update(None, "user_version", LATEST_SCHEMA_VERSION + 9)
            .expect("bump future schema");
    }

    let err = StorageEngine::open_with_maintenance(paths.clone(), "0.2.0")
        .expect_err("must refuse downgrade without quarantining");
    assert!(matches!(err, StorageError::UnsupportedSchemaVersion { .. }));

    let has_corrupt_quarantine = fs::read_dir(&paths.data_dir)
        .expect("read data_dir")
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with("mm3a.db.corrupt-"))
        });
    assert!(!has_corrupt_quarantine);
}

#[test]
fn orphaned_blobs_are_removed_while_referenced_blobs_stay_intact() {
    let ws = TempWorkspace::new("orphan-blobs");
    let paths = ws.paths();
    let (engine, _) =
        StorageEngine::open_with_maintenance(paths.clone(), "0.2.0").expect("open engine");

    let valid_bytes = minimal_png_bytes(42);
    let meta = engine
        .put_blob(
            "avatar-main",
            BlobPurpose::AssistantAvatar,
            &valid_bytes,
            2_000,
        )
        .expect("put referenced blob");

    let orphan_one = paths.blobs_dir().join(format!("{}.png", "a".repeat(64)));
    let orphan_two = paths.blobs_dir().join("stray-leftover.bin");
    fs::write(&orphan_one, vec![0xAA; 1_024]).expect("write orphan 1");
    fs::write(&orphan_two, vec![0xBB; 512]).expect("write orphan 2");

    let report = engine
        .run_maintenance_now("0.2.0", false)
        .expect("run maintenance");

    assert_eq!(report.orphaned_blobs_removed, 2);
    assert!(report.bytes_freed >= 1_536);
    assert!(!orphan_one.exists());
    assert!(!orphan_two.exists());

    // 合法被引用的 blob 绝对保留且内容可校验读回。
    assert!(paths.blobs_dir().join(&meta.rel_path).exists());
    let (_, read_back) = engine
        .read_blob_bytes("avatar-main")
        .expect("read referenced blob");
    assert_eq!(read_back, valid_bytes);
    assert_eq!(report.storage_stats.asset_blobs, 1);
}

#[test]
fn stale_cache_and_backups_pruning_respects_age_and_retention_limits() {
    let ws = TempWorkspace::new("cache-and-backups");
    let paths = ws.paths();
    let (engine, _) =
        StorageEngine::open_with_maintenance(paths.clone(), "0.2.0").expect("open engine");

    let old_time = SystemTime::now()
        .checked_sub(Duration::from_secs(STALE_CACHE_MAX_AGE_SECS + 3_600))
        .expect("compute 8 days ago");
    let fresh_time = SystemTime::now()
        .checked_sub(Duration::from_secs(60))
        .expect("compute 1 min ago");

    // 1. 过期与未过期缓存文件
    let stale_build = paths.offline_builds_dir().join("old-build.fot");
    let fresh_build = paths.offline_builds_dir().join("fresh-build.fot");
    let stale_receipt = paths.cache_dir.join("ota-receipt-1001.json");
    let fresh_receipt = paths.cache_dir.join("ota-receipt-2002.json");

    fs::write(&stale_build, vec![1_u8; 4_096]).expect("write stale build");
    fs::write(&fresh_build, vec![2_u8; 2_048]).expect("write fresh build");
    fs::write(&stale_receipt, br#"{"stale":true}"#).expect("write stale receipt");
    fs::write(&fresh_receipt, br#"{"fresh":true}"#).expect("write fresh receipt");
    set_file_mtime(&stale_build, old_time);
    set_file_mtime(&fresh_build, fresh_time);
    set_file_mtime(&stale_receipt, old_time);
    set_file_mtime(&fresh_receipt, fresh_time);

    // 2. 4 份历史备份文件（仅保留最新 2 份）
    let backup_names = [
        "mm3a.db.pre-v1.bak",
        "mm3a.db.pre-v2.bak",
        "mm3a.db.pre-v3.bak",
        "mm3a.db.pre-import.bak",
    ];
    for (idx, name) in backup_names.iter().enumerate() {
        let p = paths.data_dir.join(name);
        fs::write(&p, vec![u8::try_from(idx + 1).unwrap_or(1); 1_024]).expect("write backup");
        let ts = SystemTime::now()
            .checked_sub(Duration::from_secs(
                u64::try_from((4 - idx) * 600).unwrap_or(600),
            ))
            .expect("compute backup mtime");
        set_file_mtime(&p, ts);
    }

    // 常规维护：仅清超 7 天缓存与超 2 份历史备份。
    let regular = engine
        .run_maintenance_now("0.2.0", false)
        .expect("regular maintenance");
    assert_eq!(regular.stale_cache_files_removed, 2);
    assert_eq!(regular.stale_backups_pruned, 4 - MAX_RETAINED_DB_BACKUPS);
    assert!(!stale_build.exists());
    assert!(!stale_receipt.exists());
    assert!(fresh_build.exists());
    assert!(fresh_receipt.exists());
    assert!(!paths.data_dir.join("mm3a.db.pre-v1.bak").exists());
    assert!(!paths.data_dir.join("mm3a.db.pre-v2.bak").exists());
    assert!(paths.data_dir.join("mm3a.db.pre-v3.bak").exists());
    assert!(paths.data_dir.join("mm3a.db.pre-import.bak").exists());

    // 手动强力清理：清空 offline-builds 全部可重建缓存并截断 WAL。
    let aggressive = engine
        .run_maintenance_now("0.2.0", true)
        .expect("aggressive maintenance");
    assert_eq!(aggressive.stale_cache_files_removed, 2);
    assert!(!fresh_build.exists());
    assert!(!fresh_receipt.exists());
    assert!(aggressive.wal_checkpointed);
    assert_eq!(aggressive.storage_stats.cache_bytes, 0);
}

#[test]
fn upgrade_hooks_are_idempotent_across_same_version_and_fire_on_version_bump() {
    let ws = TempWorkspace::new("version-hooks");
    let paths = ws.paths();

    // 首次启动：previous=None，执行声明式升级钩子并写入版本号。
    let (engine1, first_report) =
        StorageEngine::open_with_maintenance(paths.clone(), "0.1.0").expect("first launch");
    assert_eq!(first_report.previous_app_version, None);
    assert_eq!(first_report.current_app_version, "0.1.0");
    assert_eq!(
        first_report.upgrade_hooks_ran,
        vec![
            "cleanup_interrupted_blob_temp_files".to_owned(),
            "cleanup_offline_build_temp_files".to_owned(),
        ]
    );
    let kv = engine1
        .get_kv(MAINTENANCE_APP_VERSION_KV_KEY)
        .expect("read kv")
        .expect("kv entry exists");
    assert_eq!(kv.value, serde_json::json!("0.1.0"));
    drop(engine1);

    // 同版本二次启动：绝不重复执行升级钩子。
    let (engine2, second_report) =
        StorageEngine::open_with_maintenance(paths.clone(), "0.1.0").expect("second launch");
    assert_eq!(second_report.previous_app_version.as_deref(), Some("0.1.0"));
    assert_eq!(second_report.current_app_version, "0.1.0");
    assert_eq!(second_report.upgrade_hooks_ran, Vec::<String>::new());
    drop(engine2);

    // 版本跃迁：再次触发声明式钩子并刷新版本号。
    let (engine3, upgrade_report) =
        StorageEngine::open_with_maintenance(paths, "0.2.0").expect("upgrade launch");
    assert_eq!(
        upgrade_report.previous_app_version.as_deref(),
        Some("0.1.0")
    );
    assert_eq!(upgrade_report.current_app_version, "0.2.0");
    assert_eq!(
        upgrade_report.upgrade_hooks_ran,
        vec![
            "cleanup_interrupted_blob_temp_files".to_owned(),
            "cleanup_offline_build_temp_files".to_owned(),
        ]
    );
    let kv3 = engine3
        .get_kv(MAINTENANCE_APP_VERSION_KV_KEY)
        .expect("read upgraded kv")
        .expect("kv exists");
    assert_eq!(kv3.value, serde_json::json!("0.2.0"));
}

#[test]
fn maintenance_never_touches_config_dir_or_secret_files_and_checkpoints_wal() {
    let ws = TempWorkspace::new("no-secret-touch");
    let paths = ws.paths();
    paths.ensure_dirs().expect("ensure dirs");

    // 模拟 L4 回退密钥文件与 L1 偏好文件位于 config_dir，验证维护器物理上不触碰。
    let secret_file = paths.config_dir.join("ai-secrets.json");
    let community_cred_file = paths.config_dir.join("credentials.json");
    let secret_bytes = br#"{"apiKey":"sk-never-touch-me-123456"}"#;
    let cred_bytes = br#"{"accessToken":"tok-never-touch-me-999999"}"#;
    fs::write(&secret_file, secret_bytes).expect("write fake ai secret");
    fs::write(&community_cred_file, cred_bytes).expect("write fake community cred");

    let (engine, startup_report) =
        StorageEngine::open_with_maintenance(paths.clone(), "0.2.0").expect("open engine");
    assert!(startup_report.wal_checkpointed);

    // 写入若干数据以生成 WAL 帧，随后执行 TRUNCATE checkpoint。
    for idx in 0..5 {
        engine
            .upsert_peq_profile(&sample_peq_profile(&format!("p-{idx}")))
            .expect("insert peq");
    }

    let report = engine
        .run_maintenance_now("0.2.0", true)
        .expect("aggressive maintenance");
    assert!(report.db_integrity_ok);
    assert!(report.wal_checkpointed);
    assert_eq!(report.storage_stats.peq_profiles, 5);
    assert!(report.storage_stats.db_bytes > 0);

    // L4 凭据文件字节逐位原封不动，且维护报告 JSON 绝不包含任何密钥内容。
    assert_eq!(fs::read(&secret_file).expect("read secret"), secret_bytes);
    assert_eq!(
        fs::read(&community_cred_file).expect("read cred"),
        cred_bytes
    );
    let report_json = serde_json::to_string(&report).expect("serialize report");
    assert!(!report_json.contains("sk-never-touch-me"));
    assert!(!report_json.contains("tok-never-touch-me"));
}

#[test]
fn stale_atomic_temp_fot_files_are_cleaned_while_active_and_valid_fots_stay() {
    let ws = TempWorkspace::new("stale-fot-tmp");
    let paths = ws.paths();
    let (engine, _) =
        StorageEngine::open_with_maintenance(paths.clone(), "0.2.0").expect("open engine");

    let official_dir = paths.data_dir.join("firmware").join("official");
    let patched_dir = paths.data_dir.join("firmware").join("patched");
    fs::create_dir_all(&official_dir).expect("create official dir");
    fs::create_dir_all(&patched_dir).expect("create patched dir");

    let stale_time = SystemTime::now()
        .checked_sub(Duration::from_mins(10))
        .expect("compute 10 min ago");
    let fresh_time = SystemTime::now()
        .checked_sub(Duration::from_secs(15))
        .expect("compute 15 sec ago");

    let stale_official_tmp = official_dir.join("MM3A-1.2.5.fot.tmp.12345.0");
    let active_official_tmp = official_dir.join("MM3A-1.2.5.fot.tmp.12345.1");
    let valid_official = official_dir.join("MM3A-1.2.5.fot");
    let stale_patched_tmp = patched_dir.join("MM3A-1.2.5-v2-full.fot.tmp.23456.2");
    let stale_offline_tmp = paths.offline_builds_dir().join("build.fot.tmp.34567.3");

    for (path, bytes, mtime) in [
        (&stale_official_tmp, 1_024_usize, stale_time),
        (&active_official_tmp, 2_048_usize, fresh_time),
        (&valid_official, 4_096_usize, stale_time),
        (&stale_patched_tmp, 1_536_usize, stale_time),
        (&stale_offline_tmp, 512_usize, stale_time),
    ] {
        fs::write(path, vec![0x5A_u8; bytes]).expect("write test artifact");
        set_file_mtime(path, mtime);
    }

    let report = engine
        .run_maintenance_now("0.2.0", false)
        .expect("run regular maintenance");
    assert!(
        !stale_official_tmp.exists(),
        "过期 official .tmp.<pid>.<seq> 应被回收"
    );
    assert!(
        !stale_patched_tmp.exists(),
        "过期 patched .tmp.<pid>.<seq> 应被回收"
    );
    assert!(
        !stale_offline_tmp.exists(),
        "过期 offline-builds .tmp.<pid>.<seq> 应被回收"
    );
    assert!(
        active_official_tmp.exists(),
        "活跃在途 .tmp.<pid>.<seq> 必须保留"
    );
    assert!(valid_official.exists(), "正式缓存 MM3A-1.2.5.fot 必须保留");
    assert_eq!(report.stale_cache_files_removed, 3);
    assert!(report.bytes_freed >= 1_024 + 1_536 + 512);
}

#[test]
fn w115b_corrupt_journal_quarantine_concurrent_migrate_and_corrupt_maintenance_short_circuit() {
    use std::thread;

    // P2-08: 损坏库伴随 -journal 文件时必须同步隔离归档。
    let ws = TempWorkspace::new("w115b-corrupt-journal");
    let paths = ws.paths();
    paths.ensure_dirs().expect("ensure dirs");
    fs::write(paths.db_path(), b"CORRUPT-SQLITE-HEADER-W115B").expect("write corrupt db");
    let mut journal_os = paths.db_path().as_os_str().to_os_string();
    journal_os.push("-journal");
    let journal_path = PathBuf::from(journal_os);
    fs::write(&journal_path, b"corrupt-journal-bytes").expect("write corrupt journal");

    let (engine, report) =
        StorageEngine::open_with_maintenance(paths.clone(), "0.2.0").expect("recover corrupt db");
    assert!(report.corrupt_db_recovered);
    assert!(!journal_path.exists(), "原 -journal 伴生文件不得残留");
    engine.quick_check().expect("rebuilt db ok");

    // P1-17: 多线程并发首次打开全新磁盘库均应通过事务内重读 user_version 干净成功。
    let ws_race = TempWorkspace::new("w115b-concurrent-migrate");
    let race_paths = ws_race.paths();
    race_paths.ensure_dirs().expect("ensure race dirs");
    let mut handles = Vec::new();
    for _ in 0..4 {
        let p = race_paths.clone();
        handles.push(thread::spawn(move || {
            let (eng, _) = StorageEngine::open_with_maintenance(p, "0.2.0")
                .expect("concurrent open_with_maintenance must succeed");
            assert_eq!(eng.schema_version().expect("schema version"), 1);
        }));
    }
    for handle in handles {
        handle.join().expect("join concurrent migrate worker");
    }

    // P1-17: user_version=0 但内部 btree 损坏的库必须在迁移期保留 CorruptDatabase 分类并自动自愈。
    let ws_btree = TempWorkspace::new("w115b-corrupt-v0");
    let btree_paths = ws_btree.paths();
    btree_paths.ensure_dirs().expect("ensure btree dirs");
    {
        let conn = rusqlite::Connection::open(btree_paths.db_path()).expect("create seed db");
        conn.execute_batch("CREATE TABLE t(x TEXT); INSERT INTO t VALUES ('seed');")
            .expect("seed table");
        conn.pragma_update(None, "user_version", 0_u32)
            .expect("set user_version=0");
    }
    let mut raw = fs::read(btree_paths.db_path()).expect("read seed db");
    let raw_len = raw.len();
    if raw_len > 200 {
        // 破坏 SQLite 首页 btree 元数据区但保留文件头魔数，使打开时触发迁移期损坏。
        for b in &mut raw[100..160] {
            *b = 0xFF;
        }
    }
    fs::write(btree_paths.db_path(), &raw).expect("write corrupt btree db");
    let (healed_engine, healed_report) = StorageEngine::open_with_maintenance(btree_paths, "0.2.0")
        .expect("corrupt user_version=0 db must auto-recover");
    assert!(healed_report.corrupt_db_recovered);
    healed_engine.quick_check().expect("healed db ok");
}

#[test]
fn h04_concurrent_corrupt_db_recovery_quarantines_once_without_split_brain() {
    use std::sync::{Arc, Barrier};
    use std::thread;

    use mm3a_storage::KvNamespace;

    let ws = TempWorkspace::new("h04-concurrent-corrupt-recovery");
    let paths = ws.paths();
    paths.ensure_dirs().expect("ensure dirs");
    fs::write(paths.db_path(), b"this-is-corrupt-sqlite-header-payload").expect("seed corrupt db");

    let workers = 6_usize;
    let barrier = Arc::new(Barrier::new(workers));
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let p = paths.clone();
        let b = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            b.wait();
            StorageEngine::open_with_maintenance(p, "0.3.0")
                .expect("concurrent corrupt recovery must succeed")
        }));
    }

    let mut engines = Vec::with_capacity(workers);
    let mut recovered_count = 0_usize;
    for handle in handles {
        let (engine, report) = handle.join().expect("join recovery worker");
        if report.corrupt_db_recovered {
            recovered_count += 1;
        }
        engines.push(engine);
    }

    assert_eq!(
        recovered_count, 1,
        "并发坏库恢复仅允许首个持锁线程隔离重建一次，严禁后续线程误隔离新建健康库"
    );

    let corrupt_archives: Vec<_> = fs::read_dir(&paths.data_dir)
        .expect("read data_dir")
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with("mm3a.db.corrupt-"))
        })
        .collect();
    assert_eq!(
        corrupt_archives.len(),
        1,
        "磁盘上只能产生 1 份 .corrupt-* 隔离归档，实际：{corrupt_archives:?}"
    );

    // 验证所有并发恢复得到的引擎句柄指向同一份活数据库（零脑裂）。
    engines[0]
        .set_kv(
            "split_brain_probe",
            KvNamespace::Console,
            &serde_json::json!("shared-db-ok"),
            1_000,
        )
        .expect("write through worker 0");
    for (idx, engine) in engines.iter().enumerate() {
        let entry = engine
            .get_kv("split_brain_probe")
            .expect("read probe")
            .expect("all workers must see writes on the exact same healthy db");
        assert_eq!(
            entry.value,
            serde_json::json!("shared-db-ok"),
            "worker {idx} 发生脑裂，未读到共享健康库写入"
        );
    }
}
