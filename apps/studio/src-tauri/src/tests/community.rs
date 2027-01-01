#![allow(unused_imports)]
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mm3a_core::{
    AmbientEffectIntensity, AmbientVisualEffect, CoreError, NotificationCategoryPreferences,
    NotificationPreferences, OtaError, StudioLocale, StudioTheme,
};
use mm3a_fot::FotError;
use mm3a_protocol::{
    DebugRingLog, DeviceCapabilities, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig,
    LedMode, PeqBand, ProtocolError, SleepConfig,
};
use serde::{Deserialize, Serialize};

use super::fixtures::*;
use super::harness::*;
use crate::dto::{
    AiStatusDto, CommunityRegionDto, CommunityRegisterResultDto, DebugRamSnapshotDto,
    DebugRingEventDto, MaintenanceReportDto, NotificationCategoryDto, NotificationPermissionDto,
    NotificationSkipReasonDto, PlatformCapabilities, PlatformFormFactor,
    SendSystemNotificationRequest,
};
use crate::error::{CommandError, ErrorCode};
use crate::notifications::{
    DEVICE_CONNECTION_COOLDOWN_MS, NotificationRuntimeState, TRAY_MINIMIZE_HINT_DEDUPE_KEY,
    evaluate_dispatch_gate,
};
use crate::prefs_store::FilePreferenceStore;
use crate::state::{
    StorageMaintenanceState, StudioSnapshotDto, StudioState, VisualPreferencesDto,
    default_peq_bands, require_daemon_rpc_bool, require_daemon_rpc_u8, require_daemon_rpc_u16,
    volume_step_to_db,
};
use crate::switch_policy::{SwitchPolicyEntry, switch_policy_table_for_track};
#[cfg(desktop)]
use crate::tray::{
    CloseOrQuitDecision, POPOVER_BLUR_DEBOUNCE, POPOVER_BLUR_DEBOUNCE_WAYLAND, POPOVER_WINDOW_SIZE,
    PopoverAction, PopoverToggleTracker, decide_close_or_quit, popover_blur_debounce, tray_strings,
};

#[tokio::test]
async fn community_guards_redact_secrets_and_enforce_auth_requirements() {
    use crate::dto::{
        CommunityAuthMode, CommunityLoginRequest, CommunityRegionDto, PublishPresetRequest,
    };

    let req = CommunityLoginRequest {
        region: CommunityRegionDto::Cn,
        auth_mode: CommunityAuthMode::Password,
        account: "user@example.com".to_owned(),
        secret: "SuperSecretPassword123!".to_owned(),
    };
    let debug_text = format!("{req:?}");
    assert!(!debug_text.contains("SuperSecretPassword123!"));
    assert!(debug_text.contains("[REDACTED]"));

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        "http://127.0.0.1:1".to_owned(),
    );

    let session = state.get_community_session().await.unwrap();
    assert!(!session.signed_in);

    // 空账号或密钥 -> community_credentials_required
    let empty_login = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "   ".to_owned(),
            secret: String::new(),
        })
        .await
        .unwrap_err();
    assert_eq!(empty_login.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&empty_login),
        Some("community_credentials_required")
    );

    // 未登录点赞/发布 -> community_auth_required
    let like_err = state.toggle_community_like("preset-1").await.unwrap_err();
    assert_eq!(like_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&like_err), Some("community_auth_required"));

    let pub_err = state
        .publish_community_preset(PublishPresetRequest {
            title: "My VDSF".to_owned(),
            summary: "Nearfield".to_owned(),
            tag: "Monitor".to_owned(),
            region: CommunityRegionDto::Cn,
            bands: default_peq_bands(),
            pre_gain_db: -2.0,
        })
        .await
        .unwrap_err();
    assert_eq!(pub_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&pub_err), Some("community_auth_required"));
}

#[tokio::test]
async fn bridge_atomic_temp_names_are_unique_and_community_code_login_rejected() {
    use crate::bridge::{next_atomic_temp_path, write_bytes_atomically};
    use crate::dto::{CommunityAuthMode, CommunityLoginRequest, CommunityRegionDto};

    let tmp_dir = unique_temp_dir("atomic-write-seq");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let target = tmp_dir.join("artifact.fot");

    let p1 = next_atomic_temp_path(&target);
    let p2 = next_atomic_temp_path(&target);
    assert_ne!(p1, p2, "同进程连续生成的原子写临时文件名必须全局唯一");
    let pid_marker = format!(".tmp.{}.", std::process::id());
    assert!(p1.to_string_lossy().contains(&pid_marker));
    assert!(p2.to_string_lossy().contains(&pid_marker));

    write_bytes_atomically(&target, b"hello-mm3a-atomic").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"hello-mm3a-atomic");

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        "http://127.0.0.1:1".to_owned(),
    );
    let code_err = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Code,
            account: "13800138000".to_owned(),
            secret: "123456".to_owned(),
        })
        .await
        .unwrap_err();
    assert_eq!(code_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&code_err),
        Some("community_code_login_unsupported")
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

fn preset_mock_response(
    target: &str,
    hits: &std::sync::atomic::AtomicUsize,
) -> (u16, &'static str, &'static str, String) {
    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
    use std::sync::atomic::Ordering;

    if target.starts_with("/api/v2/peq-configs/all?") {
        if target.contains("?page=") || target.contains("&page=") || target.contains("productuuid=")
        {
            return (
                400,
                "Bad Request",
                "application/json",
                r#"{"statusCode":400,"message":"Bad Request"}"#.to_owned(),
            );
        }
        return (
            200,
            "OK",
            "application/json",
            format!(
                r#"{{"code":0,"desc":"success","data":{{"list":[
                    {{"uuid":"5e6ed30b-13cb-481a-8342-f850904fbd41","title":"钻石桌面调音 Diamond Desktop","file":"peq-config-file/diamond.txt","desc":"Cut-only desktop EQ","like":"15","favorite":"6","downloadcount":"120","productuuid":"{MM3A_PRODUCT_UUID}","productUuid":"{MM3A_PRODUCT_UUID}","username":"thomasc","isLiked":true,"isFeatured":true,"newTags":[{{"uuid":"nt1","title":"监听参考","type":"music"}}]}},
                    {{"uuid":"broken-preset-id","title":"Broken File Preset","file":"peq-config-file/missing.txt","desc":"missing","like":"1","favorite":"0","downloadcount":"0","productUuid":"{MM3A_PRODUCT_UUID}","username":"tester"}},
                    {{"uuid":"ten-band-preset-id","title":"10-Band Headphone Preset","file":"peq-config-file/ten_bands.txt","desc":"too many bands","like":"2","favorite":"0","downloadcount":"3","productUuid":"{MM3A_PRODUCT_UUID}","username":"tester"}}
                ],"total":3}}}}"#
            ),
        );
    }
    if target == "/peq-config-file/diamond.txt" {
        hits.fetch_add(1, Ordering::SeqCst);
        return (
            200,
            "OK",
            "text/plain; charset=utf-8",
            r#"[{"id":"0","frequency":"185","gain":"-4.796875","q":"0.7109375","filter":"4"},{"id":"1","frequency":"365","gain":"16.0","q":"20.0","filter":"0"},{"id":"2","frequency":"100","gain":"-2.5","q":"0.8","filter":"3"}]"#.to_owned(),
        );
    }
    if target == "/peq-config-file/ten_bands.txt" {
        let arr: Vec<String> = (0..10)
            .map(|i| {
                format!(
                    r#"{{"id":"{i}","frequency":"{}","gain":"0","q":"1.0","filter":"0"}}"#,
                    100 + i * 100
                )
            })
            .collect();
        return (
            200,
            "OK",
            "text/plain; charset=utf-8",
            format!("[{}]", arr.join(",")),
        );
    }
    (
        404,
        "Not Found",
        "application/json",
        r#"{"message":"not found"}"#.to_owned(),
    )
}

#[tokio::test]
async fn community_list_presets_fetches_cdn_peq_files_clamps_caches_and_skips_broken() {
    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let peq_file_hits = Arc::new(AtomicUsize::new(0));
    let peq_file_hits_srv = Arc::clone(&peq_file_hits);
    let recorded_targets = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let recorded_targets_srv = Arc::clone(&recorded_targets);

    std::thread::spawn(move || {
        for stream_res in listener.incoming() {
            let Ok(mut stream) = stream_res else { break };
            let hits = Arc::clone(&peq_file_hits_srv);
            let targets = Arc::clone(&recorded_targets_srv);
            std::thread::spawn(move || {
                let mut buf = [0_u8; 4096];
                let Ok(n) = stream.read(&mut buf) else { return };
                if n == 0 {
                    return;
                }
                let head = String::from_utf8_lossy(&buf[..n]);
                let target = head
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or_default()
                    .to_owned();
                if let Ok(mut guard) = targets.lock() {
                    guard.push(target.clone());
                }
                let (status, reason, ct, body) = preset_mock_response(&target, &hits);
                let raw = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(raw.as_bytes());
            });
        }
    });

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        format!("http://{addr}"),
    );
    let page = state
        .list_community_presets(None, None, None, None, None, None)
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.page, 1);
    let p = &page.items[0];
    assert_eq!(p.id, "5e6ed30b-13cb-481a-8342-f850904fbd41");
    assert_eq!(p.tag, "监听参考");
    assert_eq!((p.likes, p.favorites_count, p.downloads), (15, 6, 120));
    assert!(p.liked && p.verified && p.is_featured && p.pre_gain_db <= 0.0);
    assert_eq!(p.bands.len(), 8);
    assert_eq!(p.bands[0].filter_type, FilterType::HighShelf);
    assert!(
        (p.bands[1].gain_db - 12.0).abs() < f32::EPSILON
            && (p.bands[1].q - 10.0).abs() < f32::EPSILON
    );
    assert_eq!(p.bands[2].filter_type, FilterType::LowShelf);
    assert_eq!(p.bands[3].filter_type, FilterType::Peaking);
    assert_eq!(p.bands[3].freq_hz, 1_000);
    assert!((p.bands[3].q - 0.75).abs() < 1e-6);
    assert_eq!(p.bands[3].gain_db, 0.0);
    assert_eq!(peq_file_hits.load(Ordering::SeqCst), 1);

    let page_again = state
        .list_community_presets(None, None, None, None, None, None)
        .await
        .unwrap();
    assert_eq!(page_again.items.len(), 1);
    assert_eq!(peq_file_hits.load(Ordering::SeqCst), 1);

    let targets = recorded_targets.lock().unwrap();
    let list_target = targets
        .iter()
        .find(|t| t.starts_with("/api/v2/peq-configs/all?"))
        .unwrap();
    assert!(
        list_target.contains("pageIndex=1")
            && list_target.contains(&format!("productUuid={MM3A_PRODUCT_UUID}"))
    );
    assert!(list_target.contains("orderType=DOWNLOAD") && list_target.contains("isDesc=true"));
}

#[test]
fn community_error_mapping_distinguishes_network_http_status_and_decode_failures() {
    use mm3a_community::CommunityError;

    // 真实网络超时/传输失败 -> TransportIo + community_network_error
    let timeout_err = CommandError::from(CommunityError::Timeout {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
    });
    assert_eq!(timeout_err.code, ErrorCode::TransportIo);
    assert_eq!(error_reason(&timeout_err), Some("community_network_error"));

    let transport_err = CommandError::from(CommunityError::Transport {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        message: "dns error".to_owned(),
    });
    assert_eq!(transport_err.code, ErrorCode::TransportIo);
    assert_eq!(
        error_reason(&transport_err),
        Some("community_network_error")
    );

    // 404 / 400 / Decode / ApiError 不再伪装成「网络超时」
    let not_found_err = CommandError::from(CommunityError::NotFound {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        message: "Not Found".to_owned(),
    });
    assert_eq!(not_found_err.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&not_found_err), Some("community_not_found"));
    assert_eq!(
        not_found_err
            .details
            .as_ref()
            .and_then(|d| d.get("status"))
            .and_then(serde_json::Value::as_u64),
        Some(404)
    );

    let bad_req_err = CommandError::from(CommunityError::HttpStatus {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        status: 400,
        message: "Bad Request".to_owned(),
    });
    assert_eq!(bad_req_err.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&bad_req_err), Some("community_http_status"));
    assert_eq!(
        bad_req_err
            .details
            .as_ref()
            .and_then(|d| d.get("status"))
            .and_then(serde_json::Value::as_u64),
        Some(400)
    );

    let decode_err = CommandError::from(CommunityError::Decode {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        message: "missing field".to_owned(),
    });
    assert_eq!(decode_err.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&decode_err), Some("community_decode_error"));

    let rate_err = CommandError::from(CommunityError::RateLimited {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        retry_after_secs: Some(30),
        message: "too many requests".to_owned(),
    });
    assert_eq!(rate_err.code, ErrorCode::TransportIo);
    assert_eq!(error_reason(&rate_err), Some("community_rate_limited"));

    let server_err = CommandError::from(CommunityError::ServerError {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        status: 502,
        message: "bad gateway".to_owned(),
    });
    assert_eq!(server_err.code, ErrorCode::TransportIo);
    assert_eq!(error_reason(&server_err), Some("community_server_error"));
}

#[test]
fn community_auth_api_codes_and_phone_password_error_map_precisely() {
    use mm3a_community::CommunityError;

    for (code, expected_reason) in [
        (1001, "community_invalid_credentials"),
        (1002, "community_username_exists"),
        (1003, "community_email_exists"),
        (1005, "community_account_disabled"),
        (1007, "community_code_expired"),
        (1008, "community_code_invalid"),
        (6001, "community_account_not_found"),
        (6002, "community_phone_not_bound"),
        (6004, "community_auth_required"),
        (6005, "community_auth_required"),
    ] {
        let mapped = CommandError::from(CommunityError::ApiError {
            endpoint: "POST api/v2/account/login".to_owned(),
            code,
            message: "business error".to_owned(),
        });
        assert_eq!(mapped.code, ErrorCode::InvalidArgs);
        assert_eq!(error_reason(&mapped), Some(expected_reason));
    }

    let phone_pw_err = CommandError::from(CommunityError::PhonePasswordUnsupported);
    assert_eq!(phone_pw_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&phone_pw_err),
        Some("community_phone_password_unsupported")
    );

    let invalid_auth_err = CommandError::from(CommunityError::InvalidAuthInput {
        field: "password",
        reason: "length".to_owned(),
    });
    assert_eq!(invalid_auth_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&invalid_auth_err),
        Some("community_invalid_args")
    );

    let api_err = CommandError::from(CommunityError::ApiError {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        code: 9999,
        message: "unknown business error".to_owned(),
    });
    assert_eq!(api_err.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&api_err), Some("community_api_error"));
}

#[test]
fn community_web_url_whitelist_and_register_request_redaction() {
    use crate::bridge::resolve_community_web_url;
    use crate::dto::CommunityRegisterRequest;

    assert_eq!(
        resolve_community_web_url(CommunityRegionDto::Cn),
        "https://hub.moondroplab.tech/"
    );
    assert_eq!(
        resolve_community_web_url(CommunityRegionDto::En),
        "https://hub.moondroplab.com/"
    );
    assert_eq!(
        resolve_community_web_url(CommunityRegionDto::Kr),
        "https://hub.moondroplab.com/"
    );
    assert_eq!(
        resolve_community_web_url(CommunityRegionDto::Jp),
        "https://hub.moondrop.co.jp/"
    );

    let reg_req = CommunityRegisterRequest {
        region: CommunityRegionDto::Cn,
        username: "demo_listener".to_owned(),
        email: "user@example.invalid".to_owned(),
        password: "DemoPass123".to_owned(),
        code: "847291".to_owned(),
    };
    let dbg = format!("{reg_req:?}");
    assert!(!dbg.contains("DemoPass123"));
    assert!(!dbg.contains("847291"));
    assert!(dbg.contains("[REDACTED]"));
}

#[tokio::test]
async fn community_register_email_code_and_login_nickname_end_to_end() {
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    use crate::dto::{CommunityAuthMode, CommunityLoginRequest, CommunityRegisterRequest};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_handle = tokio::spawn(async move {
        for _ in 0..4 {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let req_text = read_full_http_request(&mut stream).await;
            let first_line = req_text.lines().next().unwrap_or("");
            let body_json: serde_json::Value = req_text
                .split_once("\r\n\r\n")
                .and_then(|(_, b)| serde_json::from_str(b).ok())
                .unwrap_or(serde_json::Value::Null);

            let resp_body = if first_line.starts_with("POST /api/v1/email/send ") {
                r#"{"code":200,"desc":"success"}"#
            } else if first_line.starts_with("POST /api/v2/account ") {
                r#"{"code":0,"desc":"success","data":{"uuid":"u-reg-1"}}"#
            } else if first_line.starts_with("POST /api/v2/account/login ") {
                if body_json
                    .get("username")
                    .and_then(serde_json::Value::as_str)
                    == Some("13800138000")
                {
                    r#"{"code":6001,"desc":"account not found","data":null}"#
                } else {
                    r#"{"code":0,"desc":"success","data":{"token":"tok_demo","refreshToken":"ref_demo","accessTokenExpiresIn":3600,"username":"demo_listener","nickname":"StarlightAudio"}}"#
                }
            } else {
                r#"{"code":404,"desc":"not found"}"#
            };

            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        format!("http://{addr}"),
    );

    state
        .community_send_email_code(CommunityRegionDto::Cn, "user@example.invalid")
        .await
        .unwrap();

    let reg_result = state
        .community_register(CommunityRegisterRequest {
            region: CommunityRegionDto::Cn,
            username: "demo_listener".to_owned(),
            email: "user@example.invalid".to_owned(),
            password: "DemoPass123".to_owned(),
            code: "847291".to_owned(),
        })
        .await
        .unwrap();
    assert_eq!(reg_result.region, CommunityRegionDto::Cn);
    assert_eq!(reg_result.username, "demo_listener");
    assert_eq!(reg_result.email_hint, "us***@example.invalid");

    let phone_err = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "13800138000".to_owned(),
            secret: "DemoPass123".to_owned(),
        })
        .await
        .unwrap_err();
    assert_eq!(phone_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&phone_err),
        Some("community_phone_password_unsupported")
    );

    let session = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "user@example.invalid".to_owned(),
            secret: "DemoPass123".to_owned(),
        })
        .await
        .unwrap();
    assert!(session.signed_in);
    assert_eq!(session.nickname.as_deref(), Some("StarlightAudio"));
    assert_eq!(
        session.account_hint.as_deref(),
        Some("us***@example.invalid")
    );

    let _ = server_handle.await;
}

async fn spawn_auth_epoch_stub_server(
    delay_slow: Arc<std::sync::atomic::AtomicBool>,
) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    use std::sync::atomic::Ordering;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let delay = Arc::clone(&delay_slow);
            tokio::spawn(async move {
                let req_text = read_full_http_request(&mut stream).await;
                let first_line = req_text.lines().next().unwrap_or("");
                let body_json: serde_json::Value = req_text
                    .split_once("\r\n\r\n")
                    .and_then(|(_, b)| serde_json::from_str(b).ok())
                    .unwrap_or(serde_json::Value::Null);
                let (status, body) =
                    auth_epoch_stub_response(first_line, &body_json, delay.load(Ordering::SeqCst))
                        .await;
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (addr, handle)
}

async fn auth_epoch_stub_response(
    first_line: &str,
    body_json: &serde_json::Value,
    delayed: bool,
) -> (&'static str, String) {
    if first_line.starts_with("POST /api/v2/account/login ")
        || first_line.starts_with("POST /api/v2/account/global/login ")
    {
        let user = body_json
            .get("email")
            .or_else(|| body_json.get("username"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown");
        let (tok, uuid, nick) = match user {
            "ab12@qq.com" => ("tok-a1", "uuid-a1", "UserA1"),
            "ab99@qq.com" => ("tok-a2", "uuid-a2", "UserA2"),
            _ => ("tok-b", "uuid-b", "UserB"),
        };
        return (
            "200 OK",
            format!(
                r#"{{"code":0,"desc":"success","data":{{"token":"{tok}","refreshToken":"ref-{tok}","accessTokenExpiresIn":3600,"uuid":"{uuid}","username":"{nick}","nickname":"{nick}"}}}}"#
            ),
        );
    }
    if first_line.starts_with("POST /api/v2/account/logout ") {
        return (
            "200 OK",
            r#"{"code":0,"desc":"success","data":null}"#.to_owned(),
        );
    }
    if first_line.starts_with("GET /api/v2/account/mine ") {
        if delayed {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        return (
            "200 OK",
            r#"{"code":0,"desc":"success","data":{"uuid":"uuid-a1","username":"UserA1","nickname":"StaleUserA1"}}"#.to_owned(),
        );
    }
    if first_line.starts_with("GET /api/v2/peq-config-favorites/list ") {
        if delayed {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        return (
            "200 OK",
            format!(
                r#"{{"code":0,"desc":"success","data":{{"list":[{{"uuid":"fav-stale-a","title":"Stale Fav A","desc":"a","like":"1","favorite":"2","downloadcount":"3","productUuid":"{}","username":"UserA1","file":"peq-config-file/stub.txt"}}],"total":1}}}}"#,
                mm3a_protocol::constants::MM3A_PRODUCT_UUID
            ),
        );
    }
    if first_line.starts_with("GET /api/v2/peq-configs/all?") {
        if delayed {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        return (
            "200 OK",
            format!(
                r#"{{"code":0,"desc":"success","data":{{"list":[{{"uuid":"preset-old","title":"Old Region Preset","desc":"p","like":"1","favorite":"0","downloadcount":"5","productUuid":"{}","username":"UserA1","file":"peq-config-file/stub.txt"}}],"total":1}}}}"#,
                mm3a_protocol::constants::MM3A_PRODUCT_UUID
            ),
        );
    }
    if first_line.starts_with("GET /peq-config-file/stub.txt ") {
        return (
            "200 OK",
            r#"[{"id":"0","frequency":"120","gain":"-2.0","q":"1.0","filter":"0"}]"#.to_owned(),
        );
    }
    (
        "404 Not Found",
        r#"{"code":404,"desc":"not found"}"#.to_owned(),
    )
}

#[tokio::test]
async fn community_auth_epoch_blocks_stale_session_resurrection_on_logout() {
    use std::sync::atomic::{AtomicBool, Ordering};

    use crate::bridge::CommunityBridge;
    use crate::dto::{CommunityAuthMode, CommunityLoginRequest};

    let delay_slow = Arc::new(AtomicBool::new(false));
    let (addr, server) = spawn_auth_epoch_stub_server(Arc::clone(&delay_slow)).await;
    let bridge = Arc::new(CommunityBridge::with_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(format!("http://{addr}")),
    ));

    // 账号 A 登录后发起慢 get_session + list_favorites，中途 logout()，绝不复活账号 A。
    bridge
        .login(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "ab12@qq.com".to_owned(),
            secret: "Pass1234!".to_owned(),
        })
        .await
        .unwrap();
    let (epoch_a, sess_a, _, _) = bridge.debug_cache_snapshot();
    assert!(sess_a.signed_in);
    assert_eq!(epoch_a, 1);

    delay_slow.store(true, Ordering::SeqCst);
    let b_sess = Arc::clone(&bridge);
    let b_fav = Arc::clone(&bridge);
    let b_list = Arc::clone(&bridge);
    let slow_sess_task = tokio::spawn(async move { b_sess.get_session().await });
    let slow_fav_task = tokio::spawn(async move { b_fav.list_favorites().await });
    let slow_list_task = tokio::spawn(async move {
        b_list
            .list_presets(None, None, Some(1), Some(20), None, None)
            .await
    });

    tokio::time::sleep(Duration::from_millis(40)).await;
    let out = bridge.logout().await.unwrap();
    assert!(!out.signed_in);

    let sess_res = slow_sess_task.await.unwrap().unwrap();
    assert!(
        !sess_res.signed_in,
        "慢 get_session 晚归严禁复活已登出账号 A"
    );
    let fav_err = slow_fav_task.await.unwrap().unwrap_err();
    assert_eq!(error_reason(&fav_err), Some("community_auth_stale"));
    let _ = slow_list_task.await.unwrap().unwrap();

    let (epoch_after_logout, sess_after, presets_len, favs_len) = bridge.debug_cache_snapshot();
    assert!(epoch_after_logout > epoch_a);
    assert!(!sess_after.signed_in);
    assert_eq!(presets_len, 0, "慢 list_presets 晚归严禁污染已登出缓存");
    assert_eq!(favs_len, 0, "慢 list_favorites 晚归严禁污染已登出缓存");
    assert_eq!(sess_after.favorites_count, None);

    server.abort();
}

#[tokio::test]
async fn community_auth_epoch_isolates_caches_on_colliding_account_hint_switch() {
    use std::sync::atomic::AtomicBool;

    use crate::bridge::CommunityBridge;
    use crate::dto::{CommunityAuthMode, CommunityLoginRequest};

    let delay_slow = Arc::new(AtomicBool::new(false));
    let (addr, server) = spawn_auth_epoch_stub_server(delay_slow).await;
    let bridge = Arc::new(CommunityBridge::with_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(format!("http://{addr}")),
    ));

    // 脱敏碰撞的两个不同账号（ab12@qq.com vs ab99@qq.com）直接切换登录，必递增 epoch 并清旧缓存。
    bridge
        .login(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "ab12@qq.com".to_owned(),
            secret: "Pass1234!".to_owned(),
        })
        .await
        .unwrap();
    let hint_a1 = bridge.debug_cache_snapshot().1.account_hint;
    assert_eq!(bridge.list_favorites().await.unwrap().len(), 1);
    assert_eq!(
        bridge
            .list_presets(None, None, Some(1), Some(20), None, None)
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    let (epoch_before_switch, _, p_before, f_before) = bridge.debug_cache_snapshot();
    assert_eq!((p_before, f_before), (1, 1));

    bridge
        .login(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "ab99@qq.com".to_owned(),
            secret: "Pass1234!".to_owned(),
        })
        .await
        .unwrap();
    let (epoch_after_switch, sess_a2, p_after, f_after) = bridge.debug_cache_snapshot();
    assert_eq!(hint_a1, sess_a2.account_hint, "测试前提：脱敏 hint 应碰撞");
    assert!(epoch_after_switch > epoch_before_switch);
    assert_eq!(p_after, 0, "切号后即使 hint 碰撞也必清 presets");
    assert_eq!(f_after, 0, "切号后即使 hint 碰撞也必清 favorites");
    assert_eq!(sess_a2.user_uuid.as_deref(), Some("uuid-a2"));

    server.abort();
}
