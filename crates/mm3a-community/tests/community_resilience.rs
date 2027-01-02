//! 上游非官方社区 API 异常响应韧性与优雅降级回归测试（HTML / 502 / 429 / Schema 漂移 / 空体 / 非法 UTF-8）。

#![cfg(feature = "client")]

use std::sync::Arc;

use mm3a_community::{CommunityClient, CommunityError, PeqListQuery};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct RawHttpReply {
    status_line: &'static str,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

async fn spawn_raw_server(reply_fn: impl Fn() -> RawHttpReply + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定测试监听端口失败");
    let addr = listener.local_addr().expect("读取监听地址失败");
    let reply_fn = Arc::new(reply_fn);

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let reply_fn = Arc::clone(&reply_fn);
            tokio::spawn(async move {
                let mut buf = [0_u8; 4096];
                let _ = stream.read(&mut buf).await;
                let reply = reply_fn();
                let mut head = format!(
                    "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    reply.status_line,
                    reply.body.len()
                );
                for (k, v) in reply.headers {
                    use std::fmt::Write as _;
                    let _ = write!(head, "{k}: {v}\r\n");
                }
                head.push_str("\r\n");
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&reply.body).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    format!("http://{addr}")
}

#[tokio::test]
async fn gateway_502_html_response_returns_clean_retryable_server_error() {
    let base = spawn_raw_server(|| RawHttpReply {
        status_line: "502 Bad Gateway",
        headers: vec![("Content-Type", "text/html; charset=utf-8".to_owned())],
        body: b"<!DOCTYPE html><html><head><title>502 Bad Gateway</title></head><body><h1>nginx</h1></body></html>".to_vec(),
    })
    .await;

    let client = CommunityClient::with_base_urls(&base, &base).expect("构建客户端失败");
    let err = client
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect_err("502 HTML 响应应返回 ServerError");

    assert!(err.is_retryable());
    match err {
        CommunityError::ServerError {
            status, message, ..
        } => {
            assert_eq!(status, 502);
            assert!(
                message.contains("502 Bad Gateway"),
                "应提取简洁标题而非原始 HTML：{message}"
            );
            assert!(
                !message.contains("<html>"),
                "错误消息不得泄漏原始 HTML 标签：{message}"
            );
        }
        other => panic!("期望 ServerError(502)，实际：{other:?}"),
    }
}

#[tokio::test]
async fn oversized_502_html_body_is_bounded_and_still_reports_status_502() {
    let base = spawn_raw_server(|| {
        let mut body = b"<html><head><title>Gateway Timeout</title></head><body>".to_vec();
        body.resize(128 * 1024, b'x');
        RawHttpReply {
            status_line: "502 Bad Gateway",
            headers: vec![("Content-Type", "text/html".to_owned())],
            body,
        }
    })
    .await;

    let client = CommunityClient::with_base_urls(&base, &base).expect("构建客户端失败");
    let err = client
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect_err("超大 502 HTML 响应应安全返回 ServerError");

    assert!(matches!(
        err,
        CommunityError::ServerError { status: 502, .. }
    ));
}

#[tokio::test]
async fn rate_limited_429_parses_numeric_and_tolerates_http_date_retry_after() {
    let base_num = spawn_raw_server(|| RawHttpReply {
        status_line: "429 Too Many Requests",
        headers: vec![
            ("Content-Type", "application/json".to_owned()),
            ("Retry-After", "45".to_owned()),
        ],
        body: br#"{"code":429,"message":"too fast"}"#.to_vec(),
    })
    .await;
    let client_num = CommunityClient::with_base_urls(&base_num, &base_num).expect("构建客户端失败");
    let err_num = client_num
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect_err("429 应返回 RateLimited");
    assert!(err_num.is_retryable());
    assert!(matches!(
        err_num,
        CommunityError::RateLimited {
            retry_after_secs: Some(45),
            ref message,
            ..
        } if message == "too fast"
    ));

    let base_date = spawn_raw_server(|| RawHttpReply {
        status_line: "429 Too Many Requests",
        headers: vec![
            ("Content-Type", "text/html".to_owned()),
            ("Retry-After", "Wed, 21 Oct 2026 07:28:00 GMT".to_owned()),
        ],
        body: b"<html><title>Rate Limit</title></html>".to_vec(),
    })
    .await;
    let client_date =
        CommunityClient::with_base_urls(&base_date, &base_date).expect("构建客户端失败");
    let err_date = client_date
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect_err("HTTP-date Retry-After 应优雅降级为 None");
    assert!(matches!(
        err_date,
        CommunityError::RateLimited {
            retry_after_secs: None,
            ..
        }
    ));
}

#[tokio::test]
async fn http_200_html_waf_page_empty_body_and_invalid_utf8_map_to_decode_error() {
    let base_html = spawn_raw_server(|| RawHttpReply {
        status_line: "200 OK",
        headers: vec![("Content-Type", "text/html; charset=utf-8".to_owned())],
        body: b"<!doctype html><html><head><title>Maintenance Mode</title></head></html>".to_vec(),
    })
    .await;
    let client_html =
        CommunityClient::with_base_urls(&base_html, &base_html).expect("构建客户端失败");
    let err_html = client_html
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect_err("200 HTML 应返回 Decode 错误");
    assert!(matches!(
        err_html,
        CommunityError::Decode { ref message, .. } if message.contains("HTML") && message.contains("Maintenance Mode")
    ));

    let base_empty = spawn_raw_server(|| RawHttpReply {
        status_line: "200 OK",
        headers: vec![("Content-Type", "application/json".to_owned())],
        body: Vec::new(),
    })
    .await;
    let client_empty =
        CommunityClient::with_base_urls(&base_empty, &base_empty).expect("构建客户端失败");
    let err_empty = client_empty
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect_err("空响应体应返回 Decode 错误");
    assert!(matches!(
        err_empty,
        CommunityError::Decode { ref message, .. } if message.contains("空响应体")
    ));

    let base_utf8 = spawn_raw_server(|| RawHttpReply {
        status_line: "200 OK",
        headers: vec![("Content-Type", "application/json".to_owned())],
        body: vec![0xFF, 0xFE, 0xFD],
    })
    .await;
    let client_utf8 =
        CommunityClient::with_base_urls(&base_utf8, &base_utf8).expect("构建客户端失败");
    let err_utf8 = client_utf8
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect_err("非法 UTF-8 响应应返回 Decode 错误");
    assert!(matches!(
        err_utf8,
        CommunityError::Decode { ref message, .. } if message.contains("UTF-8")
    ));
}

#[tokio::test]
async fn schema_drift_allows_unknown_fields_and_rejects_broken_payload_cleanly() {
    // 1. 新增未知字段不应导致反序列化失败
    let base_extra = spawn_raw_server(|| RawHttpReply {
        status_line: "200 OK",
        headers: vec![("Content-Type", "application/json".to_owned())],
        body: br#"{
            "code": 0,
            "data": {
                "list": [{
                    "uuid": "cfg-new-fields",
                    "title": "Forward Compat",
                    "futureFieldObject": {"nested": [1, 2, 3]},
                    "futureFlag": true
                }],
                "total": "1",
                "futureCursor": "opaque"
            }
        }"#
        .to_vec(),
    })
    .await;
    let client_extra =
        CommunityClient::with_base_urls(&base_extra, &base_extra).expect("构建客户端失败");
    let page = client_extra
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect("上游新增未知字段应平滑兼容");
    assert_eq!(page.list.len(), 1);
    assert_eq!(page.list[0].id, "cfg-new-fields");

    // 2. 破坏性 Schema 漂移（缺少必需 uuid/id 字段）应返回结构化 Decode 错误
    let base_broken = spawn_raw_server(|| RawHttpReply {
        status_line: "200 OK",
        headers: vec![("Content-Type", "application/json".to_owned())],
        body: br#"{"code":0,"data":{"list":[{"title":"Missing ID"}],"total":1}}"#.to_vec(),
    })
    .await;
    let client_broken =
        CommunityClient::with_base_urls(&base_broken, &base_broken).expect("构建客户端失败");
    let err_broken = client_broken
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect_err("破坏性 Schema 漂移应返回 Decode 错误");
    assert!(matches!(err_broken, CommunityError::Decode { .. }));

    // 3. 业务码非 0/200 应透传 ApiError 而非静默返回空列表
    let base_biz = spawn_raw_server(|| RawHttpReply {
        status_line: "200 OK",
        headers: vec![("Content-Type", "application/json".to_owned())],
        body: r#"{"code":5003,"desc":"上游维护中","data":null}"#.as_bytes().to_vec(),
    })
    .await;
    let client_biz = CommunityClient::with_base_urls(&base_biz, &base_biz).expect("构建客户端失败");
    let err_biz = client_biz
        .list_peq_configs(&PeqListQuery::for_mm3a())
        .await
        .expect_err("非成功业务码应返回 ApiError");
    assert!(matches!(
        err_biz,
        CommunityError::ApiError {
            code: 5003,
            ref message,
            ..
        } if message == "上游维护中"
    ));
}

#[tokio::test]
async fn w115b_community_error_envelope_without_data_returns_api_error() {
    use mm3a_community::{AccountSessionTokens, CommunityCommentCreateRequest};

    // P1-23: 省略 "data" 字段但含非零 code 的 JSON 错误信封一律拦截为 ApiError。
    let base_no_data = spawn_raw_server(|| RawHttpReply {
        status_line: "200 OK",
        headers: vec![("Content-Type", "application/json".to_owned())],
        body: r#"{"code":4003,"message":"敏感词拦截"}"#.as_bytes().to_vec(),
    })
    .await;
    let client_no_data =
        CommunityClient::with_base_urls(&base_no_data, &base_no_data).expect("构建客户端");
    client_no_data
        .auth_manager()
        .set_session(AccountSessionTokens {
            access_token: "tok-valid".to_owned(),
            refresh_token: "ref-valid".to_owned(),
            expires_at_unix_sec: u64::MAX / 2,
        })
        .await;
    for err in [
        client_no_data
            .list_peq_configs(&PeqListQuery::for_mm3a())
            .await
            .expect_err("list_peq_configs must fail on non-zero code without data"),
        client_no_data
            .get_account_profile()
            .await
            .expect_err("get_account_profile must fail on non-zero code without data"),
        client_no_data
            .create_peq_comment_typed(&CommunityCommentCreateRequest::single(
                "preset-1", "hello", 5,
            ))
            .await
            .expect_err("create_peq_comment_typed must fail on non-zero code without data"),
    ] {
        assert!(
            matches!(err, CommunityError::ApiError { code: 4003, ref message, .. } if message == "敏感词拦截"),
            "期望 ApiError(4003, 敏感词拦截)，实际：{err:?}"
        );
    }
}

#[tokio::test]
async fn w115b_community_account_switch_clears_previous_profile_and_logout_clears_expired() {
    use mm3a_community::{
        AccountLoginRequest, AccountSessionTokens, CommunityClientConfig, CommunityRegion,
        CredentialStore, InMemoryCredentialStore,
    };

    // P1-24: 无注销切号严禁残留前任账号 email / avatar_path。
    let call_idx = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let call_idx_srv = Arc::clone(&call_idx);
    let base_switch = spawn_raw_server(move || {
        let idx = call_idx_srv.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let body = if idx == 0 {
            r#"{"code":0,"data":{"token":"tok-a","refreshToken":"ref-a","uuid":"user-a","username":"Alice","email":"alice@example.com","profilePic":"https://cdn.example/a.png"}}"#
        } else {
            r#"{"code":0,"data":{"token":"tok-b","refreshToken":"ref-b","uuid":"user-b","username":"Bob"}}"#
        };
        RawHttpReply {
            status_line: "200 OK",
            headers: vec![("Content-Type", "application/json".to_owned())],
            body: body.as_bytes().to_vec(),
        }
    })
    .await;
    let store = Arc::new(InMemoryCredentialStore::default());
    let mut switch_cfg = CommunityClientConfig::for_region(CommunityRegion::Global);
    switch_cfg.catalog_api_base = Some(base_switch.clone());
    switch_cfg.community_api_base = Some(base_switch);
    switch_cfg.credential_store = Some(store.clone());
    let client_switch = CommunityClient::with_config(switch_cfg).expect("build switch client");
    client_switch
        .login_with_profile(&AccountLoginRequest {
            account: "alice@example.com".to_owned(),
            password: "pw".to_owned(),
        })
        .await
        .expect("login A");
    assert_eq!(
        client_switch.auth_manager().email().await.as_deref(),
        Some("alice@example.com")
    );
    client_switch
        .login_with_profile(&AccountLoginRequest {
            account: "bob".to_owned(),
            password: "pw".to_owned(),
        })
        .await
        .expect("login B without logout");
    assert_eq!(client_switch.auth_manager().email().await, None);
    assert_eq!(client_switch.auth_manager().avatar_path().await, None);
    let saved_b = store
        .load(CommunityRegion::Global)
        .expect("load store")
        .expect("saved B");
    assert_eq!(saved_b.email, None);
    assert_eq!(saved_b.avatar_path, None);

    // P1-25: Token 过期且 /refresh 返回 401 时 logout() 仍必须清空本地会话与持久化凭据。
    let base_logout = spawn_raw_server(|| RawHttpReply {
        status_line: "401 Unauthorized",
        headers: vec![("Content-Type", "application/json".to_owned())],
        body: br#"{"code":401,"message":"expired"}"#.to_vec(),
    })
    .await;
    let logout_store = Arc::new(InMemoryCredentialStore::default());
    let client_logout = CommunityClient::with_base_urls(&base_logout, &base_logout)
        .expect("build logout client")
        .with_credential_store(logout_store.clone());
    client_logout
        .auth_manager()
        .persist_session(
            AccountSessionTokens {
                access_token: "expired-tok".to_owned(),
                refresh_token: "dead-ref".to_owned(),
                expires_at_unix_sec: 1,
            },
            Some("u***".to_owned()),
        )
        .await
        .expect("seed expired session");
    let _ = client_logout.logout().await;
    assert!(client_logout.auth_manager().current().await.is_none());
    assert!(
        logout_store
            .load(CommunityRegion::Cn)
            .expect("load after logout")
            .is_none(),
        "logout 必须无条件清除持久化凭据"
    );
}

#[test]
fn w115b_corrupt_fallback_credential_file_is_removed_on_save_and_delete() {
    use mm3a_community::{
        AccountSessionTokens, CommunityRegion, CredentialStore, InMemoryCredentialStore,
        IsolatedFileCredentialStore, LayeredCredentialStore, StoredRegionCredentials,
    };

    // P1-26: 损坏回退凭据文件不得导致 LayeredCredentialStore::save 脑裂或 delete 失败。
    let tmp_dir = std::env::temp_dir().join(format!("mm3a-w115b-cred-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let fallback = IsolatedFileCredentialStore::new(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create temp cred dir");
    std::fs::write(fallback.file_path(), b"{corrupt").expect("write corrupt fallback");
    assert!(fallback.file_path().exists());

    let primary = Arc::new(InMemoryCredentialStore::default());
    let layered = LayeredCredentialStore::new(Some(primary), Arc::new(fallback));
    let creds = StoredRegionCredentials::new(
        CommunityRegion::Global,
        Some("b***".to_owned()),
        AccountSessionTokens {
            access_token: "tok-layered".to_owned(),
            refresh_token: "ref-layered".to_owned(),
            expires_at_unix_sec: u64::MAX / 2,
        },
    );
    layered
        .save(&creds)
        .expect("save must succeed even when fallback file is corrupt");
    let fallback_check = IsolatedFileCredentialStore::new(&tmp_dir);
    assert!(
        !fallback_check.file_path().exists(),
        "损坏回退文件必须在 Keychain 写入成功后被清理"
    );
    assert_eq!(
        layered
            .load(CommunityRegion::Global)
            .expect("load saved")
            .map(|c| c.tokens.access_token.clone()),
        Some("tok-layered".to_owned())
    );

    std::fs::write(fallback_check.file_path(), b"{corrupt-again")
        .expect("rewrite corrupt fallback");
    fallback_check
        .delete(CommunityRegion::Global)
        .expect("delete must remove corrupt file cleanly");
    assert!(!fallback_check.file_path().exists());
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn send_for_value_rejects_http_200_business_error_codes_and_preserves_credentials_on_delete_account()
 {
    use mm3a_community::{
        AccountSessionTokens, CommunityClientConfig, CommunityPeqConfig, CommunityRegion,
        CredentialStore, InMemoryCredentialStore,
    };

    let base = spawn_raw_server(|| RawHttpReply {
        status_line: "200 OK",
        headers: vec![("Content-Type", "application/json".to_owned())],
        body: br#"{"code":6004,"desc":"token expired","data":null}"#.to_vec(),
    })
    .await;

    let store = Arc::new(InMemoryCredentialStore::new());
    let mut cfg = CommunityClientConfig::for_region(CommunityRegion::Cn);
    cfg.catalog_api_base = Some(base.clone());
    cfg.community_api_base = Some(base);
    cfg.credential_store = Some(Arc::clone(&store) as Arc<dyn CredentialStore>);
    let client = CommunityClient::with_config(cfg).expect("build client");
    client
        .auth_manager()
        .persist_session(
            AccountSessionTokens {
                access_token: "tok-active".to_owned(),
                refresh_token: "ref-active".to_owned(),
                expires_at_unix_sec: u64::MAX / 2,
            },
            Some("al***@example.com".to_owned()),
        )
        .await
        .expect("persist initial session");

    let cfg_payload = CommunityPeqConfig {
        title: "Test".to_owned(),
        ..CommunityPeqConfig::default()
    };
    for (op_name, err) in [
        (
            "add_peq_like",
            client
                .add_peq_like("p1")
                .await
                .expect_err("add_peq_like must reject code 6004"),
        ),
        (
            "cancel_peq_like",
            client
                .cancel_peq_like("p1")
                .await
                .expect_err("cancel_peq_like must reject code 6004"),
        ),
        (
            "add_peq_favorite",
            client
                .add_peq_favorite("p1")
                .await
                .expect_err("add_peq_favorite must reject code 6004"),
        ),
        (
            "delete_peq_config",
            client
                .delete_peq_config("p1")
                .await
                .expect_err("delete_peq_config must reject code 6004"),
        ),
        (
            "create_peq_config",
            client
                .create_peq_config(&cfg_payload)
                .await
                .expect_err("create_peq_config must reject code 6004"),
        ),
        (
            "get_mine",
            client
                .get_mine()
                .await
                .expect_err("get_mine must reject code 6004"),
        ),
        (
            "delete_account",
            client
                .delete_account()
                .await
                .expect_err("delete_account must reject code 6004"),
        ),
    ] {
        assert!(
            matches!(err, CommunityError::ApiError { code: 6004, ref message, .. } if message == "token expired"),
            "{op_name} 应返回 ApiError(6004)，实际：{err:?}"
        );
    }

    assert!(
        client.auth_manager().current().await.is_some(),
        "delete_account 返回业务错误码 6004 时不得清空本地内存会话"
    );
    assert!(
        store
            .load(CommunityRegion::Cn)
            .expect("read store")
            .is_some(),
        "delete_account 返回业务错误码 6004 时不得清空持久化凭据"
    );
}

#[tokio::test]
async fn retry_idempotent_get_retries_transient_502_and_stops_on_non_retryable_404() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let hits_502 = Arc::new(AtomicUsize::new(0));
    let hits_502_srv = Arc::clone(&hits_502);
    let base_502 = spawn_raw_server(move || {
        let n = hits_502_srv.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            RawHttpReply {
                status_line: "502 Bad Gateway",
                headers: vec![("Content-Type", "text/plain".to_owned())],
                body: b"transient".to_vec(),
            }
        } else {
            RawHttpReply {
                status_line: "200 OK",
                headers: vec![("Content-Type", "application/json".to_owned())],
                body: br#"{"code":0,"data":{"list":[],"total":0}}"#.to_vec(),
            }
        }
    })
    .await;
    let query = PeqListQuery::for_mm3a();
    let client_502 = CommunityClient::with_base_urls(&base_502, &base_502).expect("build client");
    let page = client_502
        .retry_idempotent_get(2, || client_502.list_peq_configs(&query))
        .await
        .expect("首次 502 重试后应成功");
    assert_eq!(page.total, 0);
    assert_eq!(hits_502.load(Ordering::SeqCst), 2);

    let hits_404 = Arc::new(AtomicUsize::new(0));
    let hits_404_srv = Arc::clone(&hits_404);
    let base_404 = spawn_raw_server(move || {
        hits_404_srv.fetch_add(1, Ordering::SeqCst);
        RawHttpReply {
            status_line: "404 Not Found",
            headers: vec![("Content-Type", "application/json".to_owned())],
            body: br#"{"message":"missing"}"#.to_vec(),
        }
    })
    .await;
    let client_404 = CommunityClient::with_base_urls(&base_404, &base_404).expect("build client");
    let err_404 = client_404
        .retry_idempotent_get(2, || client_404.list_peq_configs(&query))
        .await
        .expect_err("404 不可重试，应立即失败");
    assert!(matches!(err_404, CommunityError::NotFound { .. }));
    assert_eq!(hits_404.load(Ordering::SeqCst), 1);
}
