//! 账号认证请求/响应 DTO、敏感字段脱敏 `Debug` 实现与并发刷新 CAS 状态机。

use std::fmt;

use serde::{Deserialize, Serialize};

/// 官方客户端默认的令牌提前刷新窗口（过期前 300 秒 / 5 分钟）。
pub const TOKEN_REFRESH_LEAD_SECS: u64 = 300;

/// 统一脱敏占位文本，避免任何凭据进入日志或格式化输出。
pub const REDACTED_MARKER: &str = "[REDACTED]";

/// 默认访问令牌有效期兜底（仅当服务端未返回任何过期字段时使用，1 小时）。
pub const DEFAULT_TOKEN_TTL_SECS: u64 = 3_600;

/// 官方 Hub `RegisterDialog` 用户名最小字符数。
pub const REGISTER_USERNAME_MIN_CHARS: usize = 3;
/// 官方 Hub `RegisterDialog` 用户名最大字符数。
pub const REGISTER_USERNAME_MAX_CHARS: usize = 32;
/// 官方 Hub `RegisterDialog` 邮箱最大字符数。
pub const REGISTER_EMAIL_MAX_CHARS: usize = 180;
/// 官方 Hub `RegisterDialog` 密码最小字符数。
pub const REGISTER_PASSWORD_MIN_CHARS: usize = 6;
/// 官方 Hub `RegisterDialog` 密码最大字符数。
pub const REGISTER_PASSWORD_MAX_CHARS: usize = 12;

/// 判断输入是否为邮箱地址（对齐官方 Hub `type-C2-rhQoX.js` 规则）。
pub fn is_email_address(account: &str) -> bool {
    let trimmed = account.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('.')
        || trimmed.contains("..")
        || trimmed.chars().any(char::is_whitespace)
    {
        return false;
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return false;
    }
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    !host.is_empty() && tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic())
}

/// 判断输入是否为中国大陆 11 位手机号（对齐官方 Hub `patterns-DoZIqkb3.js`: `/^1[3-9]\d{9}$/`）。
pub fn is_mainland_cn_phone(account: &str) -> bool {
    let bytes = account.trim().as_bytes();
    bytes.len() == 11
        && bytes[0] == b'1'
        && (b'3'..=b'9').contains(&bytes[1])
        && bytes[2..].iter().all(u8::is_ascii_digit)
}

/// 校验用于发送验证码或注册的邮箱格式与长度边界（合法邮箱且 ≤180 字符）。
pub fn validate_email_for_code(email: &str) -> Result<String, crate::error::CommunityError> {
    let trimmed = email.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > REGISTER_EMAIL_MAX_CHARS
        || !is_email_address(trimmed)
    {
        return Err(crate::error::CommunityError::InvalidAuthInput {
            field: "email",
            reason: format!("请输入合法且不超过 {REGISTER_EMAIL_MAX_CHARS} 字符的邮箱地址"),
        });
    }
    Ok(trimmed.to_owned())
}

/// 账号登录请求载荷（客户端高层输入；发往线上 `/api/v2/account[/global]/login` 时
/// 由 [`AccountLoginRequest::to_wire_payload`] 严格按官方 Hub 规则映射为 `email` 或 `username`）。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AccountLoginRequest {
    #[serde(alias = "identifier")]
    pub account: String,
    pub password: String,
}

impl AccountLoginRequest {
    /// 按官方 MOONDROP Hub `LoginDialog` 线上行为构造密码登录 JSON 载荷：
    /// 邮箱发送 `{ email, password }`，非邮箱发送 `{ username, password }`。
    ///
    /// 注意：线上服务端只要收到 `phone` 字段就会强制走短信验证码校验路径（发密码必回 `1008`），
    /// 因此密码登录严禁发送 `phone` 字段。
    pub fn to_wire_payload(&self, _region: crate::region::CommunityRegion) -> WireLoginPayload {
        let trimmed = self.account.trim();
        if is_email_address(trimmed) {
            WireLoginPayload::Email {
                email: trimmed.to_owned(),
                password: self.password.clone(),
            }
        } else {
            WireLoginPayload::Username {
                username: trimmed.to_owned(),
                password: self.password.clone(),
            }
        }
    }
}

/// 实际发往 `cdn-service` `/api/v2/account[/global]/login` 的白名单线协议载荷（严禁发送 `account`）。
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum WireLoginPayload {
    Email {
        email: String,
        password: String,
    },
    Username {
        username: String,
        password: String,
    },
    /// 仅供协议完整性保留：中国区手机短信验证码登录（发送短信受人机验证门控）。
    PhoneCode {
        phone: String,
        code: String,
    },
}

impl fmt::Debug for WireLoginPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Email { email, .. } => f
                .debug_struct("WireLoginPayload::Email")
                .field("email", email)
                .field("password", &REDACTED_MARKER)
                .finish(),
            Self::Username { username, .. } => f
                .debug_struct("WireLoginPayload::Username")
                .field("username", username)
                .field("password", &REDACTED_MARKER)
                .finish(),
            Self::PhoneCode { phone, .. } => f
                .debug_struct("WireLoginPayload::PhoneCode")
                .field("phone", phone)
                .field("code", &REDACTED_MARKER)
                .finish(),
        }
    }
}

/// 登录成功后的完整响应（含脱敏令牌及可选服务端返回的用户昵称、用户名与资料元数据）。
#[derive(Clone, PartialEq, Eq)]
pub struct AccountLoginResponse {
    pub tokens: AccountSessionTokens,
    pub username: Option<String>,
    pub nickname: Option<String>,
    pub profile_pic: Option<String>,
    pub user_uuid: Option<String>,
    pub email: Option<String>,
}

impl AccountLoginResponse {
    /// 优先返回服务端非空 `nickname`，其次返回非空 `username`。
    pub fn display_name(&self) -> Option<&str> {
        self.nickname
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                self.username
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
    }
}

impl fmt::Debug for AccountLoginResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let masked_email = self
            .email
            .as_deref()
            .map(crate::credentials::mask_account_hint);
        f.debug_struct("AccountLoginResponse")
            .field("tokens", &self.tokens)
            .field("username", &self.username)
            .field("nickname", &self.nickname)
            .field("profile_pic", &self.profile_pic)
            .field("user_uuid", &self.user_uuid)
            .field("email", &masked_email)
            .finish()
    }
}

/// 应用内邮箱注册请求载荷（`POST /api/v2/account` 或 `POST /api/v2/account/global`）。
///
/// 敏感字段 `password` 与 `code` 在 `Debug` 中强制脱敏。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AccountEmailRegisterRequest {
    pub username: String,
    pub email: String,
    pub password: String,
    pub code: String,
}

impl AccountEmailRegisterRequest {
    /// 按官方 Hub `RegisterDialog` 校验注册字段边界，返回规范化后的待发送载荷。
    pub fn validate(&self) -> Result<Self, crate::error::CommunityError> {
        let username = self.username.trim();
        let username_len = username.chars().count();
        if !(REGISTER_USERNAME_MIN_CHARS..=REGISTER_USERNAME_MAX_CHARS).contains(&username_len) {
            return Err(crate::error::CommunityError::InvalidAuthInput {
                field: "username",
                reason: format!(
                    "用户名长度须在 {REGISTER_USERNAME_MIN_CHARS}–{REGISTER_USERNAME_MAX_CHARS} 个字符之间"
                ),
            });
        }

        let email = validate_email_for_code(&self.email)?;

        let password_len = self.password.chars().count();
        if !(REGISTER_PASSWORD_MIN_CHARS..=REGISTER_PASSWORD_MAX_CHARS).contains(&password_len) {
            return Err(crate::error::CommunityError::InvalidAuthInput {
                field: "password",
                reason: format!(
                    "密码长度须在 {REGISTER_PASSWORD_MIN_CHARS}–{REGISTER_PASSWORD_MAX_CHARS} 个字符之间"
                ),
            });
        }

        let code = self.code.trim();
        if code.is_empty() {
            return Err(crate::error::CommunityError::InvalidAuthInput {
                field: "code",
                reason: "邮箱验证码不能为空".to_owned(),
            });
        }

        Ok(Self {
            username: username.to_owned(),
            email,
            password: self.password.clone(),
            code: code.to_owned(),
        })
    }
}

impl fmt::Debug for AccountEmailRegisterRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountEmailRegisterRequest")
            .field("username", &self.username)
            .field("email", &self.email)
            .field("password", &REDACTED_MARKER)
            .field("code", &REDACTED_MARKER)
            .finish()
    }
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
    nickname: Option<String>,
    user_uuid: Option<String>,
    email: Option<String>,
    avatar_path: Option<String>,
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
                nickname: None,
                user_uuid: None,
                email: None,
                avatar_path: None,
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
                nickname: None,
                user_uuid: None,
                email: None,
                avatar_path: None,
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
        guard.nickname = creds.nickname;
        guard.user_uuid = creds.user_uuid;
        guard.email = creds.email;
        guard.avatar_path = creds.avatar_path;
        Ok(Some(tokens))
    }

    /// 写入会话令牌并同步持久化至绑定的 `CredentialStore`（先落盘成功，再提交内存态）。
    pub async fn persist_session(
        &self,
        tokens: AccountSessionTokens,
        account_hint: Option<String>,
    ) -> Result<(), crate::error::CommunityError> {
        self.persist_session_with_nickname(tokens, account_hint, None)
            .await
    }

    /// 写入会话令牌、脱敏账号提示与可选昵称，并同步持久化至 `CredentialStore`。
    pub async fn persist_session_with_nickname(
        &self, tokens: AccountSessionTokens, account_hint: Option<String>, nickname: Option<String>,
    ) -> Result<(), crate::error::CommunityError> {
        self.persist_session_with_profile(tokens, account_hint, nickname, None, None, None).await
    }

    /// 写入会话令牌与完整资料（仅在同账号刷新时沿用缺失字段；跨账号切换时无条件清空前任资料）。
    #[allow(clippy::too_many_arguments)]
    pub async fn persist_session_with_profile(
        &self, tokens: AccountSessionTokens, account_hint: Option<String>,
        nickname: Option<String>, user_uuid: Option<String>, email: Option<String>, avatar_path: Option<String>,
    ) -> Result<(), crate::error::CommunityError> {
        self.write_session_with_profile(tokens, account_hint, nickname, user_uuid, email, avatar_path, false).await
    }

    /// 新登录路径专用：无条件用新账号字段全量覆盖内存与持久化会话，绝不继承前任账号隐私资料。
    #[allow(clippy::too_many_arguments)]
    pub async fn replace_session_with_profile(
        &self, tokens: AccountSessionTokens, account_hint: Option<String>,
        nickname: Option<String>, user_uuid: Option<String>, email: Option<String>, avatar_path: Option<String>,
    ) -> Result<(), crate::error::CommunityError> {
        self.write_session_with_profile(tokens, account_hint, nickname, user_uuid, email, avatar_path, true).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn write_session_with_profile(
        &self, tokens: AccountSessionTokens, account_hint: Option<String>,
        nickname: Option<String>, user_uuid: Option<String>, email: Option<String>, avatar_path: Option<String>,
        force_replace: bool,
    ) -> Result<(), crate::error::CommunityError> {
        let mut guard = self.state.write().await;
        let uuid_switched = user_uuid.as_deref().is_some_and(|n| guard.user_uuid.as_deref().is_some_and(|o| o != n));
        let replace = force_replace || uuid_switched;
        let next_hint = if replace { account_hint } else { account_hint.or_else(|| guard.account_hint.clone()) };
        let next_nickname = if replace { nickname } else { nickname.or_else(|| guard.nickname.clone()) };
        let next_user_uuid = if replace { user_uuid } else { user_uuid.or_else(|| guard.user_uuid.clone()) };
        let next_email = if replace { email } else { email.or_else(|| guard.email.clone()) };
        let next_avatar_path = if replace { avatar_path } else { avatar_path.or_else(|| guard.avatar_path.clone()) };
        if let Some(store) = &self.store {
            let record = crate::credentials::StoredRegionCredentials::with_profile(self.region, next_hint.clone(), next_nickname.clone(), next_user_uuid.clone(), next_email.clone(), next_avatar_path.clone(), tokens.clone());
            store.save(&record)?;
        }
        (guard.tokens, guard.account_hint, guard.nickname, guard.user_uuid, guard.email, guard.avatar_path) =
            (Some(tokens), next_hint, next_nickname, next_user_uuid, next_email, next_avatar_path);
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
        guard.nickname = None;
        guard.user_uuid = None;
        guard.email = None;
        guard.avatar_path = None;
    }

    /// 清空内存会话并同步从 `CredentialStore` 删除当前区域凭据（退出登录/注销时使用）。
    pub async fn clear_and_delete(&self) -> Result<(), crate::error::CommunityError> {
        let mut guard = self.state.write().await;
        guard.tokens = None;
        guard.account_hint = None;
        guard.nickname = None;
        guard.user_uuid = None;
        guard.email = None;
        guard.avatar_path = None;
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
            let record = crate::credentials::StoredRegionCredentials::with_profile(
                self.region,
                guard.account_hint.clone(),
                guard.nickname.clone(),
                guard.user_uuid.clone(),
                guard.email.clone(),
                guard.avatar_path.clone(),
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

        let global_num_login =
            cn_phone_login.to_wire_payload(crate::region::CommunityRegion::Global);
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
}
