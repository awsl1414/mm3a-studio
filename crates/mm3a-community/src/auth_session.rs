//! 带并发刷新互斥、代次 CAS 校验与非阻塞 `spawn_blocking` 凭据持久化的异步会话管理器。

use std::fmt;
use std::sync::Arc;

use crate::auth::{AccountSessionTokens, TOKEN_REFRESH_LEAD_SECS};
use crate::credentials::{CredentialStore, StoredRegionCredentials};
use crate::error::CommunityError;
use crate::region::CommunityRegion;

struct SessionState {
    tokens: Option<AccountSessionTokens>,
    account_hint: Option<String>,
    nickname: Option<String>,
    user_uuid: Option<String>,
    email: Option<String>,
    avatar_path: Option<String>,
    /// 单调会话代次：任何登录/恢复/清除/刷新提交均递增，杜绝并发刷新 ABA 与退出复活竞态。
    generation: u64,
}

impl SessionState {
    const fn new(initial: Option<AccountSessionTokens>) -> Self {
        Self {
            tokens: initial,
            account_hint: None,
            nickname: None,
            user_uuid: None,
            email: None,
            avatar_path: None,
            generation: 0,
        }
    }

    fn bump_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    fn clear_fields(&mut self) {
        self.tokens = None;
        self.account_hint = None;
        self.nickname = None;
        self.user_uuid = None;
        self.email = None;
        self.avatar_path = None;
        self.bump_generation();
    }
}

/// 带并发互斥、`refresh_token` + 代次 CAS 校验与可选 [`CredentialStore`] 持久化的异步会话管理器。
///
/// 锁序不变量（严防死锁与阻塞 Tokio 工作线程）：
/// - 锁获取全序严格为 `refresh_lock` -> `store_lock` -> `state`；
/// - `state`（`RwLock`）仅短持纯内存读写，绝不跨越 `.await` 或任何磁盘/Keyring 阻塞 I/O；
/// - 所有 `CredentialStore` 同步调用统一卸载至 `tokio::task::spawn_blocking`。
pub struct AuthSessionManager {
    region: CommunityRegion,
    state: tokio::sync::RwLock<SessionState>,
    refresh_lock: tokio::sync::Mutex<()>,
    store_lock: tokio::sync::Mutex<()>,
    store: Option<Arc<dyn CredentialStore>>,
}

impl fmt::Debug for AuthSessionManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthSessionManager")
            .field("region", &self.region)
            .field("has_credential_store", &self.store.is_some())
            .finish_non_exhaustive()
    }
}

impl AuthSessionManager {
    pub fn new(initial: Option<AccountSessionTokens>) -> Self {
        Self::new_for_region(CommunityRegion::default(), initial)
    }

    /// 创建绑定指定区域但无持久化存储的内存会话管理器。
    pub fn new_for_region(region: CommunityRegion, initial: Option<AccountSessionTokens>) -> Self {
        Self {
            region,
            state: tokio::sync::RwLock::new(SessionState::new(initial)),
            refresh_lock: tokio::sync::Mutex::new(()),
            store_lock: tokio::sync::Mutex::new(()),
            store: None,
        }
    }

    /// 创建绑定安全凭据存储的会话管理器（默认区域为传入 `region`）。
    pub fn with_credential_store(region: CommunityRegion, store: Arc<dyn CredentialStore>) -> Self {
        Self::with_credential_store_and_session(region, None, store)
    }

    /// 创建绑定安全凭据存储且带初始内存会话的管理器。
    pub fn with_credential_store_and_session(
        region: CommunityRegion,
        initial: Option<AccountSessionTokens>,
        store: Arc<dyn CredentialStore>,
    ) -> Self {
        Self {
            region,
            state: tokio::sync::RwLock::new(SessionState::new(initial)),
            refresh_lock: tokio::sync::Mutex::new(()),
            store_lock: tokio::sync::Mutex::new(()),
            store: Some(store),
        }
    }

    /// 返回会话管理器绑定的区域。
    pub const fn region(&self) -> CommunityRegion {
        self.region
    }

    /// 是否已绑定持久化安全凭据存储。
    pub fn has_credential_store(&self) -> bool {
        self.store.is_some()
    }

    /// 启动时从绑定的 `CredentialStore` 恢复当前区域的会话令牌（经 `spawn_blocking` 异步卸载）。
    pub async fn restore_from_store(&self) -> Result<Option<AccountSessionTokens>, CommunityError> {
        let Some(store) = self.store.as_ref().map(Arc::clone) else {
            return Ok(None);
        };
        let _store_guard = self.store_lock.lock().await;
        let region = self.region;
        let Some(creds) = run_blocking_store("load", move || store.load(region)).await? else {
            return Ok(None);
        };
        let tokens = creds.tokens;
        let mut guard = self.state.write().await;
        guard.tokens = Some(tokens.clone());
        guard.account_hint = creds.account_hint;
        guard.nickname = creds.nickname;
        guard.user_uuid = creds.user_uuid;
        guard.email = creds.email;
        guard.avatar_path = creds.avatar_path;
        guard.bump_generation();
        Ok(Some(tokens))
    }

    /// 写入会话令牌并同步持久化至绑定的 `CredentialStore`（先落盘成功，再提交内存态）。
    pub async fn persist_session(
        &self,
        tokens: AccountSessionTokens,
        account_hint: Option<String>,
    ) -> Result<(), CommunityError> {
        self.persist_session_with_nickname(tokens, account_hint, None)
            .await
    }

    /// 写入会话令牌、脱敏账号提示与可选昵称，并同步持久化至 `CredentialStore`。
    pub async fn persist_session_with_nickname(
        &self,
        tokens: AccountSessionTokens,
        account_hint: Option<String>,
        nickname: Option<String>,
    ) -> Result<(), CommunityError> {
        self.persist_session_with_profile(tokens, account_hint, nickname, None, None, None)
            .await
    }

    /// 写入会话令牌与完整资料（仅在同账号刷新时沿用缺失字段；跨账号切换时无条件清空前任资料）。
    #[allow(clippy::too_many_arguments)]
    pub async fn persist_session_with_profile(
        &self,
        tokens: AccountSessionTokens,
        account_hint: Option<String>,
        nickname: Option<String>,
        user_uuid: Option<String>,
        email: Option<String>,
        avatar_path: Option<String>,
    ) -> Result<(), CommunityError> {
        self.write_session_with_profile(
            tokens,
            account_hint,
            nickname,
            user_uuid,
            email,
            avatar_path,
            false,
        )
        .await
    }

    /// 新登录路径专用：无条件用新账号字段全量覆盖内存与持久化会话，绝不继承前任账号隐私资料。
    #[allow(clippy::too_many_arguments)]
    pub async fn replace_session_with_profile(
        &self,
        tokens: AccountSessionTokens,
        account_hint: Option<String>,
        nickname: Option<String>,
        user_uuid: Option<String>,
        email: Option<String>,
        avatar_path: Option<String>,
    ) -> Result<(), CommunityError> {
        self.write_session_with_profile(
            tokens,
            account_hint,
            nickname,
            user_uuid,
            email,
            avatar_path,
            true,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn write_session_with_profile(
        &self,
        tokens: AccountSessionTokens,
        account_hint: Option<String>,
        nickname: Option<String>,
        user_uuid: Option<String>,
        email: Option<String>,
        avatar_path: Option<String>,
        force_replace: bool,
    ) -> Result<(), CommunityError> {
        let _store_guard = self.store_lock.lock().await;

        let (next_hint, next_nickname, next_user_uuid, next_email, next_avatar_path, record) = {
            let guard = self.state.read().await;
            let uuid_switched = user_uuid
                .as_deref()
                .is_some_and(|n| guard.user_uuid.as_deref().is_some_and(|o| o != n));
            let replace = force_replace || uuid_switched;
            let next_hint = if replace {
                account_hint
            } else {
                account_hint.or_else(|| guard.account_hint.clone())
            };
            let next_nickname = if replace {
                nickname
            } else {
                nickname.or_else(|| guard.nickname.clone())
            };
            let next_user_uuid = if replace {
                user_uuid
            } else {
                user_uuid.or_else(|| guard.user_uuid.clone())
            };
            let next_email = if replace {
                email
            } else {
                email.or_else(|| guard.email.clone())
            };
            let next_avatar_path = if replace {
                avatar_path
            } else {
                avatar_path.or_else(|| guard.avatar_path.clone())
            };
            let record = self.store.as_ref().map(|_| {
                StoredRegionCredentials::with_profile(
                    self.region,
                    next_hint.clone(),
                    next_nickname.clone(),
                    next_user_uuid.clone(),
                    next_email.clone(),
                    next_avatar_path.clone(),
                    tokens.clone(),
                )
            });
            (
                next_hint,
                next_nickname,
                next_user_uuid,
                next_email,
                next_avatar_path,
                record,
            )
        };

        if let (Some(store), Some(record)) = (self.store.as_ref().map(Arc::clone), record) {
            run_blocking_store("save", move || store.save(&record)).await?;
        }

        let mut guard = self.state.write().await;
        guard.tokens = Some(tokens);
        guard.account_hint = next_hint;
        guard.nickname = next_nickname;
        guard.user_uuid = next_user_uuid;
        guard.email = next_email;
        guard.avatar_path = next_avatar_path;
        guard.bump_generation();
        Ok(())
    }

    /// 写入或替换当前内存会话令牌（不触发磁盘持久化）。
    pub async fn set_session(&self, tokens: AccountSessionTokens) {
        let mut guard = self.state.write().await;
        guard.tokens = Some(tokens);
        guard.bump_generation();
    }

    /// 清空当前内存会话令牌（不删除凭据存储）。
    pub async fn clear(&self) {
        let mut guard = self.state.write().await;
        guard.clear_fields();
    }

    /// 清空内存会话并同步从 `CredentialStore` 删除当前区域凭据（退出登录/注销时使用）。
    pub async fn clear_and_delete(&self) -> Result<(), CommunityError> {
        let _store_guard = self.store_lock.lock().await;
        {
            let mut guard = self.state.write().await;
            guard.clear_fields();
        }
        if let Some(store) = self.store.as_ref().map(Arc::clone) {
            let region = self.region;
            run_blocking_store("delete", move || store.delete(region)).await?;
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

    /// 返回当前会话记录的展示昵称或用户名。
    pub async fn nickname(&self) -> Option<String> {
        self.state.read().await.nickname.clone()
    }

    /// 返回当前会话记录的用户 UUID。
    pub async fn user_uuid(&self) -> Option<String> {
        self.state.read().await.user_uuid.clone()
    }

    /// 返回当前会话记录的邮箱。
    pub async fn email(&self) -> Option<String> {
        self.state.read().await.email.clone()
    }

    /// 返回当前会话记录的头像路径或 URL。
    pub async fn avatar_path(&self) -> Option<String> {
        self.state.read().await.avatar_path.clone()
    }

    /// 严格按 CAS 语义更新令牌：仅当当前存储的 `refresh_token` 与期望值一致时写入；
    /// 若已绑定 `CredentialStore`，经 `spawn_blocking` 先持久化新令牌再更新内存态（绝不持 `RwLock` 阻塞）。
    pub async fn compare_and_swap(
        &self,
        expected_refresh_token: &str,
        next_tokens: AccountSessionTokens,
    ) -> Result<(), CommunityError> {
        self.compare_and_swap_inner(expected_refresh_token, None, next_tokens)
            .await
    }

    async fn compare_and_swap_inner(
        &self,
        expected_refresh_token: &str,
        expected_generation: Option<u64>,
        next_tokens: AccountSessionTokens,
    ) -> Result<(), CommunityError> {
        let _store_guard = self.store_lock.lock().await;
        let (observed_gen, record) = {
            let guard = self.state.read().await;
            if let Some(req_gen) = expected_generation
                && guard.generation != req_gen
            {
                return Err(CommunityError::RefreshTokenChanged);
            }
            let matches = guard
                .tokens
                .as_ref()
                .is_some_and(|t| t.refresh_token == expected_refresh_token);
            if !matches {
                return Err(CommunityError::RefreshTokenChanged);
            }
            let record = self.store.as_ref().map(|_| {
                StoredRegionCredentials::with_profile(
                    self.region,
                    guard.account_hint.clone(),
                    guard.nickname.clone(),
                    guard.user_uuid.clone(),
                    guard.email.clone(),
                    guard.avatar_path.clone(),
                    next_tokens.clone(),
                )
            });
            (guard.generation, record)
        };

        self.commit_tokens_if_generation_unchanged(observed_gen, next_tokens, record)
            .await
    }

    async fn commit_tokens_if_generation_unchanged(
        &self,
        expected_gen: u64,
        next_tokens: AccountSessionTokens,
        record: Option<StoredRegionCredentials>,
    ) -> Result<(), CommunityError> {
        if let (Some(store), Some(record)) = (self.store.as_ref().map(Arc::clone), record) {
            run_blocking_store("save", move || store.save(&record)).await?;
        }

        let cleared_during_save = {
            let mut guard = self.state.write().await;
            if guard.generation == expected_gen {
                guard.tokens = Some(next_tokens);
                guard.bump_generation();
                return Ok(());
            }
            guard.tokens.is_none()
        };

        // 若纯内存 `clear()` 在后台落盘窗口内清除了会话，顺带删除刚写入的陈旧文件防重启复活。
        if cleared_during_save && let Some(store) = self.store.as_ref().map(Arc::clone) {
            let region = self.region;
            let _ = run_blocking_store("delete", move || store.delete(region)).await;
        }
        Err(CommunityError::RefreshTokenChanged)
    }

    /// 在 `refresh_lock` 与会话代次护栏内执行显式刷新：
    /// - 串行化并发刷新，防止同 `refresh_token` 被重复提交导致单次轮换令牌失效；
    /// - 刷新在途若发生 `logout()` / `clear()` / 切号，代次变更立即触发 `RefreshTokenChanged`，绝不复活已退出会话。
    pub async fn refresh_with_lock<F, Fut>(
        &self,
        refresh_token: &str,
        refresher: F,
    ) -> Result<AccountSessionTokens, CommunityError>
    where
        F: FnOnce(String) -> Fut,
        Fut: std::future::Future<Output = Result<AccountSessionTokens, CommunityError>>,
    {
        let _refresh_guard = self.refresh_lock.lock().await;

        let (had_session, start_gen) = {
            let guard = self.state.read().await;
            if let Some(tokens) = guard.tokens.as_ref() {
                if tokens.refresh_token != refresh_token {
                    return Err(CommunityError::RefreshTokenChanged);
                }
                (true, guard.generation)
            } else {
                (false, guard.generation)
            }
        };

        let next_tokens = refresher(refresh_token.to_owned()).await?;

        let _store_guard = self.store_lock.lock().await;
        let record = {
            let guard = self.state.read().await;
            if guard.generation != start_gen {
                return Err(CommunityError::RefreshTokenChanged);
            }
            if had_session {
                let matches = guard
                    .tokens
                    .as_ref()
                    .is_some_and(|t| t.refresh_token == refresh_token);
                if !matches {
                    return Err(CommunityError::RefreshTokenChanged);
                }
            } else if guard.tokens.is_some() {
                return Err(CommunityError::RefreshTokenChanged);
            }
            self.store.as_ref().map(|_| {
                StoredRegionCredentials::with_profile(
                    self.region,
                    guard.account_hint.clone(),
                    guard.nickname.clone(),
                    guard.user_uuid.clone(),
                    guard.email.clone(),
                    guard.avatar_path.clone(),
                    next_tokens.clone(),
                )
            })
        };

        self.commit_tokens_if_generation_unchanged(start_gen, next_tokens.clone(), record)
            .await?;
        Ok(next_tokens)
    }

    /// 获取可用的 `access_token`；若距过期不足 `TOKEN_REFRESH_LEAD_SECS`（300 s），
    /// 在互斥锁内执行刷新并校验 `refresh_token` 与会话代次未被并发修改，避免重复刷新或退出复活。
    pub async fn ensure_valid_access_token<F, Fut>(
        &self,
        now_unix_sec: u64,
        refresher: F,
    ) -> Result<String, CommunityError>
    where
        F: FnOnce(String) -> Fut,
        Fut: std::future::Future<Output = Result<AccountSessionTokens, CommunityError>>,
    {
        let observed_refresh = {
            let guard = self.state.read().await;
            let Some(tokens) = guard.tokens.as_ref() else {
                return Err(CommunityError::AuthRequired {
                    endpoint: "account/mine",
                });
            };
            if !tokens.should_refresh_at(now_unix_sec, TOKEN_REFRESH_LEAD_SECS) {
                return Ok(tokens.access_token.clone());
            }
            tokens.refresh_token.clone()
        };

        let _refresh_guard = self.refresh_lock.lock().await;

        let (refresh_to_use, start_gen) = {
            let guard = self.state.read().await;
            let Some(tokens) = guard.tokens.as_ref() else {
                return Err(CommunityError::RefreshTokenChanged);
            };
            if !tokens.should_refresh_at(now_unix_sec, TOKEN_REFRESH_LEAD_SECS) {
                // 其他并发协程已先行完成刷新，直接复用新 access_token。
                return Ok(tokens.access_token.clone());
            }
            if tokens.refresh_token != observed_refresh {
                return Err(CommunityError::RefreshTokenChanged);
            }
            (tokens.refresh_token.clone(), guard.generation)
        };

        let next_tokens = refresher(refresh_to_use.clone()).await?;
        let next_access = next_tokens.access_token.clone();
        self.compare_and_swap_inner(&refresh_to_use, Some(start_gen), next_tokens)
            .await?;
        Ok(next_access)
    }
}

async fn run_blocking_store<T, F>(operation: &'static str, f: F) -> Result<T, CommunityError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, CommunityError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|err| CommunityError::CredentialStore {
            operation,
            message: format!("后台凭据存储任务异常终止：{err}"),
        })?
}
