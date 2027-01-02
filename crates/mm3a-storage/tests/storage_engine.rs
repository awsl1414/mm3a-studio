//! `mm3a-storage` 全特性端到端集成测试。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use mm3a_protocol::FilterType;
use mm3a_storage::{
    AiConversation, AiMessage, AiMessageRole, AiMessageSource, AiScene, BlobPurpose,
    CachedCommunityRegion, CommunityFavoriteCacheEntry, CustomTargetCurve, DEFAULT_BUSY_TIMEOUT_MS,
    DEFAULT_CACHE_SIZE_KIB, EXPORT_BUNDLE_SCHEMA_VERSION, ImportMode, KvNamespace,
    LATEST_SCHEMA_VERSION, MAX_ASSET_BLOB_BYTES, MeasurementChannelMode, PeqProfile,
    PeqProfileKind, PeqSourceKind, RoomMeasurement, StorageEngine, StorageError, StorageErrorCode,
    StoragePaths, StoredFrPoint, StoredPeqBand, TargetPlatform, compute_sha256_hex,
    encode_base64_standard, format_unix_secs_iso8601, validate_blob_rel_path,
};
use serde_json::json;

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    root: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("mm3a-storage-test-{label}-{pid}-{seq}"));
        fs::create_dir_all(&root).expect("create temp test root");
        Self { root }
    }

    fn paths(&self) -> StoragePaths {
        StoragePaths::under_root(&self.root)
    }

    fn root(&self) -> &Path {
        &self.root
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn make_bands(count: u8) -> Vec<StoredPeqBand> {
    (0..count)
        .map(|idx| StoredPeqBand {
            index: idx,
            freq_hz: 60 + u16::from(idx) * 200,
            q: 1.4,
            gain_db: if idx % 2 == 0 { 1.5 } else { -2.0 },
            filter_type: FilterType::Peaking,
            enabled: true,
        })
        .collect()
}

fn sample_peq_profile(id: &str, band_count: u8, pre_gain_db: f64, updated_at: i64) -> PeqProfile {
    PeqProfile {
        id: id.to_owned(),
        kind: PeqProfileKind::QuickPeq,
        name: format!("Profile {id}"),
        source_kind: PeqSourceKind::Custom,
        source_id: Some(format!("src-{id}")),
        band_count,
        pre_gain_db,
        bands: make_bands(band_count),
        tags: vec!["Studio".to_owned(), "Nearfield".to_owned()],
        sort_order: 0,
        is_pinned_console: true,
        created_at: 1_000,
        updated_at,
    }
}

fn minimal_png_bytes(payload_tag: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec();
    bytes.push(payload_tag);
    bytes.extend_from_slice(&[0, 0, 1, 0, 0, 1, 8, 6, 0, 0, 0]);
    bytes
}

fn minimal_jpeg_bytes(tag: u8) -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, tag, 0xFF, 0xD9]
}

fn minimal_webp_bytes(tag: u8) -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&[12, 0, 0, 0]);
    bytes.extend_from_slice(b"WEBP");
    bytes.extend_from_slice(&[b'V', b'P', b'8', b' ', tag]);
    bytes
}

#[test]
fn disk_open_sets_required_wal_pragmas_and_passes_quick_check() {
    let ws = TempWorkspace::new("pragmas");
    let engine = StorageEngine::open(ws.paths()).expect("open disk storage");

    let diag = engine.pragma_diagnostics().expect("read pragmas");
    assert_eq!(diag.busy_timeout_ms, i64::from(DEFAULT_BUSY_TIMEOUT_MS));
    assert_eq!(diag.journal_mode.to_ascii_lowercase(), "wal");
    // SQLite PRAGMA synchronous: NORMAL == 1
    assert_eq!(diag.synchronous, 1);
    assert!(diag.foreign_keys);
    // SQLite PRAGMA temp_store: MEMORY == 2
    assert_eq!(diag.temp_store, 2);
    assert_eq!(diag.cache_size, i64::from(DEFAULT_CACHE_SIZE_KIB));
    assert_eq!(diag.user_version, LATEST_SCHEMA_VERSION);

    engine.quick_check().expect("quick_check ok");
    assert!(ws.paths().db_path().exists());
    assert!(ws.paths().blobs_dir().is_dir());
    assert!(ws.paths().offline_builds_dir().is_dir());
}

#[test]
fn schema_version_newer_than_supported_fails_closed() {
    let ws = TempWorkspace::new("fail-closed-ver");
    let paths = ws.paths();
    paths.ensure_dirs().expect("ensure dirs");

    {
        let conn = rusqlite::Connection::open(paths.db_path()).expect("open raw sqlite");
        conn.pragma_update(None, "user_version", LATEST_SCHEMA_VERSION + 10)
            .expect("set future user_version");
    }

    let err = StorageEngine::open(paths.clone()).expect_err("must reject future schema");
    assert_eq!(err.code(), StorageErrorCode::StorageUnsupportedSchema);
    assert!(matches!(
        err,
        StorageError::UnsupportedSchemaVersion { found, supported }
            if found == LATEST_SCHEMA_VERSION + 10 && supported == LATEST_SCHEMA_VERSION
    ));

    // 确认未对高版本库执行任何降级修改。
    let conn = rusqlite::Connection::open(paths.db_path()).expect("reopen raw sqlite");
    let ver: u32 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .expect("query user_version");
    assert_eq!(ver, LATEST_SCHEMA_VERSION + 10);
}

#[test]
#[allow(clippy::too_many_lines)]
fn all_eight_tables_crud_and_foreign_key_cascade_delete() {
    let engine = StorageEngine::open_in_memory().expect("open memory storage");

    // 1. peq_profiles
    let p1 = sample_peq_profile("peq-1", 8, -3.5, 2_000);
    let mut p2 = sample_peq_profile("peq-2", 8, -2.0, 2_500);
    p2.kind = PeqProfileKind::Stash;
    p2.is_pinned_console = false;
    engine.upsert_peq_profile(&p1).expect("upsert p1");
    engine.upsert_peq_profile(&p2).expect("upsert p2");

    assert_eq!(engine.get_peq_profile("peq-1").expect("get p1"), Some(p1));
    assert_eq!(
        engine
            .list_peq_profiles(Some(PeqProfileKind::QuickPeq))
            .expect("list quick")
            .len(),
        1
    );
    assert_eq!(
        engine
            .list_pinned_console_peq_profiles()
            .expect("list pinned")
            .len(),
        1
    );
    engine
        .reorder_peq_profiles(&["peq-2".to_owned(), "peq-1".to_owned()], 3_000)
        .expect("reorder peq");
    assert_eq!(
        engine
            .get_peq_profile("peq-2")
            .expect("get p2")
            .expect("p2 exists")
            .sort_order,
        0
    );
    assert!(engine.delete_peq_profile("peq-2").expect("delete p2"));
    assert!(!engine.delete_peq_profile("peq-2").expect("delete p2 again"));

    // 2. custom_target_curves
    let curve = CustomTargetCurve {
        id: "target-harman".to_owned(),
        name: "Nearfield Tilt".to_owned(),
        points: vec![
            StoredFrPoint {
                freq_hz: 20.0,
                spl_db: 2.0,
            },
            StoredFrPoint {
                freq_hz: 1_000.0,
                spl_db: 0.0,
            },
            StoredFrPoint {
                freq_hz: 20_000.0,
                spl_db: -1.5,
            },
        ],
        tags: vec!["Custom".to_owned(), "Desk".to_owned()],
        source_note: "Hand tuned".to_owned(),
        created_at: 1_000,
        updated_at: 1_500,
    };
    engine
        .upsert_custom_target_curve(&curve)
        .expect("upsert curve");
    assert_eq!(
        engine
            .get_custom_target_curve("target-harman")
            .expect("get curve"),
        Some(curve)
    );
    assert_eq!(
        engine
            .list_custom_target_curves()
            .expect("list curves")
            .len(),
        1
    );
    assert!(
        engine
            .delete_custom_target_curve("target-harman")
            .expect("delete curve")
    );

    // 3. room_measurements
    let measurement = RoomMeasurement {
        id: "room-study-1".to_owned(),
        name: "书房近场 70cm".to_owned(),
        room_label: "Study Desk".to_owned(),
        channel_mode: MeasurementChannelMode::Stereo,
        sample_rate_hz: 48_000,
        smoothing_oct: 6,
        points: vec![
            StoredFrPoint {
                freq_hz: 40.0,
                spl_db: 78.5,
            },
            StoredFrPoint {
                freq_hz: 1_000.0,
                spl_db: 75.0,
            },
        ],
        ir_summary: json!({ "peakDelayMs": 2.1, "snrDb": 62.4 }),
        mic_cal_name: Some("UMIK-1_90deg.txt".to_owned()),
        created_at: 2_000,
        updated_at: 2_100,
    };
    engine
        .upsert_room_measurement(&measurement)
        .expect("upsert measurement");
    assert_eq!(
        engine
            .get_room_measurement("room-study-1")
            .expect("get measurement"),
        Some(measurement)
    );
    assert_eq!(
        engine
            .list_room_measurements()
            .expect("list measurements")
            .len(),
        1
    );
    assert!(
        engine
            .delete_room_measurement("room-study-1")
            .expect("delete measurement")
    );

    // 4. community_favorites_cache
    let fav_a = CommunityFavoriteCacheEntry {
        preset_id: "comm-1".to_owned(),
        region: CachedCommunityRegion::Cn,
        title: "人声通透监听".to_owned(),
        author: "AcousticLab".to_owned(),
        summary: "微收 200Hz 箱声".to_owned(),
        pre_gain_db: -2.5,
        bands: make_bands(8),
        tags: vec!["Vocal".to_owned()],
        remote_meta: json!({ "likes": 128, "verified": true }),
        sort_order: 1,
        synced_at: 5_000,
        created_at: 4_000,
    };
    let fav_b = CommunityFavoriteCacheEntry {
        preset_id: "comm-2".to_owned(),
        region: CachedCommunityRegion::Cn,
        title: "低频收敛版".to_owned(),
        author: "StudioRef".to_owned(),
        summary: "适合靠墙摆放".to_owned(),
        pre_gain_db: -1.0,
        bands: make_bands(8),
        tags: vec!["Desk".to_owned()],
        remote_meta: json!({ "likes": 64 }),
        sort_order: 0,
        synced_at: 5_100,
        created_at: 4_100,
    };
    engine
        .sync_community_favorites(&[fav_a.clone(), fav_b], Some(CachedCommunityRegion::Cn))
        .expect("sync favorites");
    assert_eq!(
        engine
            .list_community_favorites(Some(CachedCommunityRegion::Cn))
            .expect("list favorites")
            .len(),
        2
    );
    // 区域替换同步应移除不在新集合中的旧条目。
    engine
        .sync_community_favorites(&[fav_a], Some(CachedCommunityRegion::Cn))
        .expect("replace region sync");
    assert_eq!(
        engine
            .list_community_favorites(Some(CachedCommunityRegion::Cn))
            .expect("list after replace")
            .len(),
        1
    );
    assert!(
        engine
            .delete_community_favorite("comm-1")
            .expect("delete fav")
    );

    // 5 & 6. ai_conversations + ai_messages（验证 ON DELETE CASCADE 级联删除）
    let conv = AiConversation {
        id: "conv-1".to_owned(),
        scene: AiScene::PeqTuning,
        title: "书房低频驻波优化".to_owned(),
        provider_id: "offline_rule".to_owned(),
        model_id: "rule-v1".to_owned(),
        pinned: true,
        created_at: 10_000,
        updated_at: 10_000,
    };
    engine
        .upsert_ai_conversation(&conv)
        .expect("upsert conversation");
    let msg1 = AiMessage {
        id: "msg-1".to_owned(),
        conversation_id: "conv-1".to_owned(),
        role: AiMessageRole::User,
        content: "120Hz 有点闷，帮我给一个保守的 PEQ 建议。".to_owned(),
        source: AiMessageSource::UserInput,
        structured_json: None,
        created_at: 10_100,
    };
    let msg2 = AiMessage {
        id: "msg-2".to_owned(),
        conversation_id: "conv-1".to_owned(),
        role: AiMessageRole::Assistant,
        content: "建议在 120Hz 衰减 3 dB，Q 值 2.2，前级增益保持 0 dB。".to_owned(),
        source: AiMessageSource::LocalRuleFallback,
        structured_json: Some(json!({ "suggestedPreGainDb": 0.0 })),
        created_at: 10_200,
    };
    engine.append_ai_message(&msg1).expect("append msg1");
    engine.append_ai_message(&msg2).expect("append msg2");
    assert_eq!(
        engine.list_ai_messages("conv-1").expect("list msgs").len(),
        2
    );
    assert_eq!(
        engine
            .get_ai_conversation("conv-1")
            .expect("get conv")
            .expect("conv exists")
            .updated_at,
        10_200
    );

    assert!(
        engine
            .delete_ai_conversation("conv-1")
            .expect("delete conv")
    );
    assert_eq!(
        engine
            .list_ai_messages("conv-1")
            .expect("messages cascaded")
            .len(),
        0
    );

    // 7. app_kv_state
    engine
        .set_kv(
            "console.volume_control_mode",
            KvNamespace::Console,
            &json!("hardware"),
            12_000,
        )
        .expect("set kv");
    assert_eq!(
        engine
            .get_kv("console.volume_control_mode")
            .expect("get kv")
            .expect("kv exists")
            .value,
        json!("hardware")
    );
    assert_eq!(
        engine
            .get_kv_namespace(KvNamespace::Console)
            .expect("get ns")
            .len(),
        1
    );
    assert_eq!(
        engine
            .delete_kv_namespace(KvNamespace::Console)
            .expect("delete ns"),
        1
    );

    // 8. asset_blobs
    let png = minimal_png_bytes(42);
    let meta = engine
        .put_blob("avatar-main", BlobPurpose::AssistantAvatar, &png, 13_000)
        .expect("put blob");
    assert_eq!(meta.mime_type, "image/png");
    assert_eq!(
        engine.read_blob_bytes("avatar-main").expect("read blob").1,
        png
    );
    assert!(engine.delete_blob("avatar-main").expect("delete blob"));
}

#[test]
fn peq_supports_18_bands_and_rejects_positive_pre_gain() {
    let engine = StorageEngine::open_in_memory().expect("open memory");

    let profile_18 = sample_peq_profile("peq-18-band", 18, -4.25, 1_000);
    engine
        .upsert_peq_profile(&profile_18)
        .expect("18-band PEQ must succeed");
    let loaded = engine
        .get_peq_profile("peq-18-band")
        .expect("get 18-band")
        .expect("exists");
    assert_eq!(loaded.band_count, 18);
    assert_eq!(loaded.bands.len(), 18);
    assert!((loaded.pre_gain_db - (-4.25)).abs() < 1e-6);

    // 边界 0.0 dB 允许，任意正增益 > 0.0 dB / NaN / Inf / < -128.0 dB 必须拒绝。
    let zero_pg = sample_peq_profile("peq-zero-pg", 8, 0.0, 1_000);
    engine.upsert_peq_profile(&zero_pg).expect("0.0 dB allowed");

    for bad_pg in [0.01, 1.5, 12.0, -128.5, f64::NAN, f64::INFINITY] {
        let bad = sample_peq_profile("peq-bad-pg", 8, bad_pg, 1_000);
        let err = engine
            .upsert_peq_profile(&bad)
            .expect_err("invalid pre_gain_db must be rejected");
        assert_eq!(err.code(), StorageErrorCode::StorageInvalidInput);
    }

    // 超出 32 段必须拒绝。
    let mut too_many = sample_peq_profile("peq-33", 32, -1.0, 1_000);
    too_many.bands.push(StoredPeqBand {
        index: 32,
        freq_hz: 1_000,
        q: 1.0,
        gain_db: 0.0,
        filter_type: FilterType::Peaking,
        enabled: true,
    });
    too_many.band_count = 33;
    let err = engine
        .upsert_peq_profile(&too_many)
        .expect_err("33 bands must be rejected");
    assert_eq!(err.code(), StorageErrorCode::StorageInvalidInput);
}

#[test]
fn concurrent_multi_thread_and_multi_connection_wal_read_write() {
    let ws = TempWorkspace::new("concurrent-wal");
    let paths = ws.paths();

    // 先由主引擎完成建表与 WAL 初始化，再启动多线程共享引擎 + 独立连接并发读写同一磁盘库。
    let shared = Arc::new(StorageEngine::open(paths.clone()).expect("open shared engine"));
    let mut handles = Vec::new();

    for worker in 0..4_u32 {
        let eng = Arc::clone(&shared);
        handles.push(thread::spawn(move || {
            for idx in 0..15_u32 {
                let key = format!("worker.{worker}.item.{idx}");
                eng.set_kv(
                    &key,
                    KvNamespace::Console,
                    &json!({ "worker": worker, "idx": idx }),
                    i64::from(worker * 100 + idx),
                )
                .expect("shared engine concurrent set_kv");
                let fetched = eng.get_kv(&key).expect("shared engine concurrent get_kv");
                assert!(fetched.is_some());
            }
        }));
    }

    // 模拟另一进程（如 mm3a-daemon / mm3a-cli）打开独立连接同时读写 WAL 数据库。
    for peer in 0..2_u32 {
        let peer_paths = paths.clone();
        handles.push(thread::spawn(move || {
            let peer_engine = StorageEngine::open(peer_paths).expect("open peer disk engine");
            for idx in 0..10_u32 {
                let id = format!("peer-{peer}-peq-{idx}");
                let profile = sample_peq_profile(&id, 8, -1.5, i64::from(20_000 + idx));
                peer_engine
                    .upsert_peq_profile(&profile)
                    .expect("peer concurrent upsert");
                let all = peer_engine
                    .list_peq_profiles(None)
                    .expect("peer concurrent read");
                assert_ne!(all.len(), 0);
            }
        }));
    }

    for handle in handles {
        handle.join().expect("thread finished cleanly");
    }

    assert_eq!(shared.list_all_kv().expect("count kv").len(), 60);
    assert_eq!(shared.list_peq_profiles(None).expect("count peq").len(), 20);
    shared
        .quick_check()
        .expect("wal quick_check after concurrency");
}

#[test]
#[allow(clippy::too_many_lines)]
fn blobs_magic_bytes_safe_svg_and_sha256_orphan_gc() {
    let ws = TempWorkspace::new("blobs-gc");
    let engine = StorageEngine::open(ws.paths()).expect("open disk engine");

    // 1. PNG / JPEG / WebP / 安全 SVG 均应通过真实 Magic Bytes 校验并产出标准 data URL。
    let png1 = minimal_png_bytes(1);
    let png2 = minimal_png_bytes(2);
    let jpeg = minimal_jpeg_bytes(3);
    let webp = minimal_webp_bytes(4);
    let safe_svg = br##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" version="1.1">
  <circle cx="16" cy="16" r="14" fill="#ff7eb6" font-weight="bold" />
</svg>"##;

    let meta_png1 = engine
        .put_blob("avatar-v1", BlobPurpose::AssistantAvatar, &png1, 1_000)
        .expect("put png1");
    assert_eq!(meta_png1.mime_type, "image/png");
    assert_eq!(meta_png1.sha256, compute_sha256_hex(&png1));
    assert_eq!(meta_png1.rel_path, format!("{}.png", meta_png1.sha256));
    let png1_disk_path = ws.paths().blobs_dir().join(&meta_png1.rel_path);
    assert!(png1_disk_path.is_file());

    let data_url = engine
        .read_blob_data_url("avatar-v1")
        .expect("read data url");
    assert_eq!(
        data_url,
        format!("data:image/png;base64,{}", encode_base64_standard(&png1))
    );

    let meta_jpg = engine
        .put_blob("bg-jpg", BlobPurpose::CustomThemeBg, &jpeg, 1_100)
        .expect("put jpg");
    assert_eq!(meta_jpg.mime_type, "image/jpeg");

    let meta_webp = engine
        .put_blob("bg-webp", BlobPurpose::CustomThemeBg, &webp, 1_200)
        .expect("put webp");
    assert_eq!(meta_webp.mime_type, "image/webp");

    let meta_svg = engine
        .put_blob("bg-svg", BlobPurpose::CustomThemeBg, safe_svg, 1_300)
        .expect("put safe svg");
    assert_eq!(meta_svg.mime_type, "image/svg+xml");

    // 2. 替换单例 assistant_avatar 时，旧 SHA-256 引用归零后必须自动删除磁盘孤儿文件。
    let meta_png2 = engine
        .put_blob("avatar-v2", BlobPurpose::AssistantAvatar, &png2, 2_000)
        .expect("replace avatar");
    assert!(!png1_disk_path.exists(), "旧头像孤儿文件应自动 GC 删除");
    assert!(ws.paths().blobs_dir().join(&meta_png2.rel_path).is_file());
    assert_eq!(
        engine
            .read_blob_data_url_by_purpose(BlobPurpose::AssistantAvatar)
            .expect("read avatar by purpose"),
        Some(format!(
            "data:image/png;base64,{}",
            encode_base64_standard(&png2)
        ))
    );

    // 3. 共享同一 SHA-256 时，删除单条记录不得提前误删物理文件；全部引用删除后才移除。
    let shared_a = engine
        .put_blob("shared-a", BlobPurpose::CustomThemeBg, &png1, 2_100)
        .expect("put shared-a");
    let shared_b = engine
        .put_blob("shared-b", BlobPurpose::CustomThemeBg, &png1, 2_200)
        .expect("put shared-b");
    assert_eq!(shared_a.rel_path, shared_b.rel_path);
    let shared_disk_path = ws.paths().blobs_dir().join(&shared_a.rel_path);
    assert!(shared_disk_path.is_file());

    assert!(engine.delete_blob("shared-a").expect("delete shared-a"));
    assert!(
        shared_disk_path.is_file(),
        "仍有 shared-b 引用，不得删除文件"
    );
    assert!(engine.delete_blob("shared-b").expect("delete shared-b"));
    assert!(!shared_disk_path.exists(), "引用归零后必须删除孤儿文件");

    // 4. 体积超限（> 2 MiB）、伪造格式与恶意 SVG 必须全部拦截。
    let mut oversized = minimal_png_bytes(9);
    oversized.resize(MAX_ASSET_BLOB_BYTES + 1, 0xAA);
    let err = engine
        .put_blob("too-big", BlobPurpose::CustomThemeBg, &oversized, 3_000)
        .expect_err("oversized blob rejected");
    assert_eq!(err.code(), StorageErrorCode::StorageBlobTooLarge);

    let err = engine
        .put_blob(
            "plain-text",
            BlobPurpose::CustomThemeBg,
            b"hello world",
            3_000,
        )
        .expect_err("non-image rejected");
    assert_eq!(err.code(), StorageErrorCode::StorageInvalidMime);

    let malicious_svgs: [&[u8]; 6] = [
        br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
        br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"></svg>"#,
        br#"<svg xmlns="http://www.w3.org/2000/svg"><a href="javascript:alert(1)">x</a></svg>"#,
        br#"<svg xmlns="http://www.w3.org/2000/svg"><rect onclick = "evil()" /></svg>"#,
        br#"<svg xmlns="http://www.w3.org/2000/svg"><foreignObject><body></body></foreignObject></svg>"#,
        br#"<svg xmlns="http://www.w3.org/2000/svg"><a xlink:href="&#106;avascript:alert(1)"></a></svg>"#,
    ];
    for (idx, payload) in malicious_svgs.iter().enumerate() {
        let err = engine
            .put_blob(
                &format!("evil-svg-{idx}"),
                BlobPurpose::CustomThemeBg,
                payload,
                3_100,
            )
            .expect_err("malicious SVG must be blocked");
        assert_eq!(err.code(), StorageErrorCode::StorageInvalidMime);
    }

    // 5. 路径穿越校验与磁盘篡改检测。
    for bad_path in [
        "../escape.png",
        "/etc/passwd",
        "abc.png",
        &format!("{}.exe", "a".repeat(64)),
    ] {
        let err = validate_blob_rel_path(bad_path).expect_err("unsafe rel_path rejected");
        assert_eq!(err.code(), StorageErrorCode::StoragePathUnsafe);
    }

    let bg_disk_path = ws.paths().blobs_dir().join(&meta_jpg.rel_path);
    fs::write(&bg_disk_path, minimal_jpeg_bytes(99)).expect("tamper blob on disk");
    let err = engine
        .read_blob_bytes("bg-jpg")
        .expect_err("tampered blob sha256 mismatch must fail");
    assert_eq!(err.code(), StorageErrorCode::StorageCorrupt);
}

#[test]
fn ai_history_blocks_suspected_secrets_and_allows_normal_acoustics() {
    let engine = StorageEngine::open_in_memory().expect("open memory");
    let conv = AiConversation {
        id: "conv-sec".to_owned(),
        scene: AiScene::Diagnostics,
        title: "音箱连接诊断".to_owned(),
        provider_id: "openai".to_owned(),
        model_id: "gpt-4.1".to_owned(),
        pinned: false,
        created_at: 1_000,
        updated_at: 1_000,
    };
    engine
        .upsert_ai_conversation(&conv)
        .expect("create clean conversation");

    let secret_payloads = [
        "请用 Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload 请求接口",
        "我的 Anthropic key 是 sk-ant-api03-abcdef1234567890",
        "OpenAI key: sk-proj-9876543210abcdefghij",
        "Gemini key AIzaSyD1234567890abcdef",
        "legacy key sk-1234567890abcdefghijklmno",
        "x-api-key: live_secret_value_12345",
        "-----BEGIN PRIVATE KEY-----\nMIIEvAIBADANBg==\n-----END PRIVATE KEY-----",
    ];

    for (idx, content) in secret_payloads.iter().enumerate() {
        let msg = AiMessage {
            id: format!("secret-msg-{idx}"),
            conversation_id: "conv-sec".to_owned(),
            role: AiMessageRole::User,
            content: (*content).to_owned(),
            source: AiMessageSource::UserInput,
            structured_json: None,
            created_at: 2_000 + i64::try_from(idx).expect("idx fits i64"),
        };
        let err = engine
            .append_ai_message(&msg)
            .expect_err("secret leak in content must be blocked");
        assert_eq!(err.code(), StorageErrorCode::StorageSecretLeakBlocked);
    }

    // structured_json 内部含密钥同样必须拦截。
    let leaky_structured = AiMessage {
        id: "secret-struct".to_owned(),
        conversation_id: "conv-sec".to_owned(),
        role: AiMessageRole::Assistant,
        content: "正常说明".to_owned(),
        source: AiMessageSource::RemoteLlm,
        structured_json: Some(json!({ "header": "Authorization: Bearer secret_token_xyz" })),
        created_at: 2_500,
    };
    let err = engine
        .append_ai_message(&leaky_structured)
        .expect_err("secret leak in structured_json must be blocked");
    assert_eq!(err.code(), StorageErrorCode::StorageSecretLeakBlocked);

    // 确认被拦截消息一条都未写入数据库。
    assert_eq!(
        engine
            .list_ai_messages("conv-sec")
            .expect("list messages")
            .len(),
        0
    );

    // 正常声学文本（含易误报词如 desk-lamp / ask-anything）必须正常放行。
    let clean_msg = AiMessage {
        id: "clean-msg-1".to_owned(),
        conversation_id: "conv-sec".to_owned(),
        role: AiMessageRole::User,
        content: "Near my desk-lamp I ask-anything about Sony LDAC 96kHz and PEQ -3.5dB."
            .to_owned(),
        source: AiMessageSource::UserInput,
        structured_json: Some(json!({ "targetCurve": "Monitor", "preGainDb": -3.5 })),
        created_at: 3_000,
    };
    engine
        .append_ai_message(&clean_msg)
        .expect("normal acoustics message allowed");
    assert_eq!(
        engine
            .list_ai_messages("conv-sec")
            .expect("list clean")
            .len(),
        1
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn export_bundle_redacts_secrets_and_supports_merge_and_replace_import() {
    let ws_src = TempWorkspace::new("export-src");
    let src = StorageEngine::open(ws_src.paths()).expect("open source engine");

    src.upsert_peq_profile(&sample_peq_profile("peq-a", 18, -3.0, 2_000))
        .expect("upsert peq-a");
    src.set_kv(
        "console.volume_control_mode",
        KvNamespace::Console,
        &json!({ "mode": "hardware", "apiKey": "must-be-scrubbed" }),
        2_000,
    )
    .expect("set clean kv");
    src.set_kv(
        "community.refresh_token",
        KvNamespace::Community,
        &json!("raw-secret-token"),
        2_000,
    )
    .expect("set sensitive kv key");

    let conv = AiConversation {
        id: "conv-exp".to_owned(),
        scene: AiScene::MascotChat,
        title: "桌面摆放建议".to_owned(),
        provider_id: "offline_rule".to_owned(),
        model_id: "rule".to_owned(),
        pinned: false,
        created_at: 1_500,
        updated_at: 1_500,
    };
    src.upsert_ai_conversation(&conv).expect("upsert conv");
    src.append_ai_message(&AiMessage {
        id: "m-exp-1".to_owned(),
        conversation_id: "conv-exp".to_owned(),
        role: AiMessageRole::User,
        content: "左右箱间距 90cm 如何摆放？".to_owned(),
        source: AiMessageSource::UserInput,
        structured_json: None,
        created_at: 1_600,
    })
    .expect("append msg");

    let exported_at = format_unix_secs_iso8601(1_798_639_200);
    assert_eq!(exported_at, "2026-12-30T14:00:00Z");

    let bundle_json = src
        .export_bundle_json(
            "0.1.0",
            &exported_at,
            Some(&json!({
                "theme": "sakura-sky",
                "secretToken": "should-never-appear",
                "nested": { "password": "hidden", "locale": "zh-CN" }
            })),
        )
        .expect("export bundle json");

    assert!(!bundle_json.contains("raw-secret-token"));
    assert!(!bundle_json.contains("must-be-scrubbed"));
    assert!(!bundle_json.contains("should-never-appear"));
    assert!(!bundle_json.contains("community.refresh_token"));

    let parsed: mm3a_storage::StorageExportBundleV1 =
        serde_json::from_str(&bundle_json).expect("deserialize bundle");
    assert_eq!(parsed.schema_version, EXPORT_BUNDLE_SCHEMA_VERSION);
    assert!(parsed.redacted);
    assert_eq!(parsed.peq_profiles.len(), 1);
    assert_eq!(parsed.ai_conversations.len(), 1);
    assert_eq!(parsed.ai_conversations[0].messages.len(), 1);
    assert!(parsed.kv_state.contains_key("console.volume_control_mode"));
    assert!(!parsed.kv_state.contains_key("community.refresh_token"));

    // 1. MergeKeepNewer：目标库存在更新的 peq-a（updated_at=5000）时不得被旧导入（2000）覆写。
    let ws_dst = TempWorkspace::new("export-dst");
    let dst = StorageEngine::open(ws_dst.paths()).expect("open dest engine");
    let mut newer_local = sample_peq_profile("peq-a", 8, -1.0, 5_000);
    newer_local.name = "Local Newer".to_owned();
    dst.upsert_peq_profile(&newer_local)
        .expect("seed newer local");
    dst.upsert_peq_profile(&sample_peq_profile("peq-only-local", 8, -2.0, 3_000))
        .expect("seed local-only");

    let merge_report = dst
        .import_bundle_json(&bundle_json, ImportMode::MergeKeepNewer)
        .expect("merge import");
    assert_eq!(merge_report.peq_profiles_applied, 0);
    assert_eq!(merge_report.ai_conversations_applied, 1);
    assert_eq!(merge_report.ai_messages_applied, 1);
    assert_eq!(merge_report.kv_entries_applied, 1);
    assert_eq!(
        dst.get_peq_profile("peq-a")
            .expect("get peq-a")
            .expect("exists")
            .name,
        "Local Newer"
    );
    assert!(
        dst.get_peq_profile("peq-only-local")
            .expect("kept")
            .is_some()
    );

    // 重复 MergeKeepNewer 严格幂等（0 变更）。
    let repeat_report = dst
        .import_bundle_json(&bundle_json, ImportMode::MergeKeepNewer)
        .expect("repeat merge import");
    assert_eq!(repeat_report.peq_profiles_applied, 0);
    assert_eq!(repeat_report.ai_messages_applied, 0);
    assert_eq!(repeat_report.kv_entries_applied, 0);

    // 2. ReplaceAll：自动备份为 mm3a.db.pre-import.bak 并用导出包全量替换。
    let replace_report = dst
        .import_bundle_json(&bundle_json, ImportMode::ReplaceAll)
        .expect("replace import");
    assert_eq!(replace_report.peq_profiles_applied, 1);
    assert!(replace_report.backup_path.is_some());
    assert!(ws_dst.paths().db_backup_path("pre-import.bak").is_file());
    assert!(
        dst.get_peq_profile("peq-only-local")
            .expect("replaced away")
            .is_none()
    );
    assert_eq!(
        dst.get_peq_profile("peq-a")
            .expect("replaced peq-a")
            .expect("exists")
            .band_count,
        18
    );

    // 3. 篡改导出包中的 pre_gain_db > 0.0 必须 Fail-Closed 拒绝，且不改动目标库。
    let mut tampered = parsed;
    tampered.peq_profiles[0].pre_gain_db = 3.5;
    let err = dst
        .import_bundle(&tampered, ImportMode::ReplaceAll)
        .expect_err("tampered positive pre_gain_db must be rejected");
    assert_eq!(err.code(), StorageErrorCode::StorageInvalidInput);
    assert_eq!(
        dst.get_peq_profile("peq-a")
            .expect("intact")
            .expect("exists")
            .pre_gain_db,
        -3.0
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn storage_paths_covers_all_five_platforms_and_env_overrides() {
    let env_map = |pairs: &[(&str, &str)]| {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key: &str| map.get(key).cloned()
    };

    // macOS
    let mac =
        StoragePaths::resolve_with_env(TargetPlatform::MacOs, env_map(&[("HOME", "/Users/alice")]))
            .expect("macos paths");
    assert_eq!(
        mac.config_dir,
        PathBuf::from("/Users/alice/Library/Application Support/com.mm3a.studio")
    );
    assert_eq!(mac.data_dir, mac.config_dir);
    assert_eq!(
        mac.cache_dir,
        PathBuf::from("/Users/alice/Library/Caches/com.mm3a.studio")
    );
    assert_eq!(
        mac.db_path(),
        PathBuf::from("/Users/alice/Library/Application Support/com.mm3a.studio/mm3a.db")
    );
    assert_eq!(
        mac.blobs_dir(),
        PathBuf::from("/Users/alice/Library/Application Support/com.mm3a.studio/blobs")
    );
    assert_eq!(
        mac.offline_builds_dir(),
        PathBuf::from("/Users/alice/Library/Caches/com.mm3a.studio/offline-builds")
    );

    // Windows：严格区分 Roaming APPDATA（config）与 LOCALAPPDATA（SQLite WAL data + cache）
    let win = StoragePaths::resolve_with_env(
        TargetPlatform::Windows,
        env_map(&[
            ("APPDATA", r"C:\Users\Alice\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\Users\Alice\AppData\Local"),
        ]),
    )
    .expect("windows paths");
    assert_eq!(
        win.config_dir,
        PathBuf::from(r"C:\Users\Alice\AppData\Roaming").join("com.mm3a.studio")
    );
    assert_eq!(
        win.data_dir,
        PathBuf::from(r"C:\Users\Alice\AppData\Local").join("com.mm3a.studio")
    );
    assert_eq!(
        win.cache_dir,
        PathBuf::from(r"C:\Users\Alice\AppData\Local")
            .join("com.mm3a.studio")
            .join("cache")
    );

    // Linux XDG 自定义与默认回退
    let linux_xdg = StoragePaths::resolve_with_env(
        TargetPlatform::Linux,
        env_map(&[
            ("HOME", "/home/alice"),
            ("XDG_CONFIG_HOME", "/srv/cfg"),
            ("XDG_DATA_HOME", "/srv/data"),
            ("XDG_CACHE_HOME", "/srv/cache"),
        ]),
    )
    .expect("linux xdg");
    assert_eq!(linux_xdg.config_dir, PathBuf::from("/srv/cfg/mm3a-studio"));
    assert_eq!(linux_xdg.data_dir, PathBuf::from("/srv/data/mm3a-studio"));
    assert_eq!(linux_xdg.cache_dir, PathBuf::from("/srv/cache/mm3a-studio"));

    let linux_default =
        StoragePaths::resolve_with_env(TargetPlatform::Linux, env_map(&[("HOME", "/home/alice")]))
            .expect("linux default");
    assert_eq!(
        linux_default.config_dir,
        PathBuf::from("/home/alice/.config/mm3a-studio")
    );
    assert_eq!(
        linux_default.data_dir,
        PathBuf::from("/home/alice/.local/share/mm3a-studio")
    );
    assert_eq!(
        linux_default.cache_dir,
        PathBuf::from("/home/alice/.cache/mm3a-studio")
    );

    // iOS：Application Support vs Caches
    let ios = StoragePaths::for_ios_sandbox("/var/mobile/Containers/Data/Application/UUID");
    assert_eq!(
        ios.data_dir,
        PathBuf::from("/var/mobile/Containers/Data/Application/UUID/Library/Application Support")
    );
    assert_eq!(
        ios.cache_dir,
        PathBuf::from("/var/mobile/Containers/Data/Application/UUID/Library/Caches")
    );

    // Android：filesDir/{config,data} vs cacheDir
    let android = StoragePaths::for_android_app(
        "/data/user/0/com.mm3a.studio/files",
        "/data/user/0/com.mm3a.studio/cache",
    );
    assert_eq!(
        android.config_dir,
        PathBuf::from("/data/user/0/com.mm3a.studio/files/config")
    );
    assert_eq!(
        android.data_dir,
        PathBuf::from("/data/user/0/com.mm3a.studio/files/data")
    );
    assert_eq!(
        android.cache_dir,
        PathBuf::from("/data/user/0/com.mm3a.studio/cache")
    );

    // 显式 MM3A_* 环境变量覆盖（即便无 HOME 也必须成功）
    let overridden = StoragePaths::resolve_with_env(
        TargetPlatform::Linux,
        env_map(&[
            ("MM3A_CONFIG_DIR", "/custom/cfg"),
            ("MM3A_DATA_DIR", "/custom/data"),
            ("MM3A_CACHE_DIR", "/custom/cache"),
        ]),
    )
    .expect("override all");
    assert_eq!(overridden.config_dir, PathBuf::from("/custom/cfg"));
    assert_eq!(overridden.data_dir, PathBuf::from("/custom/data"));
    assert_eq!(overridden.cache_dir, PathBuf::from("/custom/cache"));

    // 缺少全部环境变量时结构化报错而非 panic。
    let err = StoragePaths::resolve_with_env(TargetPlatform::MacOs, env_map(&[]))
        .expect_err("missing HOME should return error");
    assert_eq!(err.code(), StorageErrorCode::StorageIo);
    let _ = TempWorkspace::new("paths-noop").root();
}

#[test]
fn online_backup_is_consistent_and_corrupt_db_fails_without_panic() {
    let ws = TempWorkspace::new("backup-and-corrupt");
    let engine = StorageEngine::open(ws.paths()).expect("open disk engine");
    engine
        .upsert_peq_profile(&sample_peq_profile("peq-bak", 8, -2.0, 1_234))
        .expect("seed peq");

    let bak_path = ws.root().join("manual-backup.db");
    engine.backup_to(&bak_path).expect("online backup");

    let bak_conn = rusqlite::Connection::open(&bak_path).expect("open backup sqlite");
    let count: i64 = bak_conn
        .query_row(
            "SELECT COUNT(*) FROM peq_profiles WHERE id = 'peq-bak'",
            [],
            |row| row.get(0),
        )
        .expect("query backup row");
    assert_eq!(count, 1);

    // 写入非 SQLite 垃圾字节模拟损坏数据库文件，验证结构化返回 StorageCorrupt 且零 panic。
    let ws_bad = TempWorkspace::new("corrupt-db");
    let bad_paths = ws_bad.paths();
    bad_paths.ensure_dirs().expect("ensure bad dirs");
    fs::write(bad_paths.db_path(), b"not-a-valid-sqlite-database-header")
        .expect("write garbage db");
    let err = StorageEngine::open(bad_paths).expect_err("corrupt db must fail");
    assert_eq!(err.code(), StorageErrorCode::StorageCorrupt);
}

#[cfg(feature = "schemars")]
#[test]
fn schemars_generates_schemas_for_public_storage_dtos() {
    let bundle_schema = schemars::schema_for!(mm3a_storage::StorageExportBundleV1);
    let paths_schema = schemars::schema_for!(StoragePaths);
    let err_code_schema = schemars::schema_for!(StorageErrorCode);
    assert!(
        serde_json::to_string(&bundle_schema)
            .expect("serialize bundle schema")
            .contains("peqProfiles")
    );
    assert!(
        serde_json::to_string(&paths_schema)
            .expect("serialize paths schema")
            .contains("dataDir")
    );
    assert!(
        serde_json::to_string(&err_code_schema)
            .expect("serialize error code schema")
            .contains("STORAGE_BLOB_TOO_LARGE")
    );
}

#[test]
fn w115b_storage_secret_scan_json_headers() {
    use mm3a_storage::ai_history::detect_secret_leak;

    for raw in [
        r#"{"Authorization":"Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig"}"#,
        r"{'Authorization': 'Bearer test_token_123456'}",
        r#"{"X-API-Key":"my-secret-1234"}"#,
        r"{'x-api-key': 'abcd1234efgh'}",
    ] {
        assert!(
            detect_secret_leak(raw).is_some(),
            "JSON 凭据格式必须命中：{raw}"
        );
    }

    let ws = TempWorkspace::new("w115b-storage-secret");
    let engine = StorageEngine::open(ws.paths()).expect("open engine");
    engine
        .upsert_ai_conversation(&AiConversation {
            id: "conv-w115b".to_owned(),
            scene: AiScene::PeqTuning,
            title: "secret-check".to_owned(),
            provider_id: "offline_rule".to_owned(),
            model_id: String::new(),
            pinned: false,
            created_at: 100,
            updated_at: 100,
        })
        .expect("create conversation");
    let msg_err = engine
        .append_ai_message(&AiMessage {
            id: "msg-json-secret".to_owned(),
            conversation_id: "conv-w115b".to_owned(),
            role: AiMessageRole::User,
            content: "normal text".to_owned(),
            source: AiMessageSource::UserInput,
            structured_json: Some(json!({ "X-API-Key": "my-secret-1234" })),
            created_at: 101,
        })
        .expect_err("structured_json with X-API-Key must be blocked");
    assert_eq!(msg_err.code(), StorageErrorCode::StorageSecretLeakBlocked);
}

#[test]
fn w115b_storage_unicode_trim_normalization() {
    let ws = TempWorkspace::new("w115b-storage-trim");
    let engine = StorageEngine::open(ws.paths()).expect("open engine");
    engine
        .upsert_ai_conversation(&AiConversation {
            id: "conv-w115b".to_owned(),
            scene: AiScene::PeqTuning,
            title: format!("{}\t\n\u{3000}", "T".repeat(120)),
            provider_id: "offline_rule".to_owned(),
            model_id: String::new(),
            pinned: false,
            created_at: 100,
            updated_at: 100,
        })
        .expect("trimmed 120-char title must pass CHECK");
    assert_eq!(
        engine
            .get_ai_conversation("conv-w115b")
            .expect("get")
            .expect("exists")
            .title,
        "T".repeat(120)
    );

    let padded_64 = format!("{}\t\u{3000}", "N".repeat(64));
    let mut peq = sample_peq_profile("peq-w115b", 8, -2.0, 200);
    peq.name.clone_from(&padded_64);
    engine.upsert_peq_profile(&peq).expect("padded peq");
    assert_eq!(
        engine
            .get_peq_profile("peq-w115b")
            .expect("get")
            .expect("exists")
            .name,
        "N".repeat(64)
    );
    let pts = vec![
        StoredFrPoint {
            freq_hz: 20.0,
            spl_db: 0.0,
        },
        StoredFrPoint {
            freq_hz: 1_000.0,
            spl_db: 0.0,
        },
    ];
    engine
        .upsert_custom_target_curve(&CustomTargetCurve {
            id: "curve-w115b".to_owned(),
            name: padded_64.clone(),
            points: pts.clone(),
            tags: vec![],
            source_note: String::new(),
            created_at: 200,
            updated_at: 200,
        })
        .expect("padded curve");
    assert_eq!(
        engine
            .get_custom_target_curve("curve-w115b")
            .expect("get")
            .expect("exists")
            .name,
        "N".repeat(64)
    );
    engine
        .upsert_room_measurement(&RoomMeasurement {
            id: "room-w115b".to_owned(),
            name: padded_64,
            room_label: String::new(),
            channel_mode: MeasurementChannelMode::Stereo,
            sample_rate_hz: 48_000,
            smoothing_oct: 6,
            points: pts,
            ir_summary: json!({}),
            mic_cal_name: None,
            created_at: 200,
            updated_at: 200,
        })
        .expect("padded room");
    assert_eq!(
        engine
            .get_room_measurement("room-w115b")
            .expect("get")
            .expect("exists")
            .name,
        "N".repeat(64)
    );
}

#[test]
fn w115b_svg_namespace_blob_heal_atomic_backup_and_concurrent_gc() {
    use std::sync::Arc;
    use std::thread;

    let ws = TempWorkspace::new("w115b-storage-blobs");
    let engine = Arc::new(StorageEngine::open(ws.paths()).expect("open engine"));

    for evil_svg in [
        br#"<svg xmlns="http://www.w3.org/2000/svg"><x:script>alert(1)</x:script></svg>"#.as_slice(),
        br#"<svg xmlns="http://www.w3.org/2000/svg"><a l:href="&#106;avascript:alert(1)">x</a></svg>"#.as_slice(),
        br#"<svg xmlns="http://www.w3.org/2000/svg"><s:foreignObject><body/></s:foreignObject></svg>"#.as_slice(),
    ] {
        let err = engine
            .put_blob("evil-ns-svg", BlobPurpose::CustomThemeBg, evil_svg, 300)
            .expect_err("namespaced malicious SVG must be rejected");
        assert_eq!(err.code(), StorageErrorCode::StorageInvalidMime);
    }

    let valid_png = minimal_png_bytes(42);
    let meta = engine
        .put_blob("heal-png", BlobPurpose::CustomThemeBg, &valid_png, 301)
        .expect("put valid png");
    let disk_path = ws.paths().blobs_dir().join(&meta.rel_path);
    let mut corrupted = valid_png.clone();
    let last_idx = corrupted.len() - 1;
    corrupted[last_idx] ^= 0xFF;
    fs::write(&disk_path, &corrupted).expect("corrupt blob on disk");
    assert!(engine.read_blob_bytes("heal-png").is_err());
    engine
        .put_blob("heal-png", BlobPurpose::CustomThemeBg, &valid_png, 302)
        .expect("re-put must heal corrupt blob");
    let (_, healed) = engine.read_blob_bytes("heal-png").expect("healed blob");
    assert_eq!(healed, valid_png);

    let pre_import_bak = ws.paths().db_backup_path("pre-import.bak");
    fs::write(&pre_import_bak, b"stale-corrupt-backup").expect("seed corrupt bak");
    let bundle = engine
        .export_bundle("0.2.0", "2026-01-01T00:00:00Z", None)
        .expect("export bundle");
    engine
        .import_bundle(&bundle, ImportMode::ReplaceAll)
        .expect("replace all with atomic backup");
    let bak_conn = rusqlite::Connection::open(&pre_import_bak).expect("open new backup");
    let integrity: String = bak_conn
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .expect("backup quick_check");
    assert_eq!(integrity, "ok");

    let shared_bytes = minimal_png_bytes(43);
    let mut handles = Vec::new();
    for worker in 0..4 {
        let eng = Arc::clone(&engine);
        let bytes = shared_bytes.clone();
        handles.push(thread::spawn(move || {
            let id = format!("concurrent-blob-{worker}");
            for iter in 0..12_i64 {
                eng.put_blob(&id, BlobPurpose::CustomThemeBg, &bytes, 400 + iter)
                    .expect("concurrent put_blob");
                let (_, read_back) = eng
                    .read_blob_bytes(&id)
                    .expect("committed blob must never vanish due to TOCTOU");
                assert_eq!(read_back, bytes);
                if worker % 2 == 0 {
                    let _ = eng.run_maintenance_now("0.2.0", false);
                } else {
                    let _ = eng.delete_blob(&id);
                }
            }
        }));
    }
    for handle in handles {
        handle.join().expect("join blob concurrency worker");
    }
}

#[test]
fn h02_blob_files_survive_commit_rollback_and_reap_only_after_commit() {
    let ws = TempWorkspace::new("h02-blob-commit-rollback");
    let engine = StorageEngine::open(ws.paths()).expect("open storage");

    let avatar_v1 = minimal_png_bytes(51);
    let avatar_v2 = minimal_png_bytes(52);
    let theme_v1 = minimal_png_bytes(53);

    let meta_avatar = engine
        .put_blob("avatar-1", BlobPurpose::AssistantAvatar, &avatar_v1, 100)
        .expect("put avatar v1");
    let meta_theme = engine
        .put_blob("theme-1", BlobPurpose::CustomThemeBg, &theme_v1, 101)
        .expect("put theme v1");
    let avatar_disk_path = ws.paths().blobs_dir().join(&meta_avatar.rel_path);
    let theme_disk_path = ws.paths().blobs_dir().join(&meta_theme.rel_path);
    assert!(avatar_disk_path.is_file());
    assert!(theme_disk_path.is_file());

    // 通过 DEFERRABLE INITIALLY DEFERRED 外键让 DELETE 语句在事务体内成功、但 tx.commit() 失败回滚，
    // 精确复现 H-02：旧实现在 tx.commit() 前删文件会导致已提交资产物理文件被永久破坏。
    {
        let conn = rusqlite::Connection::open(ws.paths().db_path()).expect("open raw sqlite");
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE _test_blob_pin (
                 blob_id TEXT NOT NULL REFERENCES asset_blobs(id) DEFERRABLE INITIALLY DEFERRED
             );
             INSERT INTO _test_blob_pin (blob_id) VALUES ('avatar-1'), ('theme-1');",
        )
        .expect("create deferred fk pin");
    }

    assert!(
        engine
            .put_blob("avatar-2", BlobPurpose::AssistantAvatar, &avatar_v2, 200)
            .is_err(),
        "受延迟外键约束阻断时 put_blob 提交必须失败"
    );
    assert!(
        engine.delete_blob("theme-1").is_err(),
        "受延迟外键约束阻断时 delete_blob 提交必须失败"
    );
    assert!(
        engine
            .delete_blobs_by_purpose(BlobPurpose::CustomThemeBg)
            .is_err(),
        "受延迟外键约束阻断时 delete_blobs_by_purpose 提交必须失败"
    );

    // 提交回滚后，原有物理文件与可读字节必须 100% 完好。
    assert!(avatar_disk_path.is_file());
    assert!(theme_disk_path.is_file());
    assert_eq!(
        engine
            .read_blob_bytes("avatar-1")
            .expect("avatar-1 intact")
            .1,
        avatar_v1
    );
    assert_eq!(
        engine.read_blob_bytes("theme-1").expect("theme-1 intact").1,
        theme_v1
    );

    // 解除延迟外键后，提交成功并回收孤儿物理文件。
    {
        let conn = rusqlite::Connection::open(ws.paths().db_path()).expect("open raw sqlite");
        conn.execute_batch("DROP TABLE _test_blob_pin;")
            .expect("drop pin");
    }
    engine
        .put_blob("avatar-2", BlobPurpose::AssistantAvatar, &avatar_v2, 300)
        .expect("put avatar v2 after unpin");
    assert!(
        !avatar_disk_path.exists(),
        "提交成功后旧 avatar 孤儿文件应被回收"
    );
    assert!(
        engine
            .delete_blob("theme-1")
            .expect("delete theme-1 after unpin")
    );
    assert!(
        !theme_disk_path.exists(),
        "提交成功后 theme-1 孤儿文件应被回收"
    );
}

#[test]
fn h03_svg_guard_blocks_smil_data_uri_unclosed_comment_pi_and_external_refs() {
    let bypass_vectors: [(&str, &[u8]); 12] = [
        (
            "smil_set_entity_js",
            br##"<svg xmlns="http://www.w3.org/2000/svg"><a href="#"><set attributeName="href" to="&#x6a;avascript:alert(1)"/></a></svg>"##,
        ),
        (
            "smil_animate",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"><animate attributeName="x" from="0" to="10"/></rect></svg>"#,
        ),
        (
            "href_data_svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><a href="data:image/svg+xml;base64,PHN2ZyBvbmxvYWQ9YWxlcnQoMSk+PC9zdmc+"><rect width="32" height="32"/></a></svg>"#,
        ),
        (
            "href_data_xhtml",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><a xlink:href="data:application/xhtml+xml,<html/>"><rect width="8" height="8"/></a></svg>"#,
        ),
        (
            "use_data_svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><use href="data:image/svg+xml;base64,PHN2Zy8+#x"/></svg>"#,
        ),
        (
            "unclosed_comment_truncation",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><!--><script>alert(1)</script></svg>"#,
        ),
        (
            "xml_stylesheet_pi",
            br#"<?xml-stylesheet type="text/xsl" href="https://attacker.example/evil.xsl"?><svg xmlns="http://www.w3.org/2000/svg"/>"#,
        ),
        (
            "unclosed_pi",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><?xml version="1.0""#,
        ),
        (
            "image_external_beacon",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://attacker.example/beacon"/></svg>"#,
        ),
        (
            "style_import",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><style>@import url(https://attacker.example/x.css);</style></svg>"#,
        ),
        (
            "doctype_declaration",
            br#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd"><svg xmlns="http://www.w3.org/2000/svg"/>"#,
        ),
        (
            "inline_style_external_url",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><rect style="fill: url(https://attacker.example/p.svg)" width="10" height="10"/></svg>"#,
        ),
    ];

    for (name, payload) in bypass_vectors {
        let err = mm3a_storage::blobs::sniff_and_validate_asset(payload)
            .expect_err(&format!("SVG bypass vector `{name}` must be rejected"));
        assert_eq!(
            err.code(),
            StorageErrorCode::StorageInvalidMime,
            "vector `{name}` expected StorageInvalidMime, got {err:?}"
        );
    }

    // 正向控制：标准静态矢量（含前置 <?xml?>、完整注释、本地梯度 url(#grad) 与本地片段 href="#sec"）必须放行。
    let safe_static_svg = br##"<?xml version="1.0" encoding="UTF-8"?>
<!-- safe static vector -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <defs>
    <linearGradient id="g1"><stop offset="0%" stop-color="#38bdf8"/></linearGradient>
  </defs>
  <a href="#g1"><circle cx="16" cy="16" r="14" fill="url(#g1)"/></a>
</svg>"##;
    let sniffed = mm3a_storage::blobs::sniff_and_validate_asset(safe_static_svg)
        .expect("safe static svg must pass");
    assert_eq!(sniffed.mime_type, "image/svg+xml");
}

#[test]
fn m04_sensitive_json_arrays_objects_blocked_on_write_and_sanitized_on_export() {
    let ws = TempWorkspace::new("m04-sensitive-json");
    let engine = StorageEngine::open(ws.paths()).expect("open storage");

    engine
        .upsert_ai_conversation(&AiConversation {
            id: "conv-m04".to_owned(),
            scene: AiScene::Diagnostics,
            title: "Acoustic review".to_owned(),
            provider_id: "offline".to_owned(),
            model_id: "rule".to_owned(),
            pinned: false,
            created_at: 100,
            updated_at: 100,
        })
        .expect("upsert conv");

    for (idx, payload) in [
        json!({ "Authorization": ["Basic dXNlcjpwYXNz"] }),
        json!({ "apiKey": { "raw": "custom-provider-key-xyz" } }),
        json!({ "nested": { "token": [123_456] } }),
    ]
    .into_iter()
    .enumerate()
    {
        let err = engine
            .append_ai_message(&AiMessage {
                id: format!("msg-leak-{idx}"),
                conversation_id: "conv-m04".to_owned(),
                role: AiMessageRole::Assistant,
                content: "normal acoustics".to_owned(),
                source: AiMessageSource::RemoteLlm,
                structured_json: Some(payload),
                created_at: 110 + i64::try_from(idx).unwrap_or(0),
            })
            .expect_err("non-string payload under sensitive key must be blocked");
        assert_eq!(err.code(), StorageErrorCode::StorageSecretLeakBlocked);
    }

    // 模拟历史库中残留未拦截的敏感数组消息与含空 sensitive 键的普通消息，验证导出过滤 + 纵深清洗。
    {
        let conn = rusqlite::Connection::open(ws.paths().db_path()).expect("open raw sqlite");
        conn.execute(
            "INSERT INTO ai_messages (id, conversation_id, role, content, structured_json, created_at) \
             VALUES (?1, 'conv-m04', 'assistant', 'legacy leak', ?2, 200)",
            rusqlite::params![
                "msg-legacy-leak",
                r#"{"Authorization":["Basic dXNlcjpwYXNz"]}"#
            ],
        )
        .expect("insert legacy leak row");
        conn.execute(
            "INSERT INTO ai_messages (id, conversation_id, role, content, structured_json, created_at) \
             VALUES (?1, 'conv-m04', 'assistant', 'benign note', ?2, 201)",
            rusqlite::params!["msg-benign", r#"{"summary":"ok","apiKey":null}"#],
        )
        .expect("insert benign row");
    }

    let bundle = engine
        .export_bundle("0.3.0", "2026-01-01T00:00:00Z", None)
        .expect("export bundle");
    let conv = bundle
        .ai_conversations
        .iter()
        .find(|c| c.conversation.id == "conv-m04")
        .expect("find conv");
    assert_eq!(conv.messages.len(), 1);
    assert_eq!(conv.messages[0].id, "msg-benign");
    let exported_json = conv.messages[0]
        .structured_json
        .as_ref()
        .expect("structured json present");
    assert_eq!(exported_json.get("summary"), Some(&json!("ok")));
    assert!(
        exported_json.get("apiKey").is_none(),
        "export 纵深清洗必须剔除敏感键名"
    );
}

#[cfg(unix)]
#[test]
fn l02_blob_backend_rejects_symlinks_on_read_and_write() {
    use std::os::unix::fs::symlink;

    let ws = TempWorkspace::new("l02-blob-symlink");
    let engine = StorageEngine::open(ws.paths()).expect("open storage");

    let target_file = ws.root().join("outside-secret.txt");
    fs::write(&target_file, b"outside-secret").expect("write outside target");

    // 1. 读路径：将已提交资产物理文件替换为符号链接，read_blob_bytes 必须返回 UnsafePath。
    let png_a = minimal_png_bytes(61);
    let meta_a = engine
        .put_blob("sym-read", BlobPurpose::CustomThemeBg, &png_a, 100)
        .expect("put valid blob");
    let disk_a = ws.paths().blobs_dir().join(&meta_a.rel_path);
    fs::remove_file(&disk_a).expect("remove real blob");
    symlink(&target_file, &disk_a).expect("plant read symlink");

    let read_err = engine
        .read_blob_bytes("sym-read")
        .expect_err("symlink blob must be rejected on read");
    assert_eq!(read_err.code(), StorageErrorCode::StoragePathUnsafe);

    // 2. 写路径：预先在目标 rel_path 放置符号链接，put_blob 必须拒绝而非跟随覆盖。
    let png_b = minimal_png_bytes(62);
    let sha_b = compute_sha256_hex(&png_b);
    let disk_b = ws.paths().blobs_dir().join(format!("{sha_b}.png"));
    symlink(&target_file, &disk_b).expect("plant write symlink");

    let write_err = engine
        .put_blob("sym-write", BlobPurpose::CustomThemeBg, &png_b, 101)
        .expect_err("symlink blob target must be rejected on write");
    assert_eq!(write_err.code(), StorageErrorCode::StoragePathUnsafe);
    assert_eq!(
        fs::read(&target_file).expect("outside target untouched"),
        b"outside-secret"
    );
}
