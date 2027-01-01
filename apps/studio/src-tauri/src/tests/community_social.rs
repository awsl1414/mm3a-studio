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

const TINY_PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x01];

fn extended_community_mock_response(
    method: &str,
    target: &str,
    avatar_hits: &std::sync::atomic::AtomicUsize,
    recorded_targets: &std::sync::Mutex<Vec<String>>,
) -> (u16, &'static str, &'static str, Vec<u8>) {
    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
    use std::sync::atomic::Ordering;
    match (method, target) {
        ("POST", "/api/v2/account/login") => (200, "OK", "application/json", br#"{"code":0,"desc":"success","data":{"token":"tok_ext","refreshToken":"ref_ext","accessTokenExpiresIn":3600,"username":"studio_owner","nickname":"StudioOwner","userUuid":"u-owner-1","email":"owner@example.invalid","profilepic":"profilepic/owner.png"}}"#.to_vec()),
        ("GET", "/api/v2/account/mine") => (200, "OK", "application/json", br#"{"code":0,"desc":"success","data":{"uuid":"u-owner-1","username":"studio_owner","nickname":"StudioOwnerLive","email":"owner@example.invalid","profilepic":"profilepic/owner.png","bio":"Desktop acoustics"}}"#.to_vec()),
        ("GET", "/profilepic/owner.png" | "/profilepic/author_a.png") => { avatar_hits.fetch_add(1, Ordering::SeqCst); (200, "OK", "image/png", TINY_PNG.to_vec()) }
        ("GET", "/profilepic/broken.svg") => (200, "OK", "image/svg+xml", b"<svg><script>alert(1)</script></svg>".to_vec()),
        ("GET", t) if t.starts_with("/api/v2/peq-configs/all?") => {
            recorded_targets.lock().unwrap().push(t.to_owned());
            (200, "OK", "application/json", format!(r#"{{"code":0,"desc":"success","data":{{"list":[{{"uuid":"preset-a","title":"Vocal Crisp","desc":"Clean midrange","file":"peq-config-file/a.txt","username":"author_a","profilepic":"profilepic/author_a.png","like":"21","favorite":"9","downloadcount":"80","comment_count":"4","isLiked":false,"isFavorited":false,"isFeatured":true,"createdAt":"2026-03-01T10:00:00Z","productUuid":"{MM3A_PRODUCT_UUID}","newTags":[{{"uuid":"tag-vocal","title":"人声"}},{{"uuid":"tag-studio","title":"监听"}}]}},{{"uuid":"preset-b","title":"Broken Avatar Preset","desc":"Avatar fails safely","file":"peq-config-file/a.txt","username":"author_b","profilepic":"profilepic/broken.svg","like":"2","favorite":"1","downloadcount":"5","comment_count":"0","productUuid":"{MM3A_PRODUCT_UUID}"}}],"total":2}}}}"#).into_bytes())
        }
        ("GET", "/peq-config-file/a.txt") => (200, "OK", "text/plain", br#"[{"id":"0","frequency":"1000","gain":"-2.0","q":"1.2","filter":"0"}]"#.to_vec()),
        ("PATCH", "/api/v2/peq-configs/preset-a/addFavorite") => (200, "OK", "application/json", br#"{"code":0,"data":{"favorite":"10"}}"#.to_vec()),
        ("PATCH", "/api/v2/peq-configs/preset-a/cancelFavorite") => (200, "OK", "application/json", br#"{"code":0,"data":{"favorite":"9"}}"#.to_vec()),
        ("GET", "/api/v2/peq-config-favorites/list") => (200, "OK", "application/json", format!(r#"{{"code":0,"data":{{"list":[{{"uuid":"preset-a","title":"Vocal Crisp","desc":"Clean midrange","file":"peq-config-file/a.txt","username":"author_a","profilepic":"profilepic/author_a.png","favorite":"10","productUuid":"{MM3A_PRODUCT_UUID}"}}],"total":1}}}}"#).into_bytes()),
        ("GET", "/api/v2/peq-configs/mine") => (200, "OK", "application/json", format!(r#"{{"code":0,"data":{{"list":[{{"uuid":"my-preset-1","title":"My Nearfield","desc":"Mine","file":"peq-config-file/a.txt","username":"studio_owner","profilepic":"profilepic/owner.png","productUuid":"{MM3A_PRODUCT_UUID}"}}],"total":1}}}}"#).into_bytes()),
        ("DELETE", "/api/v2/peq-configs/my-preset-1") => (200, "OK", "application/json", br#"{"code":0,"data":{}}"#.to_vec()),
        ("GET", "/api/v2/peq-config-tags/list") => (200, "OK", "application/json", r#"{"code":0,"data":[{"uuid":"tag-b","title":"流行","type":"music","sortOrder":20},{"uuid":"tag-a","title":"监听","type":"style","sortOrder":10}]}"#.as_bytes().to_vec()),
        ("GET", p) if p == format!("/api/v1/products/{MM3A_PRODUCT_UUID}") => (200, "OK", "application/json", format!(r#"{{"uuid":"{MM3A_PRODUCT_UUID}","model":"MD-SP-007","name":"MOONDROP MM3A","isSpeaker":true,"hasotaconfig":true,"freqResponse":"freq/mm3a.txt"}}"#).into_bytes()),
        ("GET", "/api/v2/refresponse/list") => (200, "OK", "application/json", br#"{"code":0,"data":[{"uuid":"ref-vdsf","name":"VDSF Target","file":"ref/vdsf.txt","tags":["OFFICIAL"],"type":"OFFICIAL"}]}"#.to_vec()),
        ("GET", "/freq/mm3a.txt") => (200, "OK", "text/plain", b"20.0\t-12.5\n1000.0\t0.0\n20000.0\t-1.8\n".to_vec()),
        ("GET", "/ref/vdsf.txt") => (200, "OK", "text/plain", b"20.0\t1.5\n1000.0\t0.0\n20000.0\t-2.0\n".to_vec()),
        _ => (404, "Not Found", "application/json", br#"{"message":"not found"}"#.to_vec()),
    }
}

async fn spawn_extended_community_mock() -> (
    std::net::SocketAddr,
    Arc<std::sync::atomic::AtomicUsize>,
    Arc<std::sync::Mutex<Vec<String>>>,
) {
    use std::sync::atomic::AtomicUsize;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    let avatar_hits = Arc::new(AtomicUsize::new(0));
    let avatar_hits_srv = Arc::clone(&avatar_hits);
    let recorded = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let recorded_srv = Arc::clone(&recorded);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let hits = Arc::clone(&avatar_hits_srv);
            let recs = Arc::clone(&recorded_srv);
            tokio::spawn(async move {
                let req = read_full_http_request(&mut stream).await;
                let mut parts = req.lines().next().unwrap_or("").split_whitespace();
                let (m, t) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                let (status, reason, ct, body) =
                    extended_community_mock_response(m, t, &hits, &recs);
                let head = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (addr, avatar_hits, recorded)
}

async fn assert_extended_favorites_tags_and_fr(state: &StudioState) {
    assert_eq!(
        (
            state
                .toggle_community_favorite("preset-a")
                .await
                .unwrap()
                .favorited,
            state.list_community_favorites().await.unwrap().len()
        ),
        (true, 1)
    );
    assert!(
        !state
            .toggle_community_favorite("preset-a")
            .await
            .unwrap()
            .favorited
    );
    assert_eq!(
        state.list_my_community_presets().await.unwrap()[0].id,
        "my-preset-1"
    );
    state.delete_community_preset("my-preset-1").await.unwrap();

    let tags = state.list_community_tags().await.unwrap();
    assert_eq!(
        (tags[0].uuid.as_str(), tags[1].uuid.as_str()),
        ("tag-a", "tag-b")
    );

    let fr = state.fetch_official_fr_catalog().await.unwrap();
    assert_eq!(fr.mm3a_original_points.len(), 3);
    assert!((fr.mm3a_original_points[0].spl_db - (-12.5)).abs() < 1e-6);
    assert_eq!(
        state
            .fetch_reference_curve_points(&fr.reference_curves[0].file)
            .await
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
async fn community_extended_profile_avatars_favorites_my_presets_tags_and_fr_catalog_end_to_end() {
    use crate::dto::{CommunityAuthMode, CommunityLoginRequest};
    use std::sync::atomic::Ordering;

    let (addr, avatar_hits, recorded) = spawn_extended_community_mock().await;
    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        format!("http://{addr}"),
    );
    let logged_in = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "owner@example.invalid".to_owned(),
            secret: "DemoPass123".to_owned(),
        })
        .await
        .unwrap();
    assert!(logged_in.signed_in && logged_in.user_uuid.as_deref() == Some("u-owner-1"));
    assert_eq!(
        logged_in.avatar_data_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgoAAQ==")
    );

    let enriched = state.get_community_session().await.unwrap();
    assert_eq!(enriched.nickname.as_deref(), Some("StudioOwnerLive"));
    assert_eq!(enriched.bio.as_deref(), Some("Desktop acoustics"));

    let page = state
        .list_community_presets(
            Some("Vocal".to_owned()),
            Some("tag-vocal".to_owned()),
            Some(2),
            Some(25),
            Some("likes".to_owned()),
            Some(true),
        )
        .await
        .unwrap();
    assert_eq!((page.items.len(), page.page, page.page_size), (2, 2, 25));
    assert_eq!(page.items[0].tags, vec!["人声", "监听"]);
    assert_eq!(
        (page.items[0].favorites_count, page.items[0].comments_count),
        (9, 4)
    );
    assert_eq!(
        page.items[0].author_avatar_data_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgoAAQ==")
    );
    assert_eq!(page.items[1].author_avatar_data_url, None);

    let list_q = recorded.lock().unwrap().first().unwrap().clone();
    assert!(
        list_q.contains("pageIndex=2")
            && list_q.contains("pageSize=25")
            && list_q.contains("tagUuid=tag-vocal")
            && list_q.contains("orderType=LIKE")
            && list_q.contains("type=STAR")
    );

    let hits_before = avatar_hits.load(Ordering::SeqCst);
    assert_eq!(
        state
            .fetch_community_avatar("profilepic/author_a.png")
            .await
            .unwrap(),
        "data:image/png;base64,iVBORw0KGgoAAQ=="
    );
    assert_eq!(avatar_hits.load(Ordering::SeqCst), hits_before);

    assert_extended_favorites_tags_and_fr(&state).await;
}

fn comments_mock_response(
    method: &str,
    target: &str,
    body_str: String,
    posted_ref: &std::sync::Mutex<Vec<String>>,
) -> (u16, &'static str, &'static str, Vec<u8>) {
    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
    match (method, target) {
        ("POST", "/api/v2/account/login") => (200, "OK", "application/json", br#"{"code":0,"data":{"token":"tok_cmt","refreshToken":"ref_cmt","accessTokenExpiresIn":3600,"username":"comment_tester","nickname":"AcousticReviewer","userUuid":"u-cmt-1","email":"reviewer@example.invalid","profilepic":"profilepic/reviewer.png"}}"#.to_vec()),
        ("GET", "/profilepic/reviewer.png" | "/profilepic/author_a.png") => (200, "OK", "image/png", TINY_PNG.to_vec()),
        ("GET", "/profilepic/evil.svg") => (200, "OK", "image/svg+xml", b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec()),
        ("GET", t) if t.starts_with("/api/v2/peq-configs/all") => (200, "OK", "application/json", format!(r#"{{"code":0,"data":{{"list":[{{"uuid":"preset-cmt-1","title":"Nearfield Desk","desc":"Balanced nearfield","file":"peq-config-file/cmt.txt","username":"author_a","profilepic":"profilepic/author_a.png","comment_count":"4","productUuid":"{MM3A_PRODUCT_UUID}"}}],"total":1}}}}"#).into_bytes()),
        ("GET", "/peq-config-file/cmt.txt") => (200, "OK", "text/plain", br#"[{"id":"0","frequency":"155","gain":"-2.5","q":"2.0","filter":"0"}]"#.to_vec()),
        ("GET", "/api/v2/peq-config-comments/all?peqConfigUuid=preset-cmt-1") => (200, "OK", "application/json", r#"{"code":0,"data":[{"uuid":"cmt-101","peqConfigUuid":"preset-cmt-1","nickname":"NearfieldPro","profilepic":"profilepic/author_a.png","comment":"155 Hz 收敛之后桌面结像非常干净","score":5,"createTime":"2026-03-01T10:00:00Z"},{"id":"cmt-102","authorName":"NightListener","avatarUrl":"profilepic/evil.svg","content":"小音量听人声也很舒服","createdAtMs":1772362800000}]}"#.as_bytes().to_vec()),
        ("POST", "/api/v2/peq-config-comments") => {
            posted_ref.lock().unwrap().push(body_str);
            (200, "OK", "application/json", r#"{"code":0,"data":{"id":"cmt-103","peqConfigId":"preset-cmt-1","authorName":"AcousticReviewer","content":"近场人声分离度很棒","createdAtMs":1772366400000}}"#.as_bytes().to_vec())
        }
        _ => (404, "Not Found", "application/json", b"{}".to_vec()),
    }
}

async fn spawn_comments_mock() -> (std::net::SocketAddr, Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let posted_bodies = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let posted_bodies_server = Arc::clone(&posted_bodies);

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let posted_ref = Arc::clone(&posted_bodies_server);
            tokio::spawn(async move {
                let req_text = read_full_http_request(&mut stream).await;
                let mut parts = req_text.lines().next().unwrap_or("").split_whitespace();
                let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                let body_str = req_text
                    .split_once("\r\n\r\n")
                    .map_or("", |(_, b)| b)
                    .to_owned();
                let (status, reason, ct, body) =
                    comments_mock_response(method, target, body_str, &posted_ref);
                let header = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (addr, posted_bodies)
}

#[tokio::test]
async fn community_comments_e2e_list_auth_guard_and_post_increments_count() {
    use crate::dto::{CommunityAuthMode, CommunityLoginRequest};

    let (addr, posted_bodies) = spawn_comments_mock().await;
    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        format!("http://{addr}"),
    );
    let comments = state.list_community_comments("preset-cmt-1").await.unwrap();
    assert_eq!(comments.len(), 2);
    assert_eq!(
        (comments[0].id.as_str(), comments[0].author.as_str()),
        ("cmt-101", "NearfieldPro")
    );
    assert_eq!(
        comments[0].avatar_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgoAAQ==")
    );
    assert_eq!(comments[0].created_at_ms, 1_772_359_200_000);
    assert_eq!(comments[1].avatar_url, None);

    assert_eq!(
        error_reason(&state.list_community_comments("  ").await.unwrap_err()),
        Some("community_preset_not_found")
    );
    assert_eq!(
        error_reason(
            &state
                .post_community_comment("preset-cmt-1", "未登录尝试留言")
                .await
                .unwrap_err()
        ),
        Some("community_auth_required")
    );

    let _ = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "reviewer@example.invalid".to_owned(),
            secret: "DemoPass123".to_owned(),
        })
        .await
        .unwrap();

    let page = state
        .list_community_presets(None, None, None, None, None, None)
        .await
        .unwrap();
    assert_eq!((page.items.len(), page.items[0].comments_count), (1, 4));
    assert_eq!(state.cached_preset_comments_count("preset-cmt-1"), Some(4));

    assert_eq!(
        state
            .post_community_comment("preset-cmt-1", "   \n\t ")
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgs
    );
    assert_eq!(
        state
            .post_community_comment("preset-cmt-1", &"声".repeat(501))
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgs
    );

    let created = state
        .post_community_comment("preset-cmt-1", "  近场人声分离度很棒  ")
        .await
        .unwrap();
    assert_eq!(
        (
            created.id.as_str(),
            created.peq_config_id.as_str(),
            created.author.as_str(),
            created.content.as_str()
        ),
        (
            "cmt-103",
            "preset-cmt-1",
            "AcousticReviewer",
            "近场人声分离度很棒"
        )
    );
    assert_eq!(
        created.avatar_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgoAAQ==")
    );
    assert_eq!(state.cached_preset_comments_count("preset-cmt-1"), Some(5));

    let sent = posted_bodies.lock().unwrap().first().cloned().unwrap();
    assert!(
        sent.contains("\"peqConfigUuid\":\"preset-cmt-1\"")
            && sent.contains("\"peqConfigComments\"")
            && sent.contains("近场人声分离度很棒")
    );
}
