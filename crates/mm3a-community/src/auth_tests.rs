use super::*;

#[test]
fn redacts_all_sensitive_fields_in_debug_output() {
    let login = AccountLoginRequest {
        account: "user@example.invalid".to_owned(),
        password: "super-secret-password-123".to_owned(),
    };
    let login_dbg = format!("{login:?}");
    assert!(!login_dbg.contains("super-secret-password-123"));
    assert!(login_dbg.contains(REDACTED_MARKER));

    let wire_email = login.to_wire_payload(crate::region::CommunityRegion::Cn);
    assert!(matches!(wire_email, WireLoginPayload::Email { .. }));
    let wire_email_json = serde_json::to_value(&wire_email).expect("wire email 序列化失败");
    assert_eq!(wire_email_json["email"], "user@example.invalid");
    assert!(wire_email_json.get("account").is_none());
    assert!(!format!("{wire_email:?}").contains("super-secret-password-123"));

    let cn_phone_login = AccountLoginRequest {
        account: "13800138000".to_owned(),
        password: "pw".to_owned(),
    };
    let wire_phone = cn_phone_login.to_wire_payload(crate::region::CommunityRegion::Cn);
    assert!(matches!(wire_phone, WireLoginPayload::Username { .. }));
    let wire_phone_json = serde_json::to_value(&wire_phone).expect("wire username 序列化失败");
    assert_eq!(wire_phone_json["username"], "13800138000");
    assert!(wire_phone_json.get("phone").is_none());
    assert!(wire_phone_json.get("account").is_none());

    let global_num_login = cn_phone_login.to_wire_payload(crate::region::CommunityRegion::Global);
    assert!(matches!(
        global_num_login,
        WireLoginPayload::Username { .. }
    ));

    let user_login = AccountLoginRequest {
        account: "demo_listener".to_owned(),
        password: "pw".to_owned(),
    };
    let wire_user = user_login.to_wire_payload(crate::region::CommunityRegion::Cn);
    assert!(matches!(wire_user, WireLoginPayload::Username { .. }));
    let wire_user_json = serde_json::to_value(&wire_user).expect("wire user 序列化失败");
    assert_eq!(wire_user_json["username"], "demo_listener");
    assert!(wire_user_json.get("account").is_none());

    let refresh = AccountRefreshRequest {
        refresh_token: "rt_live_secret_value_abc".to_owned(),
    };
    let refresh_dbg = format!("{refresh:?}");
    assert!(!refresh_dbg.contains("rt_live_secret_value_abc"));
    assert!(refresh_dbg.contains(REDACTED_MARKER));

    let verify = VerificationCodeRequest {
        target: "13800000000".to_owned(),
        code: Some("918273".to_owned()),
    };
    let verify_dbg = format!("{verify:?}");
    assert!(!verify_dbg.contains("918273"));
    assert!(verify_dbg.contains(REDACTED_MARKER));

    let forgot = ForgotPasswordRequest {
        account: "user@example.invalid".to_owned(),
        code: "445566".to_owned(),
        password: "new-password-xyz".to_owned(),
    };
    let forgot_dbg = format!("{forgot:?}");
    assert!(!forgot_dbg.contains("445566"));
    assert!(!forgot_dbg.contains("new-password-xyz"));

    let bind = BindPhoneRequest {
        phone: "13900000000".to_owned(),
        code: "778899".to_owned(),
    };
    let bind_dbg = format!("{bind:?}");
    assert!(!bind_dbg.contains("778899"));

    let tokens = AccountSessionTokens {
        access_token: "eyJ_access_secret_token".to_owned(),
        refresh_token: "rt_refresh_secret_token".to_owned(),
        expires_at_unix_sec: 1_800_000_000,
    };
    let tokens_dbg = format!("{tokens:?}");
    assert!(!tokens_dbg.contains("eyJ_access_secret_token"));
    assert!(!tokens_dbg.contains("rt_refresh_secret_token"));
    assert!(tokens_dbg.contains(REDACTED_MARKER));
}

#[test]
fn email_register_request_redacts_secrets_and_validates_boundaries() {
    let register_req = AccountEmailRegisterRequest {
        username: "demo_listener".to_owned(),
        email: "user@example.invalid".to_owned(),
        password: "DemoPass123".to_owned(),
        code: "654321".to_owned(),
    };
    let register_dbg = format!("{register_req:?}");
    assert!(!register_dbg.contains("DemoPass123"));
    assert!(!register_dbg.contains("654321"));
    assert!(register_dbg.contains(REDACTED_MARKER));
    assert!(register_req.validate().is_ok());

    // 边界校验：用户名 < 3、密码 < 6 或 > 12、邮箱非法、验证码为空均须拒绝
    assert!(
        AccountEmailRegisterRequest {
            username: "ab".to_owned(),
            ..register_req.clone()
        }
        .validate()
        .is_err()
    );
    assert!(
        AccountEmailRegisterRequest {
            password: "12345".to_owned(),
            ..register_req.clone()
        }
        .validate()
        .is_err()
    );
    assert!(
        AccountEmailRegisterRequest {
            password: "1234567890123".to_owned(),
            ..register_req.clone()
        }
        .validate()
        .is_err()
    );
    assert!(
        AccountEmailRegisterRequest {
            email: "not-an-email".to_owned(),
            ..register_req.clone()
        }
        .validate()
        .is_err()
    );
    assert!(
        AccountEmailRegisterRequest {
            code: "   ".to_owned(),
            ..register_req
        }
        .validate()
        .is_err()
    );
}

#[test]
fn refresh_lead_window_is_300_seconds() {
    let tokens = AccountSessionTokens {
        access_token: "a".to_owned(),
        refresh_token: "r".to_owned(),
        expires_at_unix_sec: 1_000,
    };
    assert!(!tokens.should_refresh_at(699, TOKEN_REFRESH_LEAD_SECS));
    assert!(tokens.should_refresh_at(700, TOKEN_REFRESH_LEAD_SECS));
    assert!(tokens.should_refresh_at(1_200, TOKEN_REFRESH_LEAD_SECS));
}

#[cfg(feature = "client")]
#[tokio::test]
async fn concurrent_refresh_runs_once_and_checks_cas() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let manager = Arc::new(AuthSessionManager::new(Some(AccountSessionTokens {
        access_token: "old_access".to_owned(),
        refresh_token: "old_refresh".to_owned(),
        expires_at_unix_sec: 1_000,
    })));
    let calls = Arc::new(AtomicUsize::new(0));

    let mut handles = Vec::new();
    for _ in 0..8 {
        let mgr = Arc::clone(&manager);
        let cnt = Arc::clone(&calls);
        handles.push(tokio::spawn(async move {
            mgr.ensure_valid_access_token(800, move |rt| {
                let cnt = Arc::clone(&cnt);
                async move {
                    assert_eq!(rt, "old_refresh");
                    cnt.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                    Ok(AccountSessionTokens {
                        access_token: "new_access".to_owned(),
                        refresh_token: "new_refresh".to_owned(),
                        expires_at_unix_sec: 5_000,
                    })
                }
            })
            .await
        }));
    }

    for h in handles {
        let token = h.await.expect("任务不应 panic").expect("刷新应成功");
        assert_eq!(token, "new_access");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // 验证 refresh_token 已被切换时，旧值 CAS 必被拒绝。
    let cas_err = manager
        .compare_and_swap(
            "old_refresh",
            AccountSessionTokens {
                access_token: "stale".to_owned(),
                refresh_token: "stale".to_owned(),
                expires_at_unix_sec: 9_000,
            },
        )
        .await;
    assert_eq!(
        cas_err,
        Err(crate::error::CommunityError::RefreshTokenChanged)
    );
}

#[cfg(feature = "client")]
#[tokio::test]
async fn refresh_aborts_if_logged_out_mid_flight() {
    use std::sync::Arc;

    let manager = Arc::new(AuthSessionManager::new(Some(AccountSessionTokens {
        access_token: "old_access".to_owned(),
        refresh_token: "old_refresh".to_owned(),
        expires_at_unix_sec: 1_000,
    })));
    let mgr_for_refresh = Arc::clone(&manager);

    let err = manager
        .ensure_valid_access_token(900, move |_| async move {
            mgr_for_refresh.clear().await;
            Ok(AccountSessionTokens {
                access_token: "should_not_be_written".to_owned(),
                refresh_token: "new_refresh".to_owned(),
                expires_at_unix_sec: 5_000,
            })
        })
        .await;

    assert_eq!(err, Err(crate::error::CommunityError::RefreshTokenChanged));
    assert!(manager.current().await.is_none());
}
