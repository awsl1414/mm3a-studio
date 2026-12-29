//! 基于 `tokio::net::TcpListener` 的离线 HTTP 契约测试（零外部 mock 依赖）。

#![cfg(feature = "client")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mm3a_community::{
    AccountLoginRequest, AccountSessionTokens, CommunityClient, CommunityClientConfig,
    CommunityCommentCreateRequest, CommunityError, CommunityPeqBand, CommunityPeqConfig,
    CommunityRegion, DEFAULT_USER_AGENT, EXPECTED_MM3A_FOT_SIZE_BYTES, MISLABELED_122_SIZE_BYTES,
    MISLABELED_122_UUID, PeqListQuery,
};
use mm3a_protocol::FilterType;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: String,
}

struct StubResponse {
    status: u16,
    reason: &'static str,
    headers: Vec<(&'static str, String)>,
    body: String,
}

impl StubResponse {
    fn json(status: u16, body: impl Into<String>) -> Self {
        let reason = match status {
            200 => "OK",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            429 => "Too Many Requests",
            500 => "Internal Server Error",
            _ => "Status",
        };
        Self {
            status,
            reason,
            headers: vec![("content-type", "application/json".to_owned())],
            body: body.into(),
        }
    }
}

async fn spawn_stub_server<F>(handler: F) -> (String, Arc<Mutex<Vec<RecordedRequest>>>)
where
    F: Fn(&RecordedRequest) -> StubResponse + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("应能绑定本地临时端口");
    let addr = listener.local_addr().expect("应能读取监听地址");
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let recorded_clone = Arc::clone(&recorded);
    let handler = Arc::new(handler);

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let recorded = Arc::clone(&recorded_clone);
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut buf = Vec::with_capacity(4096);
                let mut tmp = [0_u8; 2048];
                let header_end = loop {
                    let Ok(n) = stream.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };

                let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                let mut lines = head.lines();
                let req_line = lines.next().unwrap_or_default();
                let mut parts = req_line.split_whitespace();
                let method = parts.next().unwrap_or_default().to_owned();
                let target = parts.next().unwrap_or_default().to_owned();

                let mut headers = HashMap::new();
                let mut content_length = 0_usize;
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val = v.trim().to_owned();
                        if key == "content-length" {
                            content_length = val.parse().unwrap_or(0);
                        }
                        headers.insert(key, val);
                    }
                }

                let mut body_bytes = buf[header_end..].to_vec();
                while body_bytes.len() < content_length {
                    let Ok(n) = stream.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    body_bytes.extend_from_slice(&tmp[..n]);
                }
                body_bytes.truncate(content_length);

                let req = RecordedRequest {
                    method,
                    target,
                    headers,
                    body: String::from_utf8_lossy(&body_bytes).into_owned(),
                };
                if let Ok(mut guard) = recorded.lock() {
                    guard.push(req.clone());
                }

                let rsp = handler(&req);
                let mut raw = format!(
                    "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    rsp.status,
                    rsp.reason,
                    rsp.body.len()
                );
                for (k, v) in rsp.headers {
                    use std::fmt::Write as _;
                    let _ = write!(raw, "{k}: {v}\r\n");
                }
                raw.push_str("\r\n");
                raw.push_str(&rsp.body);
                let _ = stream.write_all(raw.as_bytes()).await;
            });
        }
    });

    (format!("http://{addr}"), recorded)
}

fn now_unix_sec() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn peq_and_patch_endpoints_match_openapi_methods_paths_and_headers() {
    let (base, recorded) = spawn_stub_server(|req| match (req.method.as_str(), req.target.as_str())
    {
        ("GET", t) if t.starts_with("/api/v2/peq-configs/all?") => StubResponse::json(
            200,
            r#"{"list":[{"id":"p1","name":"Flat","bands":[{"freqHz":100,"q":1.0,"gainDb":-1.0,"filterType":"peak"}],"preGainDb":-1.0}],"total":1}"#,
        ),
        ("GET", "/api/v2/peq-configs/p1") => StubResponse::json(
            200,
            r#"{"id":"p1","name":"Flat","bands":[],"preGainDb":-2.0}"#,
        ),
        ("GET", "/api/v2/peq-configs/mine" | "/api/v2/peq-config-favorites/list") => {
            StubResponse::json(200, r#"{"list":[],"total":0}"#)
        }
        ("POST", "/api/v2/peq-configs" | "/api/v2/peq-config-comments")
        | ("DELETE", "/api/v2/peq-configs/p1")
        | (
            "PATCH",
            "/api/v2/peq-configs/p1/addLike"
            | "/api/v2/peq-configs/p1/cancelLike"
            | "/api/v2/peq-configs/p1/addFavorite"
            | "/api/v2/peq-configs/p1/cancelFavorite"
            | "/api/v2/peq-configs/p1/addDownloadCount",
        ) => StubResponse::json(200, r#"{"code":0,"message":"ok","data":{}}"#),
        ("GET", t) if t.starts_with("/api/v2/peq-config-comments/all?peqConfigId=p1") => {
            StubResponse::json(200, r#"{"code":0,"data":[]}"#)
        }
        (
            "GET",
            "/api/v2/peq-config-tags/list"
            | "/api/v2/peq-config-tags/typelist"
            | "/api/v2/headphone-models/list"
            | "/api/v2/refresponse/list"
            | "/api/v1/responselib/all",
        ) => StubResponse::json(200, r#"{"code":0,"data":[]}"#),
        _ => StubResponse::json(404, r#"{"message":"not found"}"#),
    })
    .await;

    let client = CommunityClient::with_base_urls(&base, &base).expect("客户端应构建成功");
    client
        .set_session(AccountSessionTokens {
            access_token: "tok_test_valid".to_owned(),
            refresh_token: "rt_test_valid".to_owned(),
            expires_at_unix_sec: now_unix_sec() + 3_600,
        })
        .await;

    let page = client
        .list_peq_configs(&PeqListQuery {
            page: Some(1),
            page_size: Some(20),
            keyword: Some("monitor".to_owned()),
            model: Some("MM3A".to_owned()),
            tag_id: Some("t1".to_owned()),
        })
        .await
        .expect("list_peq_configs 应成功");
    assert_eq!(page.total, 1);
    assert_eq!(page.list[0].bands[0].filter_type, FilterType::Peaking);

    let detail = client
        .get_peq_config("p1")
        .await
        .expect("get_peq_config 应成功");
    assert_eq!(detail.id, "p1");

    client.list_my_peq_configs().await.expect("mine 应成功");
    let cfg = CommunityPeqConfig {
        id: "p1".to_owned(),
        product_uuid: String::new(),
        title: "Flat".to_owned(),
        description: String::new(),
        author_name: "tester".to_owned(),
        tags: Vec::new(),
        pre_gain_db: -1.0,
        bands: vec![CommunityPeqBand {
            freq_hz: 1_000,
            q: 1.0,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        }],
        likes_count: 0,
        favorites_count: 0,
        comments_count: 0,
    };
    client.create_peq_config(&cfg).await.expect("create 应成功");
    client.delete_peq_config("p1").await.expect("delete 应成功");
    client.add_peq_like("p1").await.expect("addLike 应成功");
    client
        .cancel_peq_like("p1")
        .await
        .expect("cancelLike 应成功");
    client
        .add_peq_favorite("p1")
        .await
        .expect("addFavorite 应成功");
    client
        .cancel_peq_favorite("p1")
        .await
        .expect("cancelFavorite 应成功");
    client
        .add_peq_download_count("p1")
        .await
        .expect("addDownloadCount 应成功");
    client.list_peq_favorites().await.expect("favorites 应成功");
    client
        .list_peq_comments("p1")
        .await
        .expect("list comments 应成功");
    client
        .create_peq_comment(&CommunityCommentCreateRequest {
            peq_config_id: "p1".to_owned(),
            content: "听感通透".to_owned(),
        })
        .await
        .expect("create comment 应成功");
    client.list_peq_tags().await.expect("tags 应成功");
    client.list_peq_tag_types().await.expect("tag types 应成功");
    client.list_device_models().await.expect("models 应成功");
    client
        .list_reference_responses()
        .await
        .expect("refresponse 应成功");
    client
        .list_response_library()
        .await
        .expect("responselib 应成功");

    let reqs = recorded.lock().expect("锁不应损坏").clone();
    assert!(reqs.iter().all(|r| {
        r.headers
            .get("user-agent")
            .is_some_and(|ua| ua == DEFAULT_USER_AGENT)
    }));
    let authed_paths = [
        ("GET", "/api/v2/peq-configs/mine"),
        ("POST", "/api/v2/peq-configs"),
        ("DELETE", "/api/v2/peq-configs/p1"),
        ("PATCH", "/api/v2/peq-configs/p1/addLike"),
        ("PATCH", "/api/v2/peq-configs/p1/cancelLike"),
        ("PATCH", "/api/v2/peq-configs/p1/addFavorite"),
        ("PATCH", "/api/v2/peq-configs/p1/cancelFavorite"),
        ("GET", "/api/v2/peq-config-favorites/list"),
        ("POST", "/api/v2/peq-config-comments"),
    ];
    for (method, path) in authed_paths {
        let found = reqs
            .iter()
            .find(|r| r.method == method && r.target == path)
            .unwrap_or_else(|| panic!("未记录预期请求 {method} {path}"));
        assert_eq!(
            found.headers.get("authorization").map(String::as_str),
            Some("Bearer tok_test_valid")
        );
    }

    // 路径遍历拦截验证
    let bad_id = client.get_peq_config("../admin").await;
    assert!(matches!(
        bad_id,
        Err(CommunityError::InvalidPathSegment { .. })
    ));
}

#[tokio::test]
async fn login_uses_region_path_and_concurrent_auto_refresh_hits_server_once() {
    let refresh_hits = Arc::new(Mutex::new(0_usize));
    let refresh_hits_srv = Arc::clone(&refresh_hits);

    let (base, recorded) = spawn_stub_server(move |req| {
        match (req.method.as_str(), req.target.as_str()) {
            ("POST", "/api/v2/account/login") => StubResponse::json(
                200,
                format!(
                    r#"{{"code":0,"data":{{"accessToken":"cn_acc","refreshToken":"cn_ref","expiresAtUnixSec":{}}}}}"#,
                    now_unix_sec() + 120
                ),
            ),
            ("POST", "/api/v2/account/global/login") => StubResponse::json(
                200,
                format!(
                    r#"{{"code":0,"data":{{"accessToken":"gl_acc","refreshToken":"gl_ref","expiresAtUnixSec":{}}}}}"#,
                    now_unix_sec() + 3_600
                ),
            ),
            ("POST", "/api/v2/account/refresh") => {
                if let Ok(mut n) = refresh_hits_srv.lock() {
                    *n += 1;
                }
                std::thread::sleep(Duration::from_millis(40));
                StubResponse::json(
                    200,
                    format!(
                        r#"{{"code":0,"data":{{"accessToken":"refreshed_acc","refreshToken":"refreshed_ref","expiresAtUnixSec":{}}}}}"#,
                        now_unix_sec() + 3_600
                    ),
                )
            }
            ("GET", "/api/v2/account/mine") => {
                if req.headers.get("authorization").map(String::as_str)
                    == Some("Bearer refreshed_acc")
                {
                    StubResponse::json(200, r#"{"code":0,"data":{"nickname":"tester"}}"#)
                } else {
                    StubResponse::json(401, r#"{"message":"token expired"}"#)
                }
            }
            _ => StubResponse::json(404, r#"{"message":"not found"}"#),
        }
    })
    .await;

    let cn_client = CommunityClient::with_base_urls(&base, &base).expect("CN 客户端构建失败");
    let tokens = cn_client
        .login(&AccountLoginRequest {
            account: "user@example.invalid".to_owned(),
            password: "secret".to_owned(),
        })
        .await
        .expect("CN 登录应成功");
    assert!(!format!("{tokens:?}").contains("cn_acc"));

    // 6 个并发请求均在距过期 < 300s 时触发，refresh 接口必须只命中 1 次。
    let mut tasks = Vec::new();
    for _ in 0..6 {
        let c = cn_client.clone();
        tasks.push(tokio::spawn(async move { c.get_mine().await }));
    }
    for task in tasks {
        let res = task.await.expect("任务不应 panic");
        assert!(res.is_ok(), "并发刷新后 get_mine 应全部成功：{res:?}");
    }
    assert_eq!(*refresh_hits.lock().expect("锁不应损坏"), 1);

    // 验证 Global 区域走 /api/v2/account/global/login。
    let mut gl_cfg = CommunityClientConfig::for_region(CommunityRegion::Global);
    gl_cfg.community_api_base = Some(base.clone());
    gl_cfg.catalog_api_base = Some(base);
    let gl_client = CommunityClient::with_config(gl_cfg).expect("Global 客户端构建失败");
    gl_client
        .login(&AccountLoginRequest {
            account: "user@example.invalid".to_owned(),
            password: "secret".to_owned(),
        })
        .await
        .expect("Global 登录应成功");

    let reqs = recorded.lock().expect("锁不应损坏");
    assert!(
        reqs.iter()
            .any(|r| r.method == "POST" && r.target == "/api/v2/account/global/login")
    );
    let refresh_req = reqs
        .iter()
        .find(|r| r.method == "POST" && r.target == "/api/v2/account/refresh")
        .expect("应记录刷新请求");
    assert!(refresh_req.body.contains("cn_ref"));
}

#[tokio::test]
async fn ota_configs_all_enforces_e10_filter_and_maps_http_errors() {
    let (base, _recorded) = spawn_stub_server(|req| match req.target.as_str() {
        "/api/v1/ota-configs/all" => StubResponse::json(
            200,
            format!(
                r#"[
                    {{"uuid":"ok-125","name":"MM3A 1.2.5","version":"1.2.5","file":"ota-config-file/ok.fot","sizeBytes":{EXPECTED_MM3A_FOT_SIZE_BYTES}}},
                    {{"uuid":"{MISLABELED_122_UUID}","name":"MM3A","version":"1.2.2","file":"ota-config-file/JKyA4194V462DruyI36F6.bin","sizeBytes":{MISLABELED_122_SIZE_BYTES}}}
                ]"#
            ),
        ),
        "/api/v1/products/all" => StubResponse::json(500, r#"{"message":"upstream boom"}"#),
        "/api/v2/peq-configs/401" => StubResponse::json(401, r#"{"message":"unauthorized"}"#),
        "/api/v2/peq-configs/429" => StubResponse {
            status: 429,
            reason: "Too Many Requests",
            headers: vec![
                ("content-type", "application/json".to_owned()),
                ("retry-after", "12".to_owned()),
            ],
            body: r#"{"message":"slow down"}"#.to_owned(),
        },
        "/api/v2/peq-configs/badjson" => StubResponse::json(200, "{not-valid-json"),
        _ => StubResponse::json(404, r#"{"message":"missing"}"#),
    })
    .await;

    let client = CommunityClient::with_base_urls(&base, &base).expect("客户端应构建成功");

    let ota = client
        .fetch_mm3a_ota_releases()
        .await
        .expect("OTA 发现应成功");
    assert_eq!(ota.accepted.len(), 1);
    assert_eq!(ota.accepted[0].version, "1.2.5");
    assert_eq!(ota.rejected_mislabeled.len(), 1);
    assert_eq!(ota.rejected_mislabeled[0].uuid, MISLABELED_122_UUID);

    assert!(matches!(
        client.list_products().await,
        Err(CommunityError::ServerError { status: 500, .. })
    ));
    assert!(matches!(
        client.get_peq_config("401").await,
        Err(CommunityError::Unauthorized { .. })
    ));
    assert!(matches!(
        client.get_peq_config("429").await,
        Err(CommunityError::RateLimited {
            retry_after_secs: Some(12),
            ..
        })
    ));
    assert!(matches!(
        client.get_peq_config("badjson").await,
        Err(CommunityError::Decode { .. })
    ));
    assert!(matches!(
        client.get_peq_config("404").await,
        Err(CommunityError::NotFound { .. })
    ));
}

#[tokio::test]
async fn maps_request_timeout_error() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("应能绑定本地临时端口");
    let addr = listener.local_addr().expect("应能读取监听地址");
    tokio::spawn(async move {
        if let Ok((_stream, _)) = listener.accept().await {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    });

    let base = format!("http://{addr}");
    let mut cfg = CommunityClientConfig::for_region(CommunityRegion::Cn);
    cfg.community_api_base = Some(base.clone());
    cfg.catalog_api_base = Some(base);
    cfg.timeout = Duration::from_millis(120);
    let client = CommunityClient::with_config(cfg).expect("超时配置客户端应构建成功");

    let err = client.get_peq_config("slow").await;
    assert!(
        matches!(err, Err(CommunityError::Timeout { .. })),
        "{err:?}"
    );
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn auth_session_lifecycle_persists_restores_cas_refreshes_and_deletes_credentials() {
    use mm3a_community::{
        AuthSessionManager, CREDENTIALS_FILE_NAME, CredentialStore, IsolatedFileCredentialStore,
        REDACTED_MARKER,
    };

    let refresh_hits = Arc::new(Mutex::new(0_usize));
    let refresh_hits_srv = Arc::clone(&refresh_hits);

    let (base, recorded) = spawn_stub_server(move |req| {
        match (req.method.as_str(), req.target.as_str()) {
            ("POST", "/api/v2/account/login") => StubResponse::json(
                200,
                format!(
                    r#"{{"code":0,"data":{{"accessToken":"init_acc_secret","refreshToken":"init_ref_secret","expiresAtUnixSec":{}}}}}"#,
                    now_unix_sec() + 120
                ),
            ),
            ("POST", "/api/v2/account/refresh") => {
                if let Ok(mut n) = refresh_hits_srv.lock() {
                    *n += 1;
                }
                std::thread::sleep(Duration::from_millis(30));
                StubResponse::json(
                    200,
                    format!(
                        r#"{{"code":0,"data":{{"accessToken":"next_acc_secret","refreshToken":"next_ref_secret","expiresAtUnixSec":{}}}}}"#,
                        now_unix_sec() + 7_200
                    ),
                )
            }
            ("GET", "/api/v2/account/mine") => {
                if req.headers.get("authorization").map(String::as_str)
                    == Some("Bearer next_acc_secret")
                {
                    StubResponse::json(200, r#"{"code":0,"data":{"nickname":"studio-user"}}"#)
                } else {
                    StubResponse::json(401, r#"{"message":"expired"}"#)
                }
            }
            ("POST", "/api/v2/account/logout") => {
                StubResponse::json(200, r#"{"code":0,"data":{}}"#)
            }
            _ => StubResponse::json(404, r#"{"message":"not found"}"#),
        }
    })
    .await;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let cred_dir =
        std::env::temp_dir().join(format!("mm3a-e2e-cred-{}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cred_dir);
    let file_store = Arc::new(IsolatedFileCredentialStore::new(&cred_dir));

    // 1. 登录并落盘。
    let client_1 = CommunityClient::with_base_urls(&base, &base)
        .expect("构建客户端 1 失败")
        .with_credential_store(Arc::clone(&file_store) as Arc<dyn CredentialStore>);
    let tokens = client_1
        .login(&AccountLoginRequest {
            account: "alice@example.invalid".to_owned(),
            password: "super-password-xyz".to_owned(),
        })
        .await
        .expect("登录应成功");
    let tokens_dbg = format!("{tokens:?}");
    assert!(!tokens_dbg.contains("init_acc_secret"));
    assert!(!tokens_dbg.contains("init_ref_secret"));
    assert!(tokens_dbg.contains(REDACTED_MARKER));

    let cred_path = cred_dir.join(CREDENTIALS_FILE_NAME);
    assert!(cred_path.exists(), "登录后必须持久化至隔离凭据文件");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&cred_path)
            .expect("读取凭据文件元数据")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "凭据文件权限必须严格等于 0600");
    }

    // 2. 模拟应用重启：新建客户端并从隔离凭据文件恢复。
    let client_2 = CommunityClient::with_base_urls(&base, &base)
        .expect("构建客户端 2 失败")
        .with_credential_store(Arc::new(IsolatedFileCredentialStore::new(&cred_dir)));
    let restored = client_2
        .restore_session()
        .await
        .expect("恢复会话不应报错")
        .expect("应恢复已登录凭据");
    assert_eq!(restored.access_token, "init_acc_secret");
    assert_eq!(
        client_2.auth_manager().account_hint().await.as_deref(),
        Some("al***@example.invalid")
    );
    assert!(!format!("{:?}", client_2.auth_manager()).contains("init_acc_secret"));

    // 3. 距过期不足 300 s 时发起 6 个并发请求：仅刷新 1 次并将新令牌原子回写磁盘。
    let mut handles = Vec::new();
    for _ in 0..6 {
        let c = client_2.clone();
        handles.push(tokio::spawn(async move { c.get_mine().await }));
    }
    for h in handles {
        let res = h.await.expect("任务不应 panic");
        assert!(res.is_ok(), "并发刷新后请求应全部成功：{res:?}");
    }
    assert_eq!(*refresh_hits.lock().expect("锁不应损坏"), 1);

    // 4. 再次模拟重启，确认持久化的是刷新后的新令牌而非旧令牌。
    let mgr_after_restart = AuthSessionManager::with_credential_store(
        CommunityRegion::Cn,
        Arc::new(IsolatedFileCredentialStore::new(&cred_dir)),
    );
    let persisted_after_refresh = mgr_after_restart
        .restore_from_store()
        .await
        .expect("重启恢复不应报错")
        .expect("磁盘应保存刷新后的新令牌");
    assert_eq!(persisted_after_refresh.access_token, "next_acc_secret");
    assert_eq!(persisted_after_refresh.refresh_token, "next_ref_secret");

    // 5. 登出彻底清除内存会话与磁盘凭据文件。
    client_2.logout().await.expect("登出应成功");
    assert!(client_2.auth_manager().current().await.is_none());
    assert!(!cred_path.exists(), "登出后必须删除持久化凭据文件");

    let reqs = recorded.lock().expect("锁不应损坏");
    assert!(
        reqs.iter()
            .any(|r| r.method == "POST" && r.target == "/api/v2/account/logout")
    );

    let _ = std::fs::remove_dir_all(&cred_dir);
}

#[tokio::test]
async fn community_peq_search_detail_engage_sanitize_and_target_curve_end_to_end() {
    use mm3a_community::{SpeakerTargetCurveId, sanitize_community_peq_strict};

    let (base, recorded) = spawn_stub_server(|req| {
        match (req.method.as_str(), req.target.as_str()) {
            ("GET", t) if t.starts_with("/api/v2/peq-configs/all?") => StubResponse::json(
                200,
                r#"{"list":[{"id":"peq-hot","name":"Hot Vocal","deviceModel":"MD-SP-007","preGainDb":3.5,"bands":[{"freqHz":1500,"q":1.4,"gainDb":2.0,"filterType":"peak"}]}],"total":1}"#,
            ),
            ("GET", "/api/v2/peq-configs/peq-hot") => StubResponse::json(
                200,
                r#"{"id":"peq-hot","name":"Hot Vocal","deviceModel":"MD-SP-007","preGainDb":3.5,"bands":[{"freqHz":1500,"q":1.4,"gainDb":2.0,"filterType":"peak"}]}"#,
            ),
            ("PATCH", "/api/v2/peq-configs/peq-hot/addLike" | "/api/v2/peq-configs/peq-hot/addFavorite") => {
                StubResponse::json(200, r#"{"code":0,"message":"ok","data":{}}"#)
            }
            ("GET", "/targets/monitor.txt") => StubResponse {
                status: 200,
                reason: "OK",
                headers: vec![("content-type", "text/plain".to_owned())],
                body: "# Monitor target\n20.0\t0.0\n1000.0\t0.0\n20000.0\t-1.5\n".to_owned(),
            },
            _ => StubResponse::json(404, r#"{"message":"not found"}"#),
        }
    })
    .await;

    let mut cfg = CommunityClientConfig::for_region(CommunityRegion::Cn);
    cfg.community_api_base = Some(base.clone());
    cfg.catalog_api_base = Some(base.clone());
    cfg.cdn_base = Some(base);
    let client = CommunityClient::with_config(cfg).expect("客户端应构建成功");
    client
        .set_session(AccountSessionTokens {
            access_token: "engage_tok".to_owned(),
            refresh_token: "engage_ref".to_owned(),
            expires_at_unix_sec: now_unix_sec() + 3_600,
        })
        .await;

    let page = client
        .list_peq_configs(&PeqListQuery {
            keyword: Some("Vocal".to_owned()),
            model: Some("MD-SP-007".to_owned()),
            ..PeqListQuery::default()
        })
        .await
        .expect("搜索应成功");
    assert_eq!(page.total, 1);
    let id = &page.list[0].id;

    let (detail, sanitized) = client
        .fetch_and_sanitize_peq_config(id)
        .await
        .expect("详情与安全钳位应成功");
    assert!(sanitized.pre_gain_clamped);
    assert!((sanitized.pre_gain_db - 0.0).abs() < f32::EPSILON);
    assert_ne!(sanitized.warnings, Vec::<String>::new());

    // 严格模式必须直接拒绝正值 PRE_GAIN（勘误 E-07）。
    assert!(matches!(
        sanitize_community_peq_strict(&detail),
        Err(CommunityError::InvalidCommunityPeq { .. })
    ));

    client.add_peq_like(id).await.expect("点赞 PATCH 应成功");
    client
        .add_peq_favorite(id)
        .await
        .expect("收藏 PATCH 应成功");

    let curve = client
        .fetch_official_target_curve(SpeakerTargetCurveId::Monitor, "targets")
        .await
        .expect("拉取官方目标曲线 TSV 应成功");
    assert_eq!(curve.name, "Monitor");
    assert_eq!(curve.points.len(), 3);

    let reqs = recorded.lock().expect("锁不应损坏");
    assert!(
        reqs.iter()
            .any(|r| r.method == "PATCH" && r.target == "/api/v2/peq-configs/peq-hot/addLike")
    );
    assert!(
        reqs.iter()
            .any(|r| r.method == "PATCH" && r.target == "/api/v2/peq-configs/peq-hot/addFavorite")
    );
}

#[tokio::test]
async fn auth_manager_propagates_store_write_error_without_desyncing_memory() {
    use mm3a_community::{AuthSessionManager, CredentialStore, StoredRegionCredentials};

    struct FailingSaveStore;
    impl CredentialStore for FailingSaveStore {
        fn load(
            &self,
            _region: CommunityRegion,
        ) -> Result<Option<StoredRegionCredentials>, CommunityError> {
            Ok(None)
        }
        fn save(&self, _creds: &StoredRegionCredentials) -> Result<(), CommunityError> {
            Err(CommunityError::CredentialStore {
                operation: "save",
                message: "模拟磁盘只读".to_owned(),
            })
        }
        fn delete(&self, _region: CommunityRegion) -> Result<(), CommunityError> {
            Ok(())
        }
        fn list_regions(&self) -> Result<Vec<CommunityRegion>, CommunityError> {
            Ok(Vec::new())
        }
    }

    let mgr = AuthSessionManager::with_credential_store_and_session(
        CommunityRegion::Cn,
        Some(AccountSessionTokens {
            access_token: "old_acc".to_owned(),
            refresh_token: "old_ref".to_owned(),
            expires_at_unix_sec: 1_000,
        }),
        Arc::new(FailingSaveStore),
    );

    let persist_err = mgr
        .persist_session(
            AccountSessionTokens {
                access_token: "new_acc".to_owned(),
                refresh_token: "new_ref".to_owned(),
                expires_at_unix_sec: 2_000,
            },
            None,
        )
        .await;
    assert!(matches!(
        persist_err,
        Err(CommunityError::CredentialStore { .. })
    ));
    // 落盘失败后，内存态必须仍维持旧令牌，绝不发生内存/磁盘分叉。
    assert_eq!(
        mgr.current().await.expect("旧会话仍在").access_token,
        "old_acc"
    );

    let cas_err = mgr
        .compare_and_swap(
            "old_ref",
            AccountSessionTokens {
                access_token: "refreshed_acc".to_owned(),
                refresh_token: "refreshed_ref".to_owned(),
                expires_at_unix_sec: 5_000,
            },
        )
        .await;
    assert!(matches!(
        cas_err,
        Err(CommunityError::CredentialStore { .. })
    ));
    assert_eq!(
        mgr.current()
            .await
            .expect("CAS 失败后旧会话仍在")
            .refresh_token,
        "old_ref"
    );
}
