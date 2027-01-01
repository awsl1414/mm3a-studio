use super::*;

#[test]
fn quarantine_moves_wal_shm_and_journal_sidecars_with_os_string_paths() {
    let dir = std::env::temp_dir().join(format!(
        "mm3a-w115b-quarantine-{}-{}",
        std::process::id(),
        now_unix_ms()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let db_path = dir.join(DB_FILE_NAME);
    fs::write(&db_path, b"corrupt-db").expect("write db");
    for ext in ["-wal", "-shm", "-journal"] {
        fs::write(sidecar_path(&db_path, ext), ext.as_bytes()).expect("write sidecar");
    }

    let quarantined =
        quarantine_corrupt_database_files(&db_path).expect("quarantine must succeed");
    assert!(quarantined.is_file());
    assert!(!db_path.exists());
    for ext in ["-wal", "-shm", "-journal"] {
        assert!(!sidecar_path(&db_path, ext).exists(), "{ext} 不得残留");
        assert!(
            sidecar_path(&quarantined, ext).is_file(),
            "{ext} 必须同步隔离归档"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn run_maintenance_now_propagates_busy_instead_of_swallowing() {
    let dir = std::env::temp_dir().join(format!(
        "mm3a-w115b-maint-busy-{}-{}",
        std::process::id(),
        now_unix_ms()
    ));
    let _ = fs::remove_dir_all(&dir);
    let paths = StoragePaths::under_root(&dir);
    let (engine, _) =
        MaintenanceCoordinator::open_with_maintenance(paths.clone(), "0.2.0").expect("open");
    engine
        .with_read_conn(|conn| {
            conn.pragma_update(None, "busy_timeout", 5_u32)
                .map_err(|e| StorageError::from_sqlite("set short busy_timeout", e))
        })
        .expect("shorten busy_timeout");

    let mut blocker = Connection::open(paths.db_path()).expect("open blocker conn");
    blocker
        .pragma_update(None, "busy_timeout", 50_u32)
        .expect("blocker timeout");
    let tx = blocker
        .transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive)
        .expect("acquire exclusive lock");
    let err = MaintenanceCoordinator::run_maintenance_now(&engine, "0.2.0", false)
        .expect_err("quick_check Busy must propagate");
    assert!(
        matches!(err, StorageError::Busy { .. }),
        "期望 StorageError::Busy，实际：{err:?}"
    );
    drop(tx);
    let _ = fs::remove_dir_all(&dir);
}
