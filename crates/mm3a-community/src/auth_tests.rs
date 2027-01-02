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
    let mut bad_user = register_req.clone();
    bad_user.username = "ab".to_owned();
    assert!(bad_user.validate().is_err());

    let mut short_pw = register_req.clone();
    short_pw.password = "12345".to_owned();
    assert!(short_pw.validate().is_err());

    let mut long_pw = register_req.clone();
    long_pw.password = "1234567890123".to_owned();
    assert!(long_pw.validate().is_err());

    let mut bad_email = register_req.clone();
    bad_email.email = "not-an-email".to_owned();
    assert!(bad_email.validate().is_err());

    let mut blank_code = register_req;
    blank_code.code = "   ".to_owned();
    assert!(blank_code.validate().is_err());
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

#[test]
fn debug_outputs_mask_pii_across_auth_requests_and_profile() {
    let login = AccountLoginRequest {
        account: "alice.secret@example.com".to_owned(),
        password: "pw-secret".to_owned(),
    };
    let login_dbg = format!("{login:?}");
    assert!(!login_dbg.contains("alice.secret@example.com"));
    assert!(login_dbg.contains("al***@example.com"));

    let wire = login.to_wire_payload(crate::region::CommunityRegion::Cn);
    let wire_dbg = format!("{wire:?}");
    assert!(!wire_dbg.contains("alice.secret@example.com"));
    assert!(wire_dbg.contains("al***@example.com"));

    let register = AccountEmailRegisterRequest {
        username: "demo_user".to_owned(),
        email: "alice.secret@example.com".to_owned(),
        password: "DemoPass123".to_owned(),
        code: "123456".to_owned(),
    };
    let register_dbg = format!("{register:?}");
    assert!(!register_dbg.contains("alice.secret@example.com"));
    assert!(register_dbg.contains("al***@example.com"));

    let verify = VerificationCodeRequest {
        target: "13800138000".to_owned(),
        code: Some("123456".to_owned()),
    };
    let verify_dbg = format!("{verify:?}");
    assert!(!verify_dbg.contains("13800138000"));
    assert!(verify_dbg.contains("138****8000"));

    let forgot = ForgotPasswordRequest {
        account: "13800138000".to_owned(),
        code: "123456".to_owned(),
        password: "new-password".to_owned(),
    };
    assert!(!format!("{forgot:?}").contains("13800138000"));

    let bind = BindPhoneRequest {
        phone: "13912345678".to_owned(),
        code: "654321".to_owned(),
    };
    let bind_dbg = format!("{bind:?}");
    assert!(!bind_dbg.contains("13912345678"));
    assert!(bind_dbg.contains("139****5678"));

    let profile = crate::models::CommunityAccountProfile {
        user_uuid: Some("u-1".to_owned()),
        username: Some("demo".to_owned()),
        nickname: Some("Demo".to_owned()),
        email: Some("alice.secret@example.com".to_owned()),
        phone: Some("13912345678".to_owned()),
        profile_pic: None,
        bio: None,
    };
    let profile_dbg = format!("{profile:?}");
    assert!(!profile_dbg.contains("alice.secret@example.com"));
    assert!(!profile_dbg.contains("13912345678"));
    assert!(profile_dbg.contains("al***@example.com"));
    assert!(profile_dbg.contains("139****5678"));
}

#[cfg(feature = "client")]
#[tokio::test]
async fn refresh_with_lock_blocks_logout_resurrection() {
    use std::sync::Arc;

    use crate::credentials::{CredentialStore, InMemoryCredentialStore};
    use crate::region::CommunityRegion;

    // 1. 退出登录发生在 refresh_with_lock 在途期间：绝不允许复活内存或 CredentialStore 会话。
    let store = Arc::new(InMemoryCredentialStore::new());
    let manager = Arc::new(AuthSessionManager::with_credential_store(
        CommunityRegion::Cn,
        Arc::clone(&store) as Arc<dyn CredentialStore>,
    ));
    manager
        .persist_session(
            AccountSessionTokens {
                access_token: "acc_1".to_owned(),
                refresh_token: "rt_1".to_owned(),
                expires_at_unix_sec: 1_000,
            },
            Some("al***@example.com".to_owned()),
        )
        .await
        .expect("初始写入会话应成功");

    let mgr_logout = Arc::clone(&manager);
    let err = manager
        .refresh_with_lock("rt_1", move |_| async move {
            mgr_logout
                .clear_and_delete()
                .await
                .expect("并发退出清理应成功");
            Ok(AccountSessionTokens {
                access_token: "resurrected_acc".to_owned(),
                refresh_token: "rt_2".to_owned(),
                expires_at_unix_sec: 5_000,
            })
        })
        .await
        .expect_err("退出中完成的刷新必须返回 RefreshTokenChanged");
    assert_eq!(err, crate::error::CommunityError::RefreshTokenChanged);
    assert!(manager.current().await.is_none(), "内存会话不得被复活");
    assert!(
        store
            .load(CommunityRegion::Cn)
            .expect("读取 store 不应失败")
            .is_none(),
        "持久化凭据不得被复活"
    );

    // 2. 无初始会话时发起 refresh_with_lock，期间发生 clear_and_delete 同样必须被代次护栏拦截。
    let mgr_logout_empty = Arc::clone(&manager);
    let empty_race = manager
        .refresh_with_lock("ext_rt", move |_| async move {
            mgr_logout_empty.clear_and_delete().await.expect("clear ok");
            Ok(AccountSessionTokens {
                access_token: "should_not_persist".to_owned(),
                refresh_token: "ext_rt_2".to_owned(),
                expires_at_unix_sec: 5_000,
            })
        })
        .await;
    assert_eq!(
        empty_race,
        Err(crate::error::CommunityError::RefreshTokenChanged)
    );
    assert!(manager.current().await.is_none());
}

#[cfg(feature = "client")]
#[tokio::test]
async fn refresh_with_lock_serializes_concurrent_refreshes_with_ensure_valid_access_token() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let manager = Arc::new(AuthSessionManager::new(Some(AccountSessionTokens {
        access_token: "acc_old".to_owned(),
        refresh_token: "rt_shared".to_owned(),
        expires_at_unix_sec: 1_000,
    })));
    let hits = Arc::new(AtomicUsize::new(0));
    let mgr_a = Arc::clone(&manager);
    let hits_a = Arc::clone(&hits);
    let t_a = tokio::spawn(async move {
        mgr_a
            .refresh_with_lock("rt_shared", move |rt| {
                let hits_a = Arc::clone(&hits_a);
                async move {
                    assert_eq!(rt, "rt_shared");
                    hits_a.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                    Ok(AccountSessionTokens {
                        access_token: "acc_rotated".to_owned(),
                        refresh_token: "rt_rotated".to_owned(),
                        expires_at_unix_sec: 9_000,
                    })
                }
            })
            .await
    });
    let mgr_b = Arc::clone(&manager);
    let hits_b = Arc::clone(&hits);
    let t_b = tokio::spawn(async move {
        mgr_b
            .ensure_valid_access_token(900, move |_| {
                let hits_b = Arc::clone(&hits_b);
                async move {
                    hits_b.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                    Ok(AccountSessionTokens {
                        access_token: "acc_rotated_b".to_owned(),
                        refresh_token: "rt_rotated_b".to_owned(),
                        expires_at_unix_sec: 9_000,
                    })
                }
            })
            .await
    });
    let (res_a, res_b) = tokio::join!(t_a, t_b);
    let res_a = res_a.expect("task a");
    let res_b = res_b.expect("task b");
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "并发 refresh_with_lock 与 ensure_valid_access_token 只能触发 1 次网络刷新"
    );
    assert!(
        res_a.is_ok() || res_b.is_ok(),
        "至少一条并发刷新路径应成功推进会话"
    );
}

#[cfg(feature = "client")]
struct BlockingGateStore {
    entered: std::sync::Mutex<bool>,
    entered_cv: std::sync::Condvar,
    release: std::sync::Mutex<bool>,
    release_cv: std::sync::Condvar,
    inner: crate::credentials::InMemoryCredentialStore,
}

#[cfg(feature = "client")]
impl BlockingGateStore {
    fn new() -> Self {
        Self {
            entered: std::sync::Mutex::new(false),
            entered_cv: std::sync::Condvar::new(),
            release: std::sync::Mutex::new(false),
            release_cv: std::sync::Condvar::new(),
            inner: crate::credentials::InMemoryCredentialStore::new(),
        }
    }

    fn wait_gate(&self) {
        {
            let mut entered = self.entered.lock().expect("entered lock");
            *entered = true;
            self.entered_cv.notify_all();
        }
        let mut release = self.release.lock().expect("release lock");
        while !*release {
            release = self.release_cv.wait(release).expect("release wait");
        }
    }

    fn wait_until_entered(&self) {
        let mut entered = self.entered.lock().expect("entered lock");
        while !*entered {
            entered = self.entered_cv.wait(entered).expect("entered wait");
        }
    }

    fn release_gate(&self) {
        let mut release = self.release.lock().expect("release lock");
        *release = true;
        self.release_cv.notify_all();
    }
}

#[cfg(feature = "client")]
impl crate::credentials::CredentialStore for BlockingGateStore {
    fn load(
        &self,
        region: crate::region::CommunityRegion,
    ) -> Result<Option<crate::credentials::StoredRegionCredentials>, crate::error::CommunityError>
    {
        self.inner.load(region)
    }

    fn save(
        &self,
        creds: &crate::credentials::StoredRegionCredentials,
    ) -> Result<(), crate::error::CommunityError> {
        self.wait_gate();
        self.inner.save(creds)
    }

    fn delete(
        &self,
        region: crate::region::CommunityRegion,
    ) -> Result<(), crate::error::CommunityError> {
        self.inner.delete(region)
    }

    fn list_regions(
        &self,
    ) -> Result<Vec<crate::region::CommunityRegion>, crate::error::CommunityError> {
        self.inner.list_regions()
    }
}

#[cfg(feature = "client")]
#[tokio::test(flavor = "current_thread")]
async fn auth_session_manager_offloads_blocking_store_io_without_holding_state_rwlock() {
    use std::sync::Arc;

    use crate::credentials::CredentialStore;
    use crate::region::CommunityRegion;

    let gate_store = Arc::new(BlockingGateStore::new());
    let manager = Arc::new(AuthSessionManager::with_credential_store(
        CommunityRegion::Cn,
        Arc::clone(&gate_store) as Arc<dyn CredentialStore>,
    ));
    manager
        .set_session(AccountSessionTokens {
            access_token: "existing_acc".to_owned(),
            refresh_token: "existing_rt".to_owned(),
            expires_at_unix_sec: 1_000,
        })
        .await;

    let mgr_save = Arc::clone(&manager);
    let save_task = tokio::spawn(async move {
        mgr_save
            .persist_session(
                AccountSessionTokens {
                    access_token: "new_acc".to_owned(),
                    refresh_token: "new_rt".to_owned(),
                    expires_at_unix_sec: 5_000,
                },
                None,
            )
            .await
    });

    // 在单线程 current_thread 运行时上，若 persist_session 未卸载至 spawn_blocking 或持 state 写锁阻塞，
    // 下方并发读取与释放将直接死锁或超时。
    tokio::task::yield_now().await;
    let gate_for_wait = Arc::clone(&gate_store);
    tokio::task::spawn_blocking(move || gate_for_wait.wait_until_entered())
        .await
        .expect("等待阻塞存储进入不应失败");

    let snapshot = tokio::time::timeout(std::time::Duration::from_millis(500), manager.current())
        .await
        .expect("阻塞磁盘/Keyring I/O 期间不得持有 state 写锁阻塞读取")
        .expect("旧内存会话应可读");
    assert_eq!(snapshot.access_token, "existing_acc");

    gate_store.release_gate();
    save_task
        .await
        .expect("save task join")
        .expect("persist_session 应成功");
    assert_eq!(
        manager.current().await.map(|t| t.access_token.clone()),
        Some("new_acc".to_owned())
    );
}
