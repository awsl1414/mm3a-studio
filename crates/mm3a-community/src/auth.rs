//! 账号认证请求/响应 DTO、敏感字段脱敏 `Debug` 实现与并发刷新 CAS 状态机。

use std::fmt;

use serde::{Deserialize, Serialize};

/// 官方客户端默认的令牌提前刷新窗口（过期前 300 秒 / 5 分钟）。
pub const TOKEN_REFRESH_LEAD_SECS: u64 = 300;

/// 统一脱敏占位文本，避免任何凭据进入日志或格式化输出。
pub const REDACTED_MARKER: &str = "[REDACTED]";

/// 账号登录请求载荷（`POST /api/v2/account/login` 或 `/api/v2/account/global/login`）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AccountLoginRequest {
    #[serde(alias = "identifier")]
    pub account: String,
    pub password: String,
}

impl fmt::Debug for AccountLoginRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountLoginRequest")
            .field("account", &self.account)
            .field("password", &REDACTED_MARKER)
            .finish()
    }
}

/// 令牌刷新请求载荷（`POST /api/v2/account/refresh`）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AccountRefreshRequest {
    #[serde(alias = "refresh_token")]
    pub refresh_token: String,
}

impl fmt::Debug for AccountRefreshRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountRefreshRequest")
            .field("refresh_token", &REDACTED_MARKER)
            .finish()
    }
}

/// 验证码发送或校验载荷（脱敏隐藏验证码明文）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VerificationCodeRequest {
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl fmt::Debug for VerificationCodeRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerificationCodeRequest")
            .field("target", &self.target)
            .field("code", &self.code.as_ref().map(|_| REDACTED_MARKER))
            .finish()
    }
}

/// 找回/重置密码请求载荷（`PATCH /api/v2/account/forgotpass`）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ForgotPasswordRequest {
    pub account: String,
    pub code: String,
    pub password: String,
}

impl fmt::Debug for ForgotPasswordRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ForgotPasswordRequest")
            .field("account", &self.account)
            .field("code", &REDACTED_MARKER)
            .field("password", &REDACTED_MARKER)
            .finish()
    }
}

/// 绑定手机号请求载荷（`POST /api/v2/account/bindPhone`）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BindPhoneRequest {
    pub phone: String,
    pub code: String,
}

impl fmt::Debug for BindPhoneRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BindPhoneRequest")
            .field("phone", &self.phone)
            .field("code", &REDACTED_MARKER)
            .finish()
    }
}

/// MOONDROP Hub 鉴权接口返回的已登录会话令牌包。
///
/// 生产环境须存入系统安全凭据库（Keychain / Credential Manager / Secret Service），
/// 严禁明文落盘至日志或普通 JSON 配置。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AccountSessionTokens {
    #[serde(alias = "access_token")]
    pub access_token: String,
    #[serde(alias = "refresh_token")]
    pub refresh_token: String,
    #[serde(alias = "expires_at_unix_sec")]
    pub expires_at_unix_sec: u64,
}

impl AccountSessionTokens {
    /// 判断在给定 Unix 时间戳下是否已进入提前刷新窗口（默认 300 秒）。
    pub const fn should_refresh_at(&self, now_unix_sec: u64, lead_secs: u64) -> bool {
        now_unix_sec.saturating_add(lead_secs) >= self.expires_at_unix_sec
    }
}

impl fmt::Debug for AccountSessionTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountSessionTokens")
            .field("access_token", &REDACTED_MARKER)
            .field("refresh_token", &REDACTED_MARKER)
            .field("expires_at_unix_sec", &self.expires_at_unix_sec)
            .finish()
    }
}

/// 带并发互斥、`refresh_token` CAS 校验与可选 [`crate::credentials::CredentialStore`] 持久化的异步会话管理器。
#[cfg(feature = "client")]
struct SessionState {
    tokens: Option<AccountSessionTokens>,
    account_hint: Option<String>,
}

#[cfg(feature = "client")]
pub struct AuthSessionManager {
    region: crate::region::CommunityRegion,
    state: tokio::sync::RwLock<SessionState>,
    refresh_lock: tokio::sync::Mutex<()>,
    store: Option<std::sync::Arc<dyn crate::credentials::CredentialStore>>,
}

#[cfg(feature = "client")]
impl fmt::Debug for AuthSessionManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthSessionManager")
            .field("region", &self.region)
            .field("has_credential_store", &self.store.is_some())
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "client")]
impl AuthSessionManager {
    pub fn new(initial: Option<AccountSessionTokens>) -> Self {
        Self::new_for_region(crate::region::CommunityRegion::default(), initial)
    }

    /// 创建绑定指定区域但无持久化存储的内存会话管理器。
    pub fn new_for_region(
        region: crate::region::CommunityRegion,
        initial: Option<AccountSessionTokens>,
    ) -> Self {
        Self {
            region,
            state: tokio::sync::RwLock::new(SessionState {
                tokens: initial,
                account_hint: None,
            }),
            refresh_lock: tokio::sync::Mutex::new(()),
            store: None,
        }
    }

    /// 创建绑定安全凭据存储的会话管理器（默认区域为传入 `region`）。
    pub fn with_credential_store(
        region: crate::region::CommunityRegion,
        store: std::sync::Arc<dyn crate::credentials::CredentialStore>,
    ) -> Self {
        Self::with_credential_store_and_session(region, None, store)
    }

    /// 创建绑定安全凭据存储且带初始内存会话的管理器。
    pub fn with_credential_store_and_session(
        region: crate::region::CommunityRegion,
        initial: Option<AccountSessionTokens>,
        store: std::sync::Arc<dyn crate::credentials::CredentialStore>,
    ) -> Self {
        Self {
            region,
            state: tokio::sync::RwLock::new(SessionState {
                tokens: initial,
                account_hint: None,
            }),
            refresh_lock: tokio::sync::Mutex::new(()),
            store: Some(store),
        }
    }

    /// 返回会话管理器绑定的区域。
    pub const fn region(&self) -> crate::region::CommunityRegion {
        self.region
    }

    /// 是否已绑定持久化安全凭据存储。
    pub fn has_credential_store(&self) -> bool {
        self.store.is_some()
    }

    /// 启动时从绑定的 `CredentialStore` 恢复当前区域的会话令牌。
    pub async fn restore_from_store(
        &self,
    ) -> Result<Option<AccountSessionTokens>, crate::error::CommunityError> {
        let Some(store) = &self.store else {
            return Ok(None);
        };
        let mut guard = self.state.write().await;
        let Some(creds) = store.load(self.region)? else {
            return Ok(None);
        };
        let tokens = creds.tokens;
        guard.tokens = Some(tokens.clone());
        guard.account_hint = creds.account_hint;
        Ok(Some(tokens))
    }

    /// 写入会话令牌并同步持久化至绑定的 `CredentialStore`（先落盘成功，再提交内存态）。
    pub async fn persist_session(
        &self,
        tokens: AccountSessionTokens,
        account_hint: Option<String>,
    ) -> Result<(), crate::error::CommunityError> {
        let mut guard = self.state.write().await;
        let next_hint = account_hint.or_else(|| guard.account_hint.clone());
        if let Some(store) = &self.store {
            let record = crate::credentials::StoredRegionCredentials::new(
                self.region,
                next_hint.clone(),
                tokens.clone(),
            );
            store.save(&record)?;
        }
        guard.tokens = Some(tokens);
        guard.account_hint = next_hint;
        Ok(())
    }

    /// 写入或替换当前内存会话令牌（不触发磁盘持久化）。
    pub async fn set_session(&self, tokens: AccountSessionTokens) {
        let mut guard = self.state.write().await;
        guard.tokens = Some(tokens);
    }

    /// 清空当前内存会话令牌（不删除凭据存储）。
    pub async fn clear(&self) {
        let mut guard = self.state.write().await;
        guard.tokens = None;
        guard.account_hint = None;
    }

    /// 清空内存会话并同步从 `CredentialStore` 删除当前区域凭据（退出登录/注销时使用）。
    pub async fn clear_and_delete(&self) -> Result<(), crate::error::CommunityError> {
        let mut guard = self.state.write().await;
        guard.tokens = None;
        guard.account_hint = None;
        if let Some(store) = &self.store {
            store.delete(self.region)?;
        }
        Ok(())
    }

    /// 返回当前会话令牌快照（克隆）。
    pub async fn current(&self) -> Option<AccountSessionTokens> {
        self.state.read().await.tokens.clone()
    }

    /// 返回当前会话记录的脱敏账号提示。
    pub async fn account_hint(&self) -> Option<String> {
        self.state.read().await.account_hint.clone()
    }

    /// 严格按 CAS 语义更新令牌：仅当当前存储的 `refresh_token` 与期望值一致时写入；
    /// 若已绑定 `CredentialStore`，会在同一写锁内先持久化新令牌再更新内存态。
    pub async fn compare_and_swap(
        &self,
        expected_refresh_token: &str,
        next_tokens: AccountSessionTokens,
    ) -> Result<(), crate::error::CommunityError> {
        let mut guard = self.state.write().await;
        let matches = guard
            .tokens
            .as_ref()
            .is_some_and(|t| t.refresh_token == expected_refresh_token);
        if !matches {
            return Err(crate::error::CommunityError::RefreshTokenChanged);
        }
        if let Some(store) = &self.store {
            let record = crate::credentials::StoredRegionCredentials::new(
                self.region,
                guard.account_hint.clone(),
                next_tokens.clone(),
            );
            store.save(&record)?;
        }
        guard.tokens = Some(next_tokens);
        Ok(())
    }

    /// 获取可用的 `access_token`；若距过期不足 `TOKEN_REFRESH_LEAD_SECS`（300 s），
    /// 在互斥锁内执行刷新并校验 `refresh_token` 未被并发修改，避免重复刷新导致旧令牌失效。
    pub async fn ensure_valid_access_token<F, Fut>(
        &self,
        now_unix_sec: u64,
        refresher: F,
    ) -> Result<String, crate::error::CommunityError>
    where
        F: FnOnce(String) -> Fut,
        Fut: std::future::Future<Output = Result<AccountSessionTokens, crate::error::CommunityError>>,
    {
        let observed_refresh = {
            let guard = self.state.read().await;
            let Some(tokens) = guard.tokens.as_ref() else {
                return Err(crate::error::CommunityError::AuthRequired {
                    endpoint: "account/mine",
                });
            };
            if !tokens.should_refresh_at(now_unix_sec, TOKEN_REFRESH_LEAD_SECS) {
                return Ok(tokens.access_token.clone());
            }
            tokens.refresh_token.clone()
        };

        let _refresh_guard = self.refresh_lock.lock().await;

        let refresh_to_use = {
            let guard = self.state.read().await;
            let Some(tokens) = guard.tokens.as_ref() else {
                return Err(crate::error::CommunityError::RefreshTokenChanged);
            };
            if !tokens.should_refresh_at(now_unix_sec, TOKEN_REFRESH_LEAD_SECS) {
                // 其他并发协程已先行完成刷新，直接复用新 access_token。
                return Ok(tokens.access_token.clone());
            }
            if tokens.refresh_token != observed_refresh {
                return Err(crate::error::CommunityError::RefreshTokenChanged);
            }
            tokens.refresh_token.clone()
        };

        let next_tokens = refresher(refresh_to_use.clone()).await?;
        let next_access = next_tokens.access_token.clone();
        self.compare_and_swap(&refresh_to_use, next_tokens).await?;
        Ok(next_access)
    }
}

#[cfg(test)]
mod tests {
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
}
