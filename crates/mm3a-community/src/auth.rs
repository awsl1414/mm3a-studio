//! 账号认证请求/响应 DTO、敏感字段脱敏 `Debug` 实现与并发刷新 CAS 状态机。

use std::fmt;

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

#[cfg(feature = "client")]
#[path = "auth_session.rs"]
mod session;

#[cfg(feature = "client")]
pub use session::AuthSessionManager;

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

impl Drop for AccountLoginRequest {
    fn drop(&mut self) {
        self.password.zeroize();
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

impl Drop for WireLoginPayload {
    fn drop(&mut self) {
        match self {
            Self::Email { password, .. } | Self::Username { password, .. } => password.zeroize(),
            Self::PhoneCode { code, .. } => code.zeroize(),
        }
    }
}

impl fmt::Debug for WireLoginPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Email { email, .. } => f
                .debug_struct("WireLoginPayload::Email")
                .field("email", &crate::credentials::mask_account_hint(email))
                .field("password", &REDACTED_MARKER)
                .finish(),
            Self::Username { username, .. } => f
                .debug_struct("WireLoginPayload::Username")
                .field("username", &crate::credentials::mask_account_hint(username))
                .field("password", &REDACTED_MARKER)
                .finish(),
            Self::PhoneCode { phone, .. } => f
                .debug_struct("WireLoginPayload::PhoneCode")
                .field("phone", &crate::credentials::mask_account_hint(phone))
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

impl Zeroize for AccountEmailRegisterRequest {
    fn zeroize(&mut self) {
        self.password.zeroize();
        self.code.zeroize();
    }
}

impl fmt::Debug for AccountEmailRegisterRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountEmailRegisterRequest")
            .field("username", &self.username)
            .field("email", &crate::credentials::mask_account_hint(&self.email))
            .field("password", &REDACTED_MARKER)
            .field("code", &REDACTED_MARKER)
            .finish()
    }
}

impl fmt::Debug for AccountLoginRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountLoginRequest")
            .field(
                "account",
                &crate::credentials::mask_account_hint(&self.account),
            )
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

impl Drop for AccountRefreshRequest {
    fn drop(&mut self) {
        self.refresh_token.zeroize();
    }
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

impl Drop for VerificationCodeRequest {
    fn drop(&mut self) {
        if let Some(code) = &mut self.code {
            code.zeroize();
        }
    }
}

impl fmt::Debug for VerificationCodeRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerificationCodeRequest")
            .field(
                "target",
                &crate::credentials::mask_account_hint(&self.target),
            )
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

impl Drop for ForgotPasswordRequest {
    fn drop(&mut self) {
        self.code.zeroize();
        self.password.zeroize();
    }
}

impl fmt::Debug for ForgotPasswordRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ForgotPasswordRequest")
            .field(
                "account",
                &crate::credentials::mask_account_hint(&self.account),
            )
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

impl Drop for BindPhoneRequest {
    fn drop(&mut self) {
        self.code.zeroize();
    }
}

impl fmt::Debug for BindPhoneRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BindPhoneRequest")
            .field("phone", &crate::credentials::mask_account_hint(&self.phone))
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

impl Drop for AccountSessionTokens {
    fn drop(&mut self) {
        self.access_token.zeroize();
        self.refresh_token.zeroize();
    }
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

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
