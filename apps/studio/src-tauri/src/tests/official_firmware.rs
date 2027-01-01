//! 全端官方固件自动下载、SHA-256 门禁校验、本地缓存命中与官方新版感知端到端测试。

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::fixtures::*;
use super::harness::*;
use crate::dto::{DetectedFotProfile, OtaTargetProfile};
use crate::dto_official_firmware::PrepareOfficialFirmwareRequest;
use crate::error::ErrorCode;
use crate::services::official_firmware::{is_semver_greater, parse_firmware_version};
use crate::state::StudioState;

struct StubOtaServer {
    base_url: String,
    catalog_hits: Arc<AtomicUsize>,
    file_hits: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for StubOtaServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn spawn_stub_ota_server(
    catalog_json: String,
    files: HashMap<String, Vec<u8>>,
) -> StubOtaServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base_url = format!("http://{addr}");
    let catalog_hits = Arc::new(AtomicUsize::new(0));
    let file_hits = Arc::new(AtomicUsize::new(0));
    let c_hits = Arc::clone(&catalog_hits);
    let f_hits = Arc::clone(&file_hits);

    let task = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let catalog_body = catalog_json.clone();
            let file_map = files.clone();
            let c_counter = Arc::clone(&c_hits);
            let f_counter = Arc::clone(&f_hits);
            tokio::spawn(async move {
                let mut buf = [0_u8; 4096];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/");

                let (status, content_type, body) = if path.starts_with("/api/v1/ota-configs/all") {
                    c_counter.fetch_add(1, Ordering::SeqCst);
                    ("200 OK", "application/json", catalog_body.into_bytes())
                } else if let Some(bytes) = file_map.get(path) {
                    f_counter.fetch_add(1, Ordering::SeqCst);
                    ("200 OK", "application/octet-stream", bytes.clone())
                } else {
                    ("404 Not Found", "text/plain", b"not found".to_vec())
                };

                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(&body).await;
                let _ = socket.shutdown().await;
            });
        }
    });

    StubOtaServer {
        base_url,
        catalog_hits,
        file_hits,
        task,
    }
}

#[test]
fn firmware_semver_parsing_and_comparison() {
    assert!(parse_firmware_version("1.2.5").is_some());
    assert!(parse_firmware_version("v1.2.6").is_some());
    assert!(parse_firmware_version("1.3").is_some());
    assert!(parse_firmware_version("not-a-version").is_none());

    assert!(is_semver_greater("1.2.6", "1.2.5"));
    assert!(is_semver_greater("v1.3", "1.2.5"));
    assert!(is_semver_greater("2.0.0", "1.9.9"));
    assert!(!is_semver_greater("1.2.5", "1.2.5"));
    assert!(!is_semver_greater("1.2.4", "1.2.5"));
    assert!(!is_semver_greater("invalid", "1.2.5"));
}

#[tokio::test]
async fn prepare_official_firmware_rejects_tampered_125_and_tracks_newer_official_version() {
    let tmp_dir = unique_temp_dir("auto-fot-tampered");
    let synthetic = build_synthetic_stock_fot_for_tests();
    let catalog = serde_json::json!({
        "code": 0,
        "data": [
            {
                "uuid": "54d58cd1-e5a6-4b11-94e8-8cf61923d4f3",
                "name": "MM3A 1.2.5",
                "version": "1.2.5",
                "file": "/ota-config-file/mm3a-125.fot",
                "desc": "Stock 1.2.5",
                "status": 1,
                "sizeBytes": mm3a_fot::FOT_SIZE
            },
            {
                "uuid": "11111111-2222-3333-4444-555555555555",
                "name": "MM3A 1.2.6",
                "version": "1.2.6",
                "file": "/ota-config-file/mm3a-126.fot",
                "desc": "Newer official 1.2.6",
                "status": 1,
                "sizeBytes": mm3a_fot::FOT_SIZE
            }
        ]
    })
    .to_string();

    let mut files = HashMap::new();
    files.insert(
        "/ota-config-file/mm3a-125.fot".to_owned(),
        synthetic.clone(),
    );
    files.insert("/ota-config-file/mm3a-126.fot".to_owned(), synthetic);
    let server = spawn_stub_ota_server(catalog, files).await;

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        server.base_url.clone(),
    )
    .with_firmware_dir(tmp_dir.clone());

    // 1. 若官方 1.2.5 SHA-256 不匹配，必须硬拦截且禁止写入缓存或打补丁
    let err = state
        .prepare_official_firmware(PrepareOfficialFirmwareRequest {
            target_profile: OtaTargetProfile::V2Full,
            xres_silent_pack: false,
            force_redownload: false,
            prefer_latest_stock: false,
        })
        .await
        .unwrap_err();
    assert_eq!(
        err.code,
        ErrorCode::FotValidationFailed,
        "unexpected err: {err:?}"
    );
    assert_eq!(error_reason(&err), Some("baseline_version_mismatch"));
    assert!(
        err.message.contains("官方 1.2.5 基线校验不匹配"),
        "错误文案应清晰说明安全暂停原因：{}",
        err.message
    );
    assert!(!tmp_dir.join("official").join("MM3A-1.2.5.fot").exists());
    assert!(
        !tmp_dir
            .join("patched")
            .join("MM3A-1.2.5-v2-full.fot")
            .exists()
    );

    // 2. 即便 1.2.5 校验失败，探测到的 1.2.6 官方新版信息也应被正确记录
    let cache_status = state.get_official_firmware_cache_status().await.unwrap();
    assert!(!cache_status.has_cached_baseline);
    assert_eq!(cache_status.baseline_version, "1.2.5");
    assert_eq!(
        cache_status.latest_official_version.as_deref(),
        Some("1.2.6")
    );
    assert_eq!(
        cache_status.latest_official_desc.as_deref(),
        Some("Newer official 1.2.6")
    );
    assert!(cache_status.has_newer_official_version);

    // 3. 原厂档位显式 preferLatestStock 时可直接下载 1.2.6（不打补丁）
    let latest_stock = state
        .prepare_official_firmware(PrepareOfficialFirmwareRequest {
            target_profile: OtaTargetProfile::Stock125,
            xres_silent_pack: false,
            force_redownload: false,
            prefer_latest_stock: true,
        })
        .await
        .unwrap();
    assert!(!latest_stock.from_cache);
    assert_eq!(latest_stock.baseline_version, "1.2.6");
    assert!(latest_stock.has_newer_official_version);
    assert_eq!(
        latest_stock.inspect.detected_profile,
        DetectedFotProfile::Unknown
    );
    assert!(tmp_dir.join("official").join("MM3A-1.2.6.fot").is_file());

    // 4. 损坏的本地 1.2.5 缓存文件应被视为未缓存，不 panic
    std::fs::create_dir_all(tmp_dir.join("official")).unwrap();
    std::fs::write(tmp_dir.join("official").join("MM3A-1.2.5.fot"), b"corrupt").unwrap();
    let corrupt_status = state.get_official_firmware_cache_status().await.unwrap();
    assert!(!corrupt_status.has_cached_baseline);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn prepare_official_firmware_ignores_draft_and_non_mm3a_entries_and_serializes_concurrent_calls()
 {
    let tmp_dir = unique_temp_dir("auto-fot-draft-and-singleflight");
    let synthetic = build_synthetic_stock_fot_for_tests();
    let catalog = serde_json::json!({
        "code": 0,
        "data": [
            {
                "uuid": "54d58cd1-e5a6-4b11-94e8-8cf61923d4f3",
                "name": "MM3A 1.2.5",
                "version": "1.2.5",
                "file": "/ota-config-file/mm3a-125.fot",
                "desc": "Stock 1.2.5",
                "status": 1,
                "sizeBytes": mm3a_fot::FOT_SIZE
            },
            {
                "uuid": "draft-126",
                "name": "MM3A 1.2.6",
                "version": "1.2.6",
                "file": "/ota-config-file/mm3a-126-draft.fot",
                "desc": "Draft 1.2.6",
                "status": 0,
                "sizeBytes": mm3a_fot::FOT_SIZE
            },
            {
                "uuid": "empty-name-other-200",
                "name": "",
                "version": "2.0.0",
                "file": "/ota-config-file/other-200.fot",
                "desc": "Unrelated empty name",
                "status": 1,
                "sizeBytes": mm3a_fot::FOT_SIZE
            }
        ]
    })
    .to_string();

    let mut files = HashMap::new();
    files.insert("/ota-config-file/mm3a-125.fot".to_owned(), synthetic);
    let server = spawn_stub_ota_server(catalog, files).await;

    let state = Arc::new(
        StudioState::with_community_api_base(
            Arc::new(mm3a_community::InMemoryCredentialStore::new()),
            server.base_url.clone(),
        )
        .with_firmware_dir(tmp_dir.clone()),
    );

    let (r1, r2) = tokio::join!(
        state.prepare_official_firmware(PrepareOfficialFirmwareRequest {
            target_profile: OtaTargetProfile::V2Full,
            xres_silent_pack: false,
            force_redownload: false,
            prefer_latest_stock: false,
        }),
        state.prepare_official_firmware(PrepareOfficialFirmwareRequest {
            target_profile: OtaTargetProfile::V2Full,
            xres_silent_pack: false,
            force_redownload: false,
            prefer_latest_stock: false,
        })
    );
    assert!(r1.is_err());
    assert!(r2.is_err());

    let status = state.get_official_firmware_cache_status().await.unwrap();
    assert_eq!(status.latest_official_version.as_deref(), Some("1.2.5"));
    assert!(!status.has_newer_official_version);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn write_bytes_atomically_replaces_existing_file_cleanly() {
    let tmp_dir = unique_temp_dir("atomic-replace");
    let target = tmp_dir.join("MM3A-1.2.5.fot");
    crate::bridge::write_bytes_atomically(&target, b"first-version-bytes").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"first-version-bytes");
    crate::bridge::write_bytes_atomically(&target, b"second-version-payload").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"second-version-payload");
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn prepare_official_firmware_downloads_caches_hits_zero_network_and_locks_125() {
    let Some(official_125_path) = find_local_official_125_fot() else {
        return;
    };
    let official_bytes = std::fs::read(&official_125_path).unwrap();
    let tmp_dir = unique_temp_dir("auto-fot-happy");
    let catalog = serde_json::json!({
        "code": 0,
        "data": [
            {
                "uuid": "54d58cd1-e5a6-4b11-94e8-8cf61923d4f3",
                "name": "MM3A 1.2.5",
                "version": "1.2.5",
                "file": "/ota-config-file/mm3a-125.fot",
                "desc": "Stock 1.2.5",
                "status": 1,
                "sizeBytes": mm3a_fot::FOT_SIZE
            },
            {
                "uuid": "11111111-2222-3333-4444-555555555555",
                "name": "MM3A 1.2.6",
                "version": "1.2.6",
                "file": "/ota-config-file/mm3a-126.fot",
                "desc": "Future 1.2.6",
                "status": 1,
                "sizeBytes": mm3a_fot::FOT_SIZE
            }
        ]
    })
    .to_string();

    let mut files = HashMap::new();
    files.insert(
        "/ota-config-file/mm3a-125.fot".to_owned(),
        official_bytes.clone(),
    );
    files.insert(
        "/ota-config-file/mm3a-126.fot".to_owned(),
        build_synthetic_stock_fot_for_tests(),
    );
    let server = spawn_stub_ota_server(catalog, files).await;

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        server.base_url.clone(),
    )
    .with_firmware_dir(tmp_dir.clone());

    // 首次：下载 1.2.5（忽略 1.2.6 仍锁定 1.2.5 合成 v2-full）并标记 hasNewerOfficialVersion=true
    let first = state
        .prepare_official_firmware(PrepareOfficialFirmwareRequest {
            target_profile: OtaTargetProfile::V2Full,
            xres_silent_pack: false,
            force_redownload: false,
            prefer_latest_stock: false,
        })
        .await
        .unwrap();
    assert!(!first.from_cache);
    assert_eq!(first.baseline_version, "1.2.5");
    assert_eq!(first.inspect.file_name, "MM3A-1.2.5-v2-full.fot");
    assert_eq!(first.inspect.detected_profile, DetectedFotProfile::V2Full);
    assert_eq!(first.latest_official_version.as_deref(), Some("1.2.6"));
    assert!(first.has_newer_official_version);
    assert_eq!(server.catalog_hits.load(Ordering::SeqCst), 1);
    assert_eq!(server.file_hits.load(Ordering::SeqCst), 1);

    // 第二次（切换为 v2-lite）：命中本地缓存，0 网络请求！
    let second = state
        .prepare_official_firmware(PrepareOfficialFirmwareRequest {
            target_profile: OtaTargetProfile::V2Lite,
            xres_silent_pack: true,
            force_redownload: false,
            prefer_latest_stock: false,
        })
        .await
        .unwrap();
    assert!(second.from_cache);
    assert_eq!(second.inspect.file_name, "MM3A-1.2.5-v2-lite-silent.fot");
    assert_eq!(second.inspect.detected_profile, DetectedFotProfile::V2Lite);
    assert!(second.inspect.xres_silent_pack);
    assert!(second.has_newer_official_version);
    assert_eq!(server.catalog_hits.load(Ordering::SeqCst), 1);
    assert_eq!(server.file_hits.load(Ordering::SeqCst), 1);

    let cache_status = state.get_official_firmware_cache_status().await.unwrap();
    assert!(cache_status.has_cached_baseline);
    assert_eq!(
        cache_status.cached_baseline_size_bytes,
        Some(mm3a_fot::FOT_SIZE as u64)
    );

    // forceRedownload=true 绕过缓存重新请求
    let forced = state
        .prepare_official_firmware(PrepareOfficialFirmwareRequest {
            target_profile: OtaTargetProfile::V2Full,
            xres_silent_pack: false,
            force_redownload: true,
            prefer_latest_stock: false,
        })
        .await
        .unwrap();
    assert!(!forced.from_cache);
    assert_eq!(server.catalog_hits.load(Ordering::SeqCst), 2);
    assert_eq!(server.file_hits.load(Ordering::SeqCst), 2);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
