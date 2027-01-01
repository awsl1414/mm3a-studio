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
