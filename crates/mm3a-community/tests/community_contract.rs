//! 基于 `tokio::net::TcpListener` 的离线 HTTP 契约测试（零外部 mock 依赖）。

#![cfg(feature = "client")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mm3a_community::{
    AccountLoginRequest, AccountSessionTokens, CommunityClient, CommunityClientConfig,
    CommunityCommentCreateRequest, CommunityError, CommunityPeqBand, CommunityPeqConfig,
    CommunityRegion, DEFAULT_USER_AGENT, EXPECTED_MM3A_FOT_SIZE_BYTES, MISLABELED_122_SIZE_BYTES,
    MISLABELED_122_UUID, PeqConfigType, PeqListQuery, PeqOrderType,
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
        ("GET", t) if t.starts_with("/api/v2/peq-config-comments/all?peqConfigUuid=p1") => {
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
            order_type: Some(PeqOrderType::Download),
            is_desc: Some(true),
            config_type: Some(PeqConfigType::Star),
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
        title: "Flat".to_owned(),
        author_name: "tester".to_owned(),
        pre_gain_db: -1.0,
        bands: vec![CommunityPeqBand {
            freq_hz: 1_000,
            q: 1.0,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        }],
        ..CommunityPeqConfig::default()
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
        .create_peq_comment(&CommunityCommentCreateRequest::single("p1", "听感通透", 5))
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

    // 验证 list_peq_configs 发送 pageIndex 与驼峰 productUuid（并将 "MM3A" 自动映射为真实 UUID）
    let list_req = reqs
        .iter()
        .find(|r| r.method == "GET" && r.target.starts_with("/api/v2/peq-configs/all?"))
        .expect("应记录 list_peq_configs 请求");
    assert!(
        list_req.target.contains("pageIndex=1"),
        "必须发送 pageIndex 而非 page：{}",
        list_req.target
    );
    assert!(
        !list_req.target.contains("?page=") && !list_req.target.contains("&page="),
        "严禁发送旧参数 page：{}",
        list_req.target
    );
    assert!(
        list_req.target.contains(&format!(
            "productUuid={}",
            mm3a_protocol::constants::MM3A_PRODUCT_UUID
        )),
        "必须发送驼峰 productUuid：{}",
        list_req.target
    );
    assert!(
        list_req.target.contains("title=monitor"),
        "必须发送官方 Hub 搜索参数 title：{}",
        list_req.target
    );
    assert!(
        list_req.target.contains("tagUuid=t1") && !list_req.target.contains("tagId="),
        "必须发送 tagUuid 而非会返回 400 的 tagId：{}",
        list_req.target
    );
    assert!(
        list_req.target.contains("orderType=DOWNLOAD") && list_req.target.contains("isDesc=true"),
        "必须发送服务端排序参数 orderType 与 isDesc：{}",
        list_req.target
    );
    assert!(
        list_req.target.contains("type=STAR"),
        "精选过滤必须发送 type=STAR：{}",
        list_req.target
    );

    let comment_post = reqs
        .iter()
        .find(|r| r.method == "POST" && r.target == "/api/v2/peq-config-comments")
        .expect("应记录 POST 评论请求");
    assert!(
        comment_post.body.contains("\"peqConfigUuid\":\"p1\"")
            && comment_post.body.contains("\"peqConfigComments\"")
            && comment_post.body.contains("\"comment\":\"听感通透\"")
            && comment_post.body.contains("\"score\":5"),
        "POST 评论体必须符合官方 Hub 契约：{}",
        comment_post.body
    );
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

fn handle_online_login_stub(req: &RecordedRequest) -> StubResponse {
    if req.method == "POST"
        && (req.target == "/api/v2/account/login" || req.target == "/api/v2/account/global/login")
    {
        let body: serde_json::Value =
            serde_json::from_str(&req.body).unwrap_or(serde_json::Value::Null);
        // 还原线上 NestJS forbidNonWhitelisted 行为：发送通用 account 字段直接回 HTTP 400。
        if body.get("account").is_some() {
            return StubResponse::json(400, r#"{"statusCode":400,"message":"Bad Request"}"#);
        }
        // 还原线上真实行为：携带 phone 字段强制走短信验证码逻辑，发 password 必回 1008。
        if body.get("phone").is_some() && body.get("password").is_some() {
            return StubResponse::json(200, r#"{"code":1008,"desc":"账号验证码错误","data":null}"#);
        }
        if body.get("username").and_then(serde_json::Value::as_str) == Some("13800138000") {
            // 模拟未作为 username 注册的手机号，返回 6001 -> 客户端映射为 PhonePasswordUnsupported。
            return StubResponse::json(
                200,
                r#"{"code":6001,"desc":"用户不存在, 请注册","data":null}"#,
            );
        }
        if body.get("username").and_then(serde_json::Value::as_str) == Some("13900139000") {
            // 模拟注册为 11 位纯数字 username 的账号，直接走 username + password 成功。
            return StubResponse::json(
                200,
                r#"{"code":0,"desc":"success","data":{"token":"live_user_tok","refreshToken":"live_user_ref","accessTokenExpiresIn":"1800","username":"13900139000","nickname":"NumericListener"}}"#,
            );
        }
        if body.get("email").and_then(serde_json::Value::as_str) == Some("user@example.invalid") {
            return StubResponse::json(
                200,
                r#"{"code":0,"desc":"success","data":{"token":"live_email_tok","refreshToken":"live_email_ref","accessTokenExpiresIn":7200,"username":"demo_listener"}}"#,
            );
        }
        return StubResponse::json(
            200,
            r#"{"code":1001,"desc":"账号用户名或密码错误","data":null}"#,
        );
    }
    if req.method == "POST" && req.target == "/api/v1/email/send" {
        let body: serde_json::Value =
            serde_json::from_str(&req.body).unwrap_or(serde_json::Value::Null);
        if body
            .get("email")
            .and_then(serde_json::Value::as_str)
            .is_some()
        {
            return StubResponse::json(200, r#"{"code":200,"desc":"success"}"#);
        }
        return StubResponse::json(400, r#"{"statusCode":400,"message":"Bad Request"}"#);
    }
    if req.method == "POST"
        && (req.target == "/api/v2/account" || req.target == "/api/v2/account/global")
    {
        let body: serde_json::Value =
            serde_json::from_str(&req.body).unwrap_or(serde_json::Value::Null);
        return match body.get("username").and_then(serde_json::Value::as_str) {
            Some("taken_user") => {
                StubResponse::json(200, r#"{"code":1002,"desc":"用户名已被占用","data":null}"#)
            }
            Some("dup_email_user") => {
                StubResponse::json(200, r#"{"code":1003,"desc":"邮箱已注册","data":null}"#)
            }
            Some("expired_code_user") => {
                StubResponse::json(200, r#"{"code":1007,"desc":"验证码已过期","data":null}"#)
            }
            Some("wrong_code_user") => {
                StubResponse::json(200, r#"{"code":1008,"desc":"验证码错误","data":null}"#)
            }
            Some("need_phone_user") => StubResponse::json(
                200,
                r#"{"code":6002,"desc":"账号未绑定手机号","data":null}"#,
            ),
            _ => StubResponse::json(
                200,
                r#"{"code":0,"desc":"success","data":{"uuid":"reg-u1","username":"demo_listener"}}"#,
            ),
        };
    }
    if req.method == "POST" && req.target == "/api/v2/account/refresh" {
        // 模拟不轮换 refreshToken 的服务端刷新响应。
        return StubResponse::json(
            200,
            r#"{"code":0,"desc":"success","data":{"token":"rotated_access_tok","accessTokenExpiresIn":3600}}"#,
        );
    }
    if req.method == "GET" && req.target == "/api/v2/account/mine" {
        if req.headers.get("token").map(String::as_str) == Some("live_email_tok")
            && req.headers.get("authorization").map(String::as_str) == Some("Bearer live_email_tok")
        {
            return StubResponse::json(200, r#"{"code":0,"desc":"success","data":{"uuid":"u1"}}"#);
        }
        return StubResponse::json(401, r#"{"statusCode":401,"message":"Unauthorized"}"#);
    }
    StubResponse::json(404, r#"{"message":"not found"}"#)
}

#[tokio::test]
async fn login_matches_online_nestjs_whitelist_and_phone_password_unsupported() {
    let (base, recorded) = spawn_stub_server(handle_online_login_stub).await;

    let cn_client = CommunityClient::with_base_urls(&base, &base).expect("CN 客户端构建失败");

    // 1. 手机号 + 密码：按 username 尝试，收到 6001 后返回专用 PhonePasswordUnsupported（绝不发 phone 字段触发 1008）。
    let phone_err = cn_client
        .login(&AccountLoginRequest {
            account: "13800138000".to_owned(),
            password: "DemoPass123".to_owned(),
        })
        .await
        .expect_err("手机号 + 密码应返回 PhonePasswordUnsupported");
    assert_eq!(phone_err, CommunityError::PhonePasswordUnsupported);

    // 2. 11 位纯数字用户名：按 username 直接登录成功，并提取 nickname。
    let numeric_outcome = cn_client
        .login_with_profile(&AccountLoginRequest {
            account: "13900139000".to_owned(),
            password: "DemoPass123".to_owned(),
        })
        .await
        .expect("11 位纯数字用户名应登录成功");
    assert_eq!(numeric_outcome.tokens.access_token, "live_user_tok");
    assert_eq!(numeric_outcome.display_name(), Some("NumericListener"));

    // 3. 邮箱密码登录：发送 {"email","password"}，解码 token + accessTokenExpiresIn + username。
    let before = now_unix_sec();
    let email_outcome = cn_client
        .login_with_profile(&AccountLoginRequest {
            account: "user@example.invalid".to_owned(),
            password: "DemoPass123".to_owned(),
        })
        .await
        .expect("邮箱密码登录应成功");
    assert_eq!(email_outcome.tokens.access_token, "live_email_tok");
    assert_eq!(email_outcome.tokens.refresh_token, "live_email_ref");
    assert_eq!(email_outcome.display_name(), Some("demo_listener"));
    assert!(email_outcome.tokens.expires_at_unix_sec >= before + 7_100);

    // 4. 鉴权请求同时携带 token 与 Authorization: Bearer 头。
    cn_client
        .get_mine()
        .await
        .expect("携带 token 头的 account/mine 应成功");

    // 5. 刷新响应省略 refreshToken 时自动保留原 refreshToken。
    let refreshed = cn_client
        .refresh_tokens("live_email_ref")
        .await
        .expect("刷新令牌应成功");
    assert_eq!(refreshed.access_token, "rotated_access_tok");
    assert_eq!(refreshed.refresh_token, "live_email_ref");

    let reqs = recorded.lock().expect("锁不应损坏");
    assert!(
        reqs.iter()
            .filter(|r| r.target.ends_with("/login"))
            .all(|r| !r.body.contains("\"account\"") && !r.body.contains("\"phone\"")),
        "密码登录请求严禁包含 account 或 phone 字段"
    );
}

#[tokio::test]
async fn email_verification_code_and_register_propagate_all_error_codes() {
    use mm3a_community::AccountEmailRegisterRequest;

    let (base, recorded) = spawn_stub_server(handle_online_login_stub).await;
    let cn_client = CommunityClient::with_base_urls(&base, &base).expect("CN 客户端构建失败");

    // 1. 发送邮箱验证码（POST /api/v1/email/send，兼容 code: 200）。
    cn_client
        .send_email_verification_code("user@example.invalid")
        .await
        .expect("发送邮箱验证码应成功");

    // 2. 应用内邮箱注册（CN -> /api/v2/account，Global -> /api/v2/account/global）及业务错误码精确透传。
    let reg_ok = cn_client
        .register_with_email(&AccountEmailRegisterRequest {
            username: "demo_listener".to_owned(),
            email: "user@example.invalid".to_owned(),
            password: "DemoPass123".to_owned(),
            code: "123456".to_owned(),
        })
        .await
        .expect("中国区邮箱注册应成功");
    assert_eq!(reg_ok["username"], "demo_listener");

    let global_client = CommunityClient::with_config(CommunityClientConfig {
        region: CommunityRegion::Global,
        community_api_base: Some(base.clone()),
        catalog_api_base: Some(base.clone()),
        ..CommunityClientConfig::for_region(CommunityRegion::Global)
    })
    .expect("Global 客户端构建失败");
    global_client
        .register_with_email(&AccountEmailRegisterRequest {
            username: "demo_listener".to_owned(),
            email: "user@example.invalid".to_owned(),
            password: "DemoPass123".to_owned(),
            code: "123456".to_owned(),
        })
        .await
        .expect("国际区邮箱注册应成功");

    for (username, expected_code) in [
        ("taken_user", 1002),
        ("dup_email_user", 1003),
        ("expired_code_user", 1007),
        ("wrong_code_user", 1008),
        ("need_phone_user", 6002),
    ] {
        let err = cn_client
            .register_with_email(&AccountEmailRegisterRequest {
                username: username.to_owned(),
                email: "user@example.invalid".to_owned(),
                password: "DemoPass123".to_owned(),
                code: "123456".to_owned(),
            })
            .await
            .expect_err("注册业务错误码必须显式透传");
        assert!(
            matches!(err, CommunityError::ApiError { code, .. } if code == expected_code),
            "预期错误码 {expected_code}，实际：{err:?}"
        );
    }

    let reqs = recorded.lock().expect("锁不应损坏");
    assert!(
        reqs.iter()
            .any(|r| r.method == "POST" && r.target == "/api/v1/email/send")
    );
    assert!(
        reqs.iter()
            .any(|r| r.method == "POST" && r.target == "/api/v2/account")
    );
    assert!(
        reqs.iter()
            .any(|r| r.method == "POST" && r.target == "/api/v2/account/global")
    );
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

#[tokio::test]
async fn path_segment_validation_rejects_percent_encoding_and_surrounding_whitespace() {
    let client = CommunityClient::with_base_urls("http://127.0.0.1:1", "http://127.0.0.1:1")
        .expect("客户端应构建成功");

    for bad_id in [
        "", "   ", " p1", "p1 ", " p1 ", "p1%2F..", "%2e%2e", "a/b", "a\\b", "a?b=1", "a#frag",
        "p1\tp2",
    ] {
        let err = client
            .get_peq_config(bad_id)
            .await
            .expect_err("非法路径段必须被拒绝");
        assert!(
            matches!(err, CommunityError::InvalidPathSegment { param: "id", .. }),
            "对 `{bad_id:?}` 期望 InvalidPathSegment，实际为 {err:?}"
        );
    }
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn live_envelope_cdn_peq_file_parsing_and_ssrf_guard() {
    use mm3a_community::{CDN_SERVICE_BASE_URL, sanitize_community_peq_for_mm3a};
    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;

    // 确认默认客户端社区接口已路由至 cdn-service.moondroplab.tech。
    assert_eq!(
        CommunityRegion::Cn.community_api_base(),
        format!("{CDN_SERVICE_BASE_URL}/")
    );

    let (base, recorded) = spawn_stub_server(|req| {
        match (req.method.as_str(), req.target.as_str()) {
            ("GET", t) if t.starts_with("/api/v2/peq-configs/all?") => {
                // 模拟线上严格校验：只接受 pageIndex 与驼峰 productUuid，拒绝 page 或 productuuid。
                if t.contains("&page=")
                    || t.contains("?page=")
                    || t.contains("productuuid=")
                {
                    return StubResponse::json(400, r#"{"statusCode":400,"message":"Bad Request"}"#);
                }
                StubResponse::json(
                    200,
                    format!(
                        r#"{{
                            "code": 0,
                            "desc": "success",
                            "data": {{
                                "list": [
                                    {{
                                        "uuid": "5e6ed30b-13cb-481a-8342-f850904fbd41",
                                        "title": "钻石桌面调音 Diamond Desktop",
                                        "file": "peq-config-file/e5Wl1D_eLNcmxdsFzG9WF.txt",
                                        "desc": "Cut-only nearfield EQ",
                                        "like": "12",
                                        "dislike": "0",
                                        "favorite": "5",
                                        "downloadcount": "88",
                                        "comment_count": "2",
                                        "productuuid": "{MM3A_PRODUCT_UUID}",
                                        "productUuid": "{MM3A_PRODUCT_UUID}",
                                        "username": "thomasc",
                                        "isLiked": true,
                                        "isFavorited": false,
                                        "isFeatured": true,
                                        "tags": [{{"uuid": "t1", "name": "流行音乐"}}],
                                        "newTags": [{{"uuid": "nt1", "title": "监听参考", "type": "music"}}]
                                    }}
                                ],
                                "total": 1
                            }}
                        }}"#
                    ),
                )
            }
            ("GET", "/api/v2/peq-configs/5e6ed30b-13cb-481a-8342-f850904fbd41") => StubResponse::json(
                200,
                format!(
                    r#"{{
                        "code": 0,
                        "desc": "success",
                        "data": {{
                            "id": 225565,
                            "uuid": "5e6ed30b-13cb-481a-8342-f850904fbd41",
                            "title": "钻石桌面调音 Diamond Desktop",
                            "file": "peq-config-file/e5Wl1D_eLNcmxdsFzG9WF.txt",
                            "desc": "Cut-only nearfield EQ",
                            "like": "12",
                            "favorite": "5",
                            "downloadcount": "88",
                            "productUuid": "{MM3A_PRODUCT_UUID}",
                            "username": "thomasc"
                        }}
                    }}"#
                ),
            ),
            ("GET", "/peq-config-file/e5Wl1D_eLNcmxdsFzG9WF.txt") => StubResponse {
                status: 200,
                reason: "OK",
                headers: vec![("content-type", "text/plain; charset=utf-8".to_owned())],
                body: r#"[
                    {"id":"0","frequency":"185","gain":"-4.796875","q":"0.7109375","filter":"4"},
                    {"id":"1","frequency":"365","gain":"-1.5","q":"2.3984375","filter":"0"},
                    {"id":"2","frequency":"980","gain":"15.0","q":"15.0","filter":"3"}
                ]"#
                .to_owned(),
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

    let page = client
        .list_peq_configs(&PeqListQuery::for_mm3a().with_page(1, 10))
        .await
        .expect("线上信封结构与 pageIndex/productUuid 查询应成功");
    assert_eq!(page.total, 1);
    assert_eq!(page.list.len(), 1);
    let item = &page.list[0];
    assert_eq!(item.id, "5e6ed30b-13cb-481a-8342-f850904fbd41");
    assert_eq!(item.likes_count, 12);
    assert_eq!(item.favorites_count, 5);
    assert_eq!(item.downloads_count, 88);
    assert_eq!(item.comments_count, 2);
    assert!(item.is_liked);
    assert!(item.is_featured);
    assert_eq!(item.tags, vec!["监听参考".to_owned()]);
    let file_path = item.file.as_deref().expect("应包含 CDN PEQ 文件路径");

    let bands = client
        .fetch_peq_file(file_path)
        .await
        .expect("应成功下载并解析静态 CDN PEQ .txt 文件");
    assert_eq!(bands.len(), 3);
    assert_eq!(bands[0].freq_hz, 185);
    assert_eq!(bands[0].filter_type, FilterType::HighShelf);
    assert_eq!(bands[1].filter_type, FilterType::Peaking);
    assert_eq!(bands[2].filter_type, FilterType::LowShelf);

    let mut resolved = item.clone();
    resolved.bands = bands;
    let sanitized = sanitize_community_peq_for_mm3a(&resolved).expect("应成功执行安全钳位");
    assert!((sanitized.pre_gain_db - 0.0).abs() < f32::EPSILON);
    assert!((sanitized.bands[2].gain_db - 12.0).abs() < f32::EPSILON);
    assert!((sanitized.bands[2].q - 10.0).abs() < f32::EPSILON);

    // 验证详情一键拉取会自动补拉 CDN 文件并执行安全钳位。
    let (detail, detail_sanitized) = client
        .fetch_and_sanitize_peq_config("5e6ed30b-13cb-481a-8342-f850904fbd41")
        .await
        .expect("fetch_and_sanitize_peq_config 应自动下载 CDN 文件");
    assert_eq!(detail.bands.len(), 3);
    assert_eq!(detail_sanitized.bands.len(), 3);

    // SSRF 与路径穿越门禁验证。
    for dangerous_path in [
        "",
        "../secret.txt",
        "peq-config-file/%2e%2e/secret.txt",
        "peq-config-file/a\\b.txt",
        "https://evil.example/peq.txt",
        "http://169.254.169.254/latest/meta-data",
        "https://user:pass@cdn.moondroplab.tech/peq.txt",
        "//evil.example/peq.txt",
        "file:///etc/passwd",
        "peq-config-file/a.txt?x=1",
    ] {
        let err = client
            .fetch_peq_file(dangerous_path)
            .await
            .expect_err("非法/SSRF PEQ 文件路径必须被拦截");
        assert!(
            matches!(
                err,
                CommunityError::InvalidPathSegment { param: "file", .. }
            ),
            "路径 `{dangerous_path}` 应触发 InvalidPathSegment，实际为 {err:?}"
        );
    }

    let reqs = recorded.lock().expect("锁不应损坏");
    assert!(
        reqs.iter()
            .any(|r| r.target.contains("pageIndex=1") && r.target.contains("productUuid="))
    );
}

#[tokio::test]
#[ignore = "需要外网只读访问 cdn-service.moondroplab.tech 与 cdn.moondroplab.tech，供手动实测验证"]
async fn live_cdn_service_fetches_and_parses_real_mm3a_presets() {
    use mm3a_community::sanitize_community_peq_for_mm3a;

    let client = CommunityClient::new().expect("默认客户端应构建成功");
    let page = client
        .list_peq_configs(&PeqListQuery::for_mm3a().with_page(1, 5))
        .await
        .expect("线上 list_peq_configs 应成功返回真实 MM3A 社区列表");
    assert!(!page.list.is_empty(), "线上 MM3A 社区列表不应为空");

    let first_with_file = page
        .list
        .iter()
        .find(|item| item.file.is_some())
        .expect("线上列表应包含带 file 路径的 MM3A 预设");
    let file_path = first_with_file.file.as_deref().expect("应存在 file 路径");
    let bands = client
        .fetch_peq_file(file_path)
        .await
        .expect("应能从官方静态 CDN 下载并解析真实 MM3A PEQ .txt 文件");
    assert!(!bands.is_empty(), "解析出的真实 PEQ 频段不应为空");

    let mut resolved = first_with_file.clone();
    resolved.bands = bands;
    let sanitized = sanitize_community_peq_for_mm3a(&resolved)
        .expect("真实 MM3A 预设应通过 E-07 安全钳位与频段边界校验");
    assert!(sanitized.pre_gain_db <= 0.0);
    assert_ne!(sanitized.bands, []);
}

async fn spawn_binary_stub_server<F>(handler: F) -> (String, Arc<Mutex<Vec<RecordedRequest>>>)
where
    F: Fn(&RecordedRequest) -> (u16, &'static str, Vec<(&'static str, String)>, Vec<u8>)
        + Send
        + Sync
        + 'static,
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
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
                    }
                }
                let req = RecordedRequest {
                    method,
                    target,
                    headers,
                    body: String::new(),
                };
                if let Ok(mut guard) = recorded.lock() {
                    guard.push(req.clone());
                }
                let (status, reason, resp_headers, body) = handler(&req);
                let mut raw_head = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    body.len()
                );
                for (k, v) in resp_headers {
                    use std::fmt::Write as _;
                    let _ = write!(raw_head, "{k}: {v}\r\n");
                }
                raw_head.push_str("\r\n");
                let _ = stream.write_all(raw_head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            });
        }
    });

    (format!("http://{addr}"), recorded)
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn account_profile_tags_ref_curves_and_extended_peq_fields_parse_cleanly() {
    use mm3a_community::models::{
        CommunityAccountProfile, CommunityTagItem, ReferenceCurveCatalogItem,
    };
    use mm3a_community::{CredentialStore, InMemoryCredentialStore, StoredRegionCredentials};

    let (base, _recorded) = spawn_stub_server(|req| {
        match (req.method.as_str(), req.target.as_str()) {
            ("POST", "/api/v2/account/login") => StubResponse::json(
                200,
                r#"{
                    "code": 0,
                    "desc": "success",
                    "data": {
                        "token": "acc_profile_tok",
                        "refreshToken": "ref_profile_tok",
                        "accessTokenExpiresIn": 3600,
                        "username": "listener_one",
                        "nickname": "星轨听音",
                        "profilepic": "profilepic/u1.png",
                        "userUuid": "user-uuid-001",
                        "email": "listener@example.invalid"
                    }
                }"#,
            ),
            ("GET", "/api/v2/account/mine") => StubResponse::json(
                200,
                r#"{
                    "code": 0,
                    "desc": "success",
                    "data": {
                        "uuid": "user-uuid-001",
                        "username": "listener_one",
                        "nickname": "星轨听音",
                        "email": "listener@example.invalid",
                        "phone": "13800138000",
                        "profilepic": "profilepic/u1.png",
                        "desc": "Nearfield studio listener"
                    }
                }"#,
            ),
            ("GET", "/api/v2/peq-config-tags/list") => StubResponse::json(
                200,
                r#"{
                    "code": 0,
                    "desc": "success",
                    "data": [
                        {"uuid": "tag-2", "title": "流行音乐", "type": "music", "icon": "icon/pop.png", "sortOrder": 2},
                        {"uuid": "tag-1", "title": "监听参考", "type": "style", "icon": null, "sortOrder": "1"}
                    ]
                }"#,
            ),
            ("GET", "/api/v2/refresponse/list") => StubResponse::json(
                200,
                r#"{
                    "code": 0,
                    "desc": "success",
                    "data": [
                        {
                            "uuid": "ref-1",
                            "name": "MOONDROP VDSF",
                            "file": "refresponse/vdsf.txt",
                            "tags": ["OFFICIAL", "Speaker"],
                            "type": "OFFICIAL"
                        },
                        {
                            "uuid": "ref-2",
                            "name": "Flat Studio",
                            "file": "refresponse/flat.txt",
                            "tags": null,
                            "type": "TARGET"
                        }
                    ]
                }"#,
            ),
            ("GET", t) if t.starts_with("/api/v2/peq-configs/all?") => StubResponse::json(
                200,
                r#"{
                    "code": 0,
                    "desc": "success",
                    "data": {
                        "list": [{
                            "uuid": "peq-ext-1",
                            "title": "Extended Fields Preset",
                            "desc": "Includes avatar & score",
                            "username": "alice",
                            "profilepic": "profilepic/alice.jpg",
                            "useruuid": "uid-alice-99",
                            "score": "4.75",
                            "score_count": "28",
                            "dislike": "1",
                            "like": "44",
                            "favorite": "19",
                            "downloadcount": "305",
                            "comment_count": "7",
                            "type": "OFFICIAL",
                            "createdAt": "2026-04-12T08:00:00Z",
                            "bands": [{"freqHz": 1000, "q": 1.0, "gainDb": -1.5, "filterType": "peak"}]
                        }],
                        "total": 1
                    }
                }"#,
            ),
            _ => StubResponse::json(404, r#"{"message":"not found"}"#),
        }
    })
    .await;

    let store = Arc::new(InMemoryCredentialStore::new());
    let client = CommunityClient::with_base_urls(&base, &base)
        .expect("客户端构建失败")
        .with_credential_store(Arc::clone(&store) as Arc<dyn CredentialStore>);

    let login = client
        .login_with_profile(&AccountLoginRequest {
            account: "listener@example.invalid".to_owned(),
            password: "DemoPass123".to_owned(),
        })
        .await
        .expect("登录应成功");
    assert_eq!(login.profile_pic.as_deref(), Some("profilepic/u1.png"));
    assert_eq!(login.user_uuid.as_deref(), Some("user-uuid-001"));
    assert_eq!(login.email.as_deref(), Some("listener@example.invalid"));
    let stored = store
        .load(CommunityRegion::Cn)
        .expect("读取凭据")
        .expect("应已持久化");
    assert_eq!(stored.user_uuid.as_deref(), Some("user-uuid-001"));
    assert_eq!(stored.avatar_path.as_deref(), Some("profilepic/u1.png"));

    // 验证旧版存储 JSON（无 userUuid/email/avatarPath 字段）向后兼容反序列化。
    let legacy_json = r#"{
        "region": "cn",
        "accountHint": "us***@example.invalid",
        "nickname": "legacy_user",
        "tokens": {
            "accessToken": "acc_legacy",
            "refreshToken": "ref_legacy",
            "expiresAtUnixSec": 1900000000
        },
        "savedAtUnixSec": 1800000000
    }"#;
    let legacy_creds: StoredRegionCredentials =
        serde_json::from_str(legacy_json).expect("旧版凭据 JSON 必须向后兼容");
    assert_eq!(legacy_creds.user_uuid, None);
    assert_eq!(legacy_creds.email, None);
    assert_eq!(legacy_creds.avatar_path, None);

    let profile: CommunityAccountProfile = client
        .get_account_profile()
        .await
        .expect("get_account_profile 应成功");
    assert_eq!(profile.user_uuid.as_deref(), Some("user-uuid-001"));
    assert_eq!(profile.username.as_deref(), Some("listener_one"));
    assert_eq!(profile.nickname.as_deref(), Some("星轨听音"));
    assert_eq!(profile.email.as_deref(), Some("listener@example.invalid"));
    assert_eq!(profile.phone.as_deref(), Some("13800138000"));
    assert_eq!(profile.profile_pic.as_deref(), Some("profilepic/u1.png"));
    assert_eq!(profile.bio.as_deref(), Some("Nearfield studio listener"));

    let tags: Vec<CommunityTagItem> = client
        .list_peq_tag_items()
        .await
        .expect("list_peq_tag_items 应成功");
    assert_eq!(tags.len(), 2);
    assert_eq!(tags[0].uuid, "tag-2");
    assert_eq!(tags[0].sort_order, 2);
    assert_eq!(tags[1].uuid, "tag-1");
    assert_eq!(tags[1].sort_order, 1);

    let refs: Vec<ReferenceCurveCatalogItem> = client
        .list_reference_curve_items()
        .await
        .expect("list_reference_curve_items 应成功");
    assert_eq!(refs.len(), 2);
    assert_eq!(refs[0].name, "MOONDROP VDSF");
    assert_eq!(refs[0].source_type, "OFFICIAL");
    assert_eq!(refs[0].tags, vec!["OFFICIAL", "Speaker"]);
    assert_eq!(refs[1].tags, Vec::<String>::new());

    let page = client
        .list_peq_configs(&PeqListQuery::for_mm3a().with_page(1, 10))
        .await
        .expect("list_peq_configs 应解析扩展字段");
    let item = &page.list[0];
    assert_eq!(item.author_avatar.as_deref(), Some("profilepic/alice.jpg"));
    assert_eq!(item.author_uuid.as_deref(), Some("uid-alice-99"));
    assert!((item.score - 4.75).abs() < 1e-6);
    assert_eq!(item.score_count, 28);
    assert_eq!(item.created_at.as_deref(), Some("2026-04-12T08:00:00Z"));
    assert!(item.is_featured);
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn avatar_proxy_enforces_ssrf_whitelist_magic_bytes_and_size_limit() {
    const TINY_PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x01];
    const TINY_JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
    const TINY_WEBP: &[u8] = b"RIFF\x10\x00\x00\x00WEBPVP8 ";
    const TINY_GIF: &[u8] = b"GIF89a\x01\x00\x01\x00";

    let (base, _recorded) = spawn_binary_stub_server(|req| match req.target.as_str() {
        "/profilepic/ok.png" => (
            200,
            "OK",
            vec![("content-type", "application/octet-stream".to_owned())],
            TINY_PNG.to_vec(),
        ),
        "/profilepic/ok.jpg" => (
            200,
            "OK",
            vec![("content-type", "image/jpeg".to_owned())],
            TINY_JPEG.to_vec(),
        ),
        "/profilepic/ok.webp" => (
            200,
            "OK",
            vec![("content-type", "image/webp".to_owned())],
            TINY_WEBP.to_vec(),
        ),
        "/profilepic/ok.gif" => (
            200,
            "OK",
            vec![("content-type", "image/gif".to_owned())],
            TINY_GIF.to_vec(),
        ),
        "/profilepic/xss.svg" => (
            200,
            "OK",
            vec![("content-type", "image/svg+xml".to_owned())],
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>".to_vec(),
        ),
        "/profilepic/page.html" => (
            200,
            "OK",
            vec![("content-type", "text/html".to_owned())],
            b"<!doctype html><html><body>not an image</body></html>".to_vec(),
        ),
        "/profilepic/huge.png" => {
            let mut oversized = vec![0x00_u8; 512 * 1024 + 1];
            oversized[..TINY_PNG.len()].copy_from_slice(TINY_PNG);
            (
                200,
                "OK",
                vec![("content-type", "image/png".to_owned())],
                oversized,
            )
        }
        _ => (404, "Not Found", vec![], b"missing".to_vec()),
    })
    .await;

    let mut cfg = CommunityClientConfig::for_region(CommunityRegion::Cn);
    cfg.community_api_base = Some(base.clone());
    cfg.catalog_api_base = Some(base.clone());
    cfg.cdn_base = Some(base.clone());
    let client = CommunityClient::with_config(cfg).expect("客户端应构建成功");

    // 1. 合法 PNG / JPEG / WebP / GIF（按二进制魔数识别而非信任 Content-Type）
    let png_url = client
        .fetch_avatar_data_url("profilepic/ok.png")
        .await
        .expect("PNG 头像应代理成功");
    assert_eq!(png_url, "data:image/png;base64,iVBORw0KGgoAAQ==");

    let jpeg_url = client
        .fetch_avatar_data_url(&format!("{base}/profilepic/ok.jpg"))
        .await
        .expect("JPEG 头像应代理成功");
    assert!(jpeg_url.starts_with("data:image/jpeg;base64,"));

    let webp_url = client
        .fetch_avatar_data_url("profilepic/ok.webp")
        .await
        .expect("WebP 头像应代理成功");
    assert!(webp_url.starts_with("data:image/webp;base64,"));

    let gif_url = client
        .fetch_avatar_data_url("profilepic/ok.gif")
        .await
        .expect("GIF 头像应代理成功");
    assert!(gif_url.starts_with("data:image/gif;base64,"));

    // 2. 拒绝 SVG / HTML 防止 XSS，拒绝超过 512 KiB 的图片
    for unsafe_path in [
        "profilepic/xss.svg",
        "profilepic/page.html",
        "profilepic/huge.png",
    ] {
        let err = client
            .fetch_avatar_data_url(unsafe_path)
            .await
            .expect_err("不安全或超限头像必须被拦截");
        assert!(
            matches!(err, CommunityError::Decode { .. }),
            "路径 `{unsafe_path}` 应触发 Decode 错误，实际：{err:?}"
        );
    }

    // 3. SSRF 与路径穿越严格拦截（包含非 HTTPS 官方域名、非标准端口、内网元数据地址、内嵌凭据等）
    for ssrf_target in [
        "",
        "   ",
        "../etc/passwd",
        "profilepic/%2e%2e/secret.png",
        "https://evil.example/avatar.png",
        "http://169.254.169.254/latest/meta-data",
        "http://cdn.moondroplab.tech/profilepic/ok.png",
        "https://cdn.moondroplab.tech:8443/profilepic/ok.png",
        "https://kaigai.cdn.moondroplab.tech:8443/profilepic/ok.png",
        "https://cdn-service.moondroplab.tech:8080/profilepic/ok.png",
        "https://user:pass@cdn.moondroplab.tech/profilepic/ok.png",
        "//evil.example/avatar.png",
        "file:///etc/passwd",
    ] {
        let err = client
            .fetch_avatar_data_url(ssrf_target)
            .await
            .expect_err("SSRF 或非法头像路径必须被拦截");
        assert!(
            matches!(
                err,
                CommunityError::InvalidPathSegment {
                    param: "avatar",
                    ..
                }
            ),
            "输入 `{ssrf_target}` 应触发 InvalidPathSegment，实际：{err:?}"
        );
    }
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn redirect_policy_blocks_blind_ssrf_nonstandard_ports_and_hop_loops() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    // 1. 启动“禁止访问的第二跳本地监听服务”，用于严格验证重定向前即被拦截（零 TCP 连接）。
    let forbidden_listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("应能绑定本地禁止访问端口");
    let forbidden_addr = forbidden_listener
        .local_addr()
        .expect("应能读取禁止访问地址");
    let forbidden_hits = Arc::new(AtomicUsize::new(0));
    let forbidden_hits_srv = Arc::clone(&forbidden_hits);
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = forbidden_listener.accept().await else {
                break;
            };
            forbidden_hits_srv.fetch_add(1, Ordering::SeqCst);
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")
                .await;
        }
    });

    let forbidden_url = format!("http://{forbidden_addr}/secret");
    let forbidden_url_clone = forbidden_url.clone();

    let (base, _recorded) = spawn_binary_stub_server(move |req| match req.target.as_str() {
        "/redirect-local-other-port" => (
            302,
            "Found",
            vec![("location", forbidden_url_clone.clone())],
            Vec::new(),
        ),
        "/redirect-metadata" => (
            302,
            "Found",
            vec![(
                "location",
                "http://169.254.169.254/latest/meta-data".to_owned(),
            )],
            Vec::new(),
        ),
        "/redirect-external" => (
            302,
            "Found",
            vec![("location", "https://evil.example/steal".to_owned())],
            Vec::new(),
        ),
        "/redirect-nonstd-official-port" => (
            302,
            "Found",
            vec![(
                "location",
                "https://cdn.moondroplab.tech:8443/peq-config-file/a.txt".to_owned(),
            )],
            Vec::new(),
        ),
        "/redirect-loop" => (
            302,
            "Found",
            vec![("location", "/redirect-loop".to_owned())],
            Vec::new(),
        ),
        "/redirect-same-origin-ok" => (
            302,
            "Found",
            vec![("location", "/peq-config-file/ok.txt".to_owned())],
            Vec::new(),
        ),
        "/peq-config-file/ok.txt" => (
            200,
            "OK",
            vec![("content-type", "text/plain; charset=utf-8".to_owned())],
            br#"[{"id":"0","frequency":"1000","gain":"-1.5","q":"1.0","filter":"0"}]"#.to_vec(),
        ),
        _ => (404, "Not Found", vec![], b"missing".to_vec()),
    })
    .await;

    let mut cfg = CommunityClientConfig::for_region(CommunityRegion::Cn);
    cfg.community_api_base = Some(base.clone());
    cfg.catalog_api_base = Some(base.clone());
    cfg.cdn_base = Some(base.clone());
    let client = CommunityClient::with_config(cfg).expect("客户端应构建成功");

    // 2. 所有跳向非白名单主机/端口/超跳数的 302 均须在发起第二跳前立即拦截。
    for path in [
        "redirect-local-other-port",
        "redirect-metadata",
        "redirect-external",
        "redirect-nonstd-official-port",
        "redirect-loop",
    ] {
        let peq_err = client
            .fetch_peq_file(path)
            .await
            .expect_err("非法重定向必须被策略拦截");
        assert!(
            matches!(peq_err, CommunityError::Transport { .. }),
            "PEQ 重定向 `{path}` 应返回 Transport 策略拦截错误，实际：{peq_err:?}"
        );

        let avatar_err = client
            .fetch_avatar_data_url(path)
            .await
            .expect_err("头像非法重定向必须被策略拦截");
        assert!(
            matches!(avatar_err, CommunityError::Transport { .. }),
            "头像重定向 `{path}` 应返回 Transport 策略拦截错误，实际：{avatar_err:?}"
        );
    }

    // 关键断言：禁止访问的本地第二跳端口必须收到 0 次连接（彻底消除 Blind SSRF）。
    assert_eq!(
        forbidden_hits.load(Ordering::SeqCst),
        0,
        "重定向拦截必须在发起第二跳前生效，严禁向非白名单地址 `{forbidden_url}` 建立任何连接"
    );

    // 3. 合法同源单跳重定向仍正常放行并解析。
    let bands = client
        .fetch_peq_file("redirect-same-origin-ok")
        .await
        .expect("白名单内同源单跳重定向应正常放行");
    assert_eq!(bands.len(), 1);
    assert_eq!(bands[0].freq_hz, 1000);

    // 4. 直接传入非标准端口的官方域名也必须被拒绝。
    for bad_port_url in [
        "https://cdn.moondroplab.tech:8443/peq-config-file/a.txt",
        "https://kaigai.cdn.moondroplab.tech:9443/peq-config-file/a.txt",
    ] {
        let err = client
            .fetch_peq_file(bad_port_url)
            .await
            .expect_err("非标准端口官方 CDN URL 必须拒绝");
        assert!(
            matches!(
                err,
                CommunityError::InvalidPathSegment { param: "file", .. }
            ),
            "非标准端口 URL `{bad_port_url}` 应触发 InvalidPathSegment，实际：{err:?}"
        );
    }
    let fr_err = client
        .fetch_frequency_response_tsv(
            "https://cdn-service.moondroplab.tech:8443/ref/monitor.txt",
            "Monitor",
            None,
        )
        .await
        .expect_err("非标准端口官方媒体域名必须拒绝");
    assert!(matches!(
        fr_err,
        CommunityError::InvalidPathSegment { param: "file", .. }
    ));
}

#[tokio::test]
async fn fetch_peq_file_streams_bounded_chunks_and_rejects_oversized_chunked_response() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("应能绑定 chunked 测试监听端口");
    let addr = listener.local_addr().expect("应能读取监听地址");

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0_u8; 2048];
                let Ok(n) = stream.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let head = String::from_utf8_lossy(&buf[..n]);
                let target = head
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or_default();

                if target == "/peq-config-file/chunked-huge.txt" {
                    let header = "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
                    if stream.write_all(header.as_bytes()).await.is_err() {
                        return;
                    }
                    // 连续发送 24 块 × 16 KiB = 384 KiB（远超 256 KiB 上限，且无 Content-Length 头）。
                    let chunk_payload = vec![b' '; 16 * 1024];
                    let chunk_hdr = format!("{:x}\r\n", chunk_payload.len());
                    for _ in 0..24 {
                        if stream.write_all(chunk_hdr.as_bytes()).await.is_err()
                            || stream.write_all(&chunk_payload).await.is_err()
                            || stream.write_all(b"\r\n").await.is_err()
                        {
                            return;
                        }
                    }
                    let _ = stream.write_all(b"0\r\n\r\n").await;
                } else if target == "/peq-config-file/chunked-ok.txt" {
                    let payload =
                        br#"[{"id":"0","frequency":"250","gain":"-2.0","q":"1.2","filter":"0"}]"#;
                    let raw = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                        payload.len(),
                        std::str::from_utf8(payload).unwrap_or_default()
                    );
                    let _ = stream.write_all(raw.as_bytes()).await;
                } else {
                    let _ = stream
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                }
            });
        }
    });

    let base = format!("http://{addr}");
    let mut cfg = CommunityClientConfig::for_region(CommunityRegion::Cn);
    cfg.community_api_base = Some(base.clone());
    cfg.catalog_api_base = Some(base.clone());
    cfg.cdn_base = Some(base);
    let client = CommunityClient::with_config(cfg).expect("客户端应构建成功");

    // 1. 无 Content-Length 的 chunked 超大响应必须被流式限流在 256 KiB 处拦截。
    let err = client
        .fetch_peq_file("peq-config-file/chunked-huge.txt")
        .await
        .expect_err("超过 256 KiB 的 chunked PEQ 响应必须被流式拦截");
    assert!(
        matches!(err, CommunityError::Decode { ref endpoint, .. } if endpoint == "peq_file"),
        "预期 peq_file Decode 超限错误，实际：{err:?}"
    );

    // 2. 合法体积内的 chunked PEQ 响应可正常解析。
    let ok = client
        .fetch_peq_file("peq-config-file/chunked-ok.txt")
        .await
        .expect("合法体积内的 chunked PEQ 响应应解析成功");
    assert_eq!(ok.len(), 1);
    assert_eq!(ok[0].freq_hz, 250);
}

#[tokio::test]
async fn list_peq_configs_validates_pagination_bounds_before_network() {
    let (base, recorded) = spawn_stub_server(|_req| {
        StubResponse::json(
            200,
            r#"{"code":0,"desc":"success","data":{"list":[],"total":0}}"#,
        )
    })
    .await;
    let client = CommunityClient::with_base_urls(&base, &base).expect("客户端应构建成功");

    for (bad_query, expected_param) in [
        (
            PeqListQuery {
                page: Some(0),
                ..PeqListQuery::default()
            },
            "page",
        ),
        (
            PeqListQuery {
                page_size: Some(0),
                ..PeqListQuery::default()
            },
            "page_size",
        ),
        (
            PeqListQuery {
                page_size: Some(101),
                ..PeqListQuery::default()
            },
            "page_size",
        ),
    ] {
        let err = client
            .list_peq_configs(&bad_query)
            .await
            .expect_err("越界分页参数必须本地拒绝");
        assert!(matches!(
            err,
            CommunityError::InvalidPathSegment { param, .. } if param == expected_param
        ));
    }
    assert!(
        recorded.lock().expect("lock").is_empty(),
        "越界分页参数拦截不得触发任何网络请求"
    );
}

#[tokio::test]
async fn create_peq_config_serializes_openapi_camelcase_wire_keys() {
    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;

    let (base, recorded) = spawn_stub_server(|_req| {
        StubResponse::json(
            200,
            r#"{"code":0,"desc":"success","data":{"uuid":"new-1"}}"#,
        )
    })
    .await;

    let client = CommunityClient::with_base_urls(&base, &base).expect("客户端应构建成功");
    client
        .set_session(AccountSessionTokens {
            access_token: "tok_camel".to_owned(),
            refresh_token: "rt_camel".to_owned(),
            expires_at_unix_sec: now_unix_sec() + 3_600,
        })
        .await;

    let cfg = CommunityPeqConfig {
        id: String::new(),
        product_uuid: MM3A_PRODUCT_UUID.to_owned(),
        title: "CamelCase Wire".to_owned(),
        description: "Nearfield monitor".to_owned(),
        author_name: "StudioTester".to_owned(),
        pre_gain_db: -2.0,
        bands: vec![CommunityPeqBand {
            freq_hz: 1_000,
            q: 1.2,
            gain_db: 1.5,
            filter_type: FilterType::Peaking,
        }],
        ..CommunityPeqConfig::default()
    };
    client
        .create_peq_config(&cfg)
        .await
        .expect("POST peq-configs 应成功");

    let reqs = recorded.lock().expect("lock");
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].method, "POST");
    assert_eq!(reqs[0].target, "/api/v2/peq-configs");
    let body_json: serde_json::Value =
        serde_json::from_str(&reqs[0].body).expect("请求体应为合法 JSON");
    assert_eq!(body_json["productUuid"], MM3A_PRODUCT_UUID);
    assert_eq!(body_json["authorName"], "StudioTester");
    assert_eq!(body_json["preGainDb"], -2.0);
    assert_eq!(body_json["bands"][0]["freqHz"], 1_000);
    assert_eq!(body_json["bands"][0]["gainDb"], 1.5);
    assert_eq!(body_json["bands"][0]["filterType"], "Peaking");
    for forbidden_snake in [
        "product_uuid",
        "author_name",
        "pre_gain_db",
        "is_liked",
        "is_favorited",
        "is_featured",
    ] {
        assert!(
            body_json.get(forbidden_snake).is_none(),
            "POST /api/v2/peq-configs 禁止输出 snake_case 字段 `{forbidden_snake}`：{body_json}"
        );
    }
    for forbidden_band_snake in ["freq_hz", "gain_db", "filter_type"] {
        assert!(
            body_json["bands"][0].get(forbidden_band_snake).is_none(),
            "PEQ band 禁止输出 snake_case 字段 `{forbidden_band_snake}`：{body_json}"
        );
    }
}

#[tokio::test]
async fn fetch_peq_file_blocks_redirect_from_cdn_to_api_host_without_blind_ssrf() {
    let (api_base, api_recorded) = spawn_stub_server(|_req| {
        StubResponse::json(
            200,
            r#"[{"id":"0","frequency":"500","gain":"0","q":"1.0","filter":"0"}]"#,
        )
    })
    .await;
    let redirect_target = format!("{api_base}/peq-config-file/leaked.txt");
    let (cdn_base, _cdn_recorded) = spawn_stub_server(move |_req| StubResponse {
        status: 302,
        reason: "Found",
        headers: vec![
            ("Content-Type", "text/plain".to_owned()),
            ("Location", redirect_target.clone()),
        ],
        body: String::new(),
    })
    .await;

    let mut cfg = CommunityClientConfig::for_region(CommunityRegion::Cn);
    cfg.community_api_base = Some(api_base.clone());
    cfg.catalog_api_base = Some(api_base);
    cfg.cdn_base = Some(cdn_base);
    let client = CommunityClient::with_config(cfg).expect("客户端应构建成功");

    let err = client
        .fetch_peq_file("peq-config-file/redir-to-api.txt")
        .await
        .expect_err("从静态 CDN 重定向到 API 域名必须被 cdn_http 拦截");
    assert!(matches!(err, CommunityError::Transport { .. }), "{err:?}");
    assert!(
        api_recorded.lock().expect("lock").is_empty(),
        "cdn_http 重定向拦截必须在发包前阻止请求触达 API 域名（零 Blind SSRF）"
    );
}
