use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use mm3a_community::{
    CommunityClient, CommunityClientConfig, CommunityError, CommunityRegion,
    EXPECTED_MM3A_FOT_SIZE_BYTES, MISLABELED_122_SIZE_BYTES, MISLABELED_122_UUID,
    MM3A_OFFICIAL_125_UUID, OtaReleaseEntry, select_mm3a_official_release,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct StubResp {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    extra_headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl StubResp {
    fn json(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            reason: if status == 200 { "OK" } else { "Error" },
            content_type: "application/json",
            extra_headers: Vec::new(),
            body: body.into().into_bytes(),
        }
    }

    fn bin(status: u16, body: Vec<u8>) -> Self {
        Self {
            status,
            reason: match status {
                200 => "OK",
                404 => "Not Found",
                502 => "Bad Gateway",
                _ => "Error",
            },
            content_type: "application/octet-stream",
            extra_headers: Vec::new(),
            body,
        }
    }
}

async fn spawn_server<F>(handler: F) -> (String, Arc<AtomicUsize>)
where
    F: Fn(&str) -> StubResp + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定测试端口失败");
    let addr = listener.local_addr().expect("获取监听地址失败");
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_srv = Arc::clone(&hits);
    let handler = Arc::new(handler);

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let handler = Arc::clone(&handler);
            let hits_conn = Arc::clone(&hits_srv);
            tokio::spawn(async move {
                let mut buf = vec![0_u8; 8192];
                let Ok(n) = stream.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                hits_conn.fetch_add(1, Ordering::SeqCst);
                let head = String::from_utf8_lossy(&buf[..n]);
                let target = head
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/");
                let resp = handler(target);
                let mut header = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    resp.status,
                    resp.reason,
                    resp.content_type,
                    resp.body.len()
                );
                for (k, v) in resp.extra_headers {
                    header.push_str(k);
                    header.push_str(": ");
                    header.push_str(&v);
                    header.push_str("\r\n");
                }
                header.push_str("\r\n");
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(&resp.body).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    (format!("http://{addr}"), hits)
}

fn client_for_local_base(api_base: &str, cdn_base: &str) -> CommunityClient {
    let cfg = CommunityClientConfig {
        region: CommunityRegion::Cn,
        catalog_api_base: Some(api_base.to_owned()),
        community_api_base: Some(api_base.to_owned()),
        cdn_base: Some(cdn_base.to_owned()),
        ..CommunityClientConfig::default()
    };
    CommunityClient::with_config(cfg).expect("构建本地测试客户端失败")
}

const EXPECTED_FOT_LEN: usize = 857_088;

#[tokio::test]
async fn ota_and_products_decode_online_envelope_filter_models_and_select_125() {
    assert_eq!(EXPECTED_FOT_LEN as u64, EXPECTED_MM3A_FOT_SIZE_BYTES);
    let expected_fot = vec![0x42_u8; EXPECTED_FOT_LEN];
    let expected_fot_srv = expected_fot.clone();

    let (base, _hits) = spawn_server(move |target| match target {
        "/api/v1/ota-configs/all" => StubResp::json(
            200,
            format!(
                r#"{{
                    "code": 0,
                    "desc": "success",
                    "data": [
                        {{"uuid":"edge2-125","status":1,"name":"EDGE2 1.2.5","file":"ota-config-file/edge2.fot","version":"1.2.5","desc":"other"}},
                        {{"uuid":"moca-125","status":1,"name":"MOCA 1.2.5","file":"ota-config-file/moca.fot","version":"1.2.5","desc":"other"}},
                        {{"uuid":"{MM3A_OFFICIAL_125_UUID}","status":1,"name":"MM3A 1.2.5","file":"ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot","version":"1.2.5","desc":"Dim LED"}},
                        {{"uuid":"mm3a-124","status":1,"name":"mm3a 1.2.4","file":"ota-config-file/mm3a124.fot","version":"1.2.4","desc":"prev"}},
                        {{"uuid":"{MISLABELED_122_UUID}","status":1,"name":"MM3A 1.2.2","file":"ota-config-file/JKyA4194V462DruyI36F6.bin","version":"1.2.2","desc":"bad","sizeBytes":{MISLABELED_122_SIZE_BYTES}}}
                    ]
                }}"#
            ),
        ),
        "/api/v1/products/all" => StubResp::json(
            200,
            r#"{"code":0,"desc":"success","data":[{"uuid":"7898e618-1559-4bf4-8edc-79924a796906","model":"MD-SP-007","name":"MM3A","isSpeaker":true,"hasotaconfig":true}]}"#,
        ),
        "/ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot" => StubResp::bin(200, expected_fot_srv.clone()),
        _ => StubResp::bin(404, b"missing".to_vec()),
    })
    .await;

    let client = client_for_local_base(&base, &base);

    let products = client
        .list_products()
        .await
        .expect("products 信封应解码成功");
    assert_eq!(products.len(), 1);
    assert_eq!(products[0].name, "MM3A");

    let report = client
        .fetch_mm3a_ota_releases()
        .await
        .expect("ota-configs 信封应解码成功");
    assert_eq!(report.accepted.len(), 2);
    assert_eq!(report.rejected_mislabeled.len(), 1);
    assert_eq!(report.rejected_mislabeled[0].uuid, MISLABELED_122_UUID);
    assert!(
        report
            .accepted
            .iter()
            .all(|e| !e.name.contains("EDGE2") && !e.name.contains("MOCA"))
    );

    let selected = select_mm3a_official_release(&report, "1.2.5").expect("应精准选中 MM3A 1.2.5");
    assert_eq!(selected.uuid, MM3A_OFFICIAL_125_UUID);

    let (entry, bytes) = client
        .fetch_and_download_mm3a_official_fot("1.2.5")
        .await
        .expect("一键发现并下载 1.2.5 应成功");
    assert_eq!(entry.uuid, MM3A_OFFICIAL_125_UUID);
    assert_eq!(bytes.len(), EXPECTED_FOT_LEN);
    assert_eq!(bytes, expected_fot);

    assert!(matches!(
        client.fetch_and_download_mm3a_official_fot("9.9.9").await,
        Err(CommunityError::NotFound { .. })
    ));
    assert!(matches!(
        client.fetch_and_download_mm3a_official_fot("  ").await,
        Err(CommunityError::InvalidPathSegment {
            param: "target_version",
            ..
        })
    ));
}

#[tokio::test]
async fn ota_and_products_surface_nonzero_envelope_code_as_api_error() {
    let (base, _hits) = spawn_server(|target| match target {
        "/api/v1/ota-configs/all" => {
            StubResp::json(200, r#"{"code":5001,"desc":"ota unavailable","data":[]}"#)
        }
        "/api/v1/products/all" => {
            StubResp::json(200, r#"{"code":4002,"desc":"catalog denied","data":[]}"#)
        }
        _ => StubResp::bin(404, Vec::new()),
    })
    .await;

    let client = client_for_local_base(&base, &base);
    assert!(matches!(
        client.fetch_mm3a_ota_releases().await,
        Err(CommunityError::ApiError { code: 5001, .. })
    ));
    assert!(matches!(
        client.list_products().await,
        Err(CommunityError::ApiError { code: 4002, .. })
    ));
}

fn make_ota_entry(
    uuid: &str,
    version: &str,
    file: &str,
    size_bytes: Option<u64>,
) -> OtaReleaseEntry {
    OtaReleaseEntry {
        uuid: uuid.to_owned(),
        name: "MM3A 1.2.5".to_owned(),
        version: version.to_owned(),
        file: file.to_owned(),
        desc: String::new(),
        status: Some(1),
        size_bytes,
        product_uuid: None,
        parent_uuid: None,
    }
}

#[tokio::test]
async fn download_official_ota_fot_rejects_e10_and_ssrf_before_request() {
    let (base, hits) = spawn_server(|_| StubResp::bin(200, vec![0xAA_u8; EXPECTED_FOT_LEN])).await;
    let client = client_for_local_base(&base, &base);

    let e10 = make_ota_entry(
        MISLABELED_122_UUID,
        "1.2.2",
        "ota-config-file/JKyA4194V462DruyI36F6.bin",
        Some(MISLABELED_122_SIZE_BYTES),
    );
    assert!(matches!(
        client.download_official_ota_fot(&e10).await,
        Err(CommunityError::InvalidPathSegment {
            param: "ota_release",
            ..
        })
    ));

    for bad_file in [
        "https://evil.example.com/ota-config-file/a.fot",
        "https://cdn-service.moondroplab.tech/ota-config-file/a.fot",
        "https://cdn.moondroplab.tech:8443/ota-config-file/a.fot",
        "http://cdn.moondroplab.tech/ota-config-file/a.fot",
        "https://user:pass@cdn.moondroplab.tech/ota-config-file/a.fot",
        "ota-config-file/../secret.fot",
    ] {
        let entry = make_ota_entry("bad-url", "1.2.5", bad_file, None);
        assert!(
            matches!(
                client.download_official_ota_fot(&entry).await,
                Err(CommunityError::InvalidPathSegment { param: "file", .. })
            ),
            "应拒绝非法 URL/路径：{bad_file}"
        );
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn download_official_ota_fot_enforces_size_bounds_redirects_and_http_errors() {
    let (api_base, api_hits_srv) =
        spawn_server(|_| StubResp::bin(200, vec![1_u8; EXPECTED_FOT_LEN])).await;
    let redirect_to_api = format!("{api_base}/ota-config-file/redirected.fot");
    let redirect_to_api_srv = redirect_to_api.clone();

    let (cdn_base, _cdn_hits) = spawn_server(move |target| match target {
        "/ota-config-file/truncated.fot" => StubResp::bin(200, vec![0xAA_u8; EXPECTED_FOT_LEN - 1]),
        "/ota-config-file/oversized.fot" => StubResp::bin(200, vec![0xBB_u8; 2 * 1024 * 1024 + 1]),
        "/ota-config-file/redir-evil.fot" => StubResp {
            status: 302,
            reason: "Found",
            content_type: "text/plain",
            extra_headers: vec![(
                "Location",
                "https://evil.example.com/ota-config-file/evil.fot".to_owned(),
            )],
            body: Vec::new(),
        },
        "/ota-config-file/redir-api.fot" => StubResp {
            status: 302,
            reason: "Found",
            content_type: "text/plain",
            extra_headers: vec![("Location", redirect_to_api_srv.clone())],
            body: Vec::new(),
        },
        "/ota-config-file/boom.fot" => StubResp::bin(502, b"bad gateway".to_vec()),
        "/ota-config-file/gone.fot" => StubResp::bin(404, b"not found".to_vec()),
        _ => StubResp::bin(404, Vec::new()),
    })
    .await;

    let client = client_for_local_base(&api_base, &cdn_base);

    let truncated = make_ota_entry("trunc", "1.2.5", "ota-config-file/truncated.fot", None);
    assert!(matches!(
        client.download_official_ota_fot(&truncated).await,
        Err(CommunityError::Decode { .. })
    ));
    let oversized = make_ota_entry("over", "1.2.5", "ota-config-file/oversized.fot", None);
    assert!(matches!(
        client.download_official_ota_fot(&oversized).await,
        Err(CommunityError::Decode { .. })
    ));

    let redir_evil = make_ota_entry("re1", "1.2.5", "ota-config-file/redir-evil.fot", None);
    assert!(matches!(
        client.download_official_ota_fot(&redir_evil).await,
        Err(CommunityError::Transport { .. })
    ));
    let redir_api = make_ota_entry("re2", "1.2.5", "ota-config-file/redir-api.fot", None);
    assert!(matches!(
        client.download_official_ota_fot(&redir_api).await,
        Err(CommunityError::Transport { .. })
    ));
    assert_eq!(
        api_hits_srv.load(Ordering::SeqCst),
        0,
        "静态 CDN 重定向到 API 域名必须在发包前被 cdn_http 策略拦截，杜绝 Blind SSRF"
    );

    let boom = make_ota_entry("b502", "1.2.5", "ota-config-file/boom.fot", None);
    assert!(matches!(
        client.download_official_ota_fot(&boom).await,
        Err(CommunityError::ServerError { status: 502, .. })
    ));
    let gone = make_ota_entry("g404", "1.2.5", "ota-config-file/gone.fot", None);
    assert!(matches!(
        client.download_official_ota_fot(&gone).await,
        Err(CommunityError::NotFound { .. })
    ));
}

#[tokio::test]
async fn download_official_ota_fot_classifies_waf_html_as_retryable_transport_and_keeps_e10_decode()
{
    let (cdn_base, _hits) = spawn_server(|target| match target {
        "/ota-config-file/waf-header.fot" => StubResp {
            status: 200,
            reason: "OK",
            content_type: "text/html; charset=utf-8",
            extra_headers: Vec::new(),
            body: b"<html><body>blocked</body></html>".to_vec(),
        },
        "/ota-config-file/waf-body.fot" => {
            StubResp::bin(200, b"  \n<!DOCTYPE html><html>challenge</html>".to_vec())
        }
        "/ota-config-file/e10-qualcomm.fot" => {
            let mut body =
                vec![0_u8; usize::try_from(MISLABELED_122_SIZE_BYTES).unwrap_or(1_701_412)];
            body[..8].copy_from_slice(b"APPUHDR5");
            StubResp::bin(200, body)
        }
        _ => StubResp::bin(404, Vec::new()),
    })
    .await;

    let client = client_for_local_base(&cdn_base, &cdn_base);
    let waf_header = make_ota_entry("wh", "1.2.5", "ota-config-file/waf-header.fot", None);
    assert!(matches!(
        client.download_official_ota_fot(&waf_header).await,
        Err(CommunityError::Transport { .. })
    ));

    let waf_body = make_ota_entry("wb", "1.2.5", "ota-config-file/waf-body.fot", None);
    assert!(matches!(
        client.download_official_ota_fot(&waf_body).await,
        Err(CommunityError::Transport { .. })
    ));

    let e10 = make_ota_entry("e10", "1.2.5", "ota-config-file/e10-qualcomm.fot", None);
    assert!(matches!(
        client.download_official_ota_fot(&e10).await,
        Err(CommunityError::Decode { .. })
    ));
}

#[tokio::test]
async fn download_official_ota_fot_rejects_non_mm3a_product_entry_before_network() {
    let (base, hits) = spawn_server(|_| StubResp::bin(200, vec![0xAA_u8; EXPECTED_FOT_LEN])).await;
    let client = client_for_local_base(&base, &base);

    let non_mm3a = OtaReleaseEntry {
        uuid: "edge2-125".to_owned(),
        name: "EDGE2 1.2.5".to_owned(),
        version: "1.2.5".to_owned(),
        file: "ota-config-file/edge2.fot".to_owned(),
        desc: "other product".to_owned(),
        status: Some(1),
        size_bytes: Some(EXPECTED_MM3A_FOT_SIZE_BYTES),
        product_uuid: Some("00000000-0000-0000-0000-000000000000".to_owned()),
        parent_uuid: None,
    };
    assert!(
        non_mm3a.rejection_reason().is_none(),
        "前置条件：该非 MM3A 条目本身满足 .fot 扩展名与体积校验"
    );
    let err = client
        .download_official_ota_fot(&non_mm3a)
        .await
        .expect_err("非 MM3A 产品线固件必须被 download_official_ota_fot Fail-Closed 拒绝");
    assert!(matches!(
        err,
        CommunityError::InvalidPathSegment {
            param: "ota_release",
            ..
        }
    ));
    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "非 MM3A 产品线固件拦截必须在发起网络请求前触发"
    );
}
