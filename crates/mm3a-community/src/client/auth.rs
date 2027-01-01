//! 账号认证、注册、验证码、令牌刷新与注销接口。

use reqwest::Method;
use serde_json::Value;

use crate::auth::{
    AccountEmailRegisterRequest, AccountLoginRequest, AccountLoginResponse, AccountRefreshRequest,
    AccountSessionTokens, BindPhoneRequest, DEFAULT_TOKEN_TTL_SECS, ForgotPasswordRequest,
    WireLoginPayload, is_mainland_cn_phone, validate_email_for_code,
};
use crate::credentials::mask_account_hint;
use crate::error::CommunityError;
use crate::models::{ApiEnvelopeResponse, CommunityAccountProfile};

use super::CommunityClient;
use super::http::{
    current_unix_sec, decode_envelope_or_direct, decode_json, unwrap_envelope,
    unwrap_envelope_allow_empty_data,
};

impl CommunityClient {
    /// 按当前区域调用 `POST /api/v2/account/login` 或 `POST /api/v2/account/global/login`，
    /// 并在成功后将令牌与脱敏账号提示写入绑定的 `CredentialStore`。
    ///
    /// 严格按官方 Hub 生产行为：邮箱发送 `{ email, password }`，非邮箱发送 `{ username, password }`
    /// （严禁发送 `{ phone, password }`，否则服务端会强制走短信验证码路径并返回 `1008`）。
    /// 若用户输入中国大陆 11 位手机号且服务端返回 `6001`（账号不存在），则返回专用错误
    /// [`CommunityError::PhonePasswordUnsupported`]。
    pub async fn login(
        &self,
        req: &AccountLoginRequest,
    ) -> Result<AccountSessionTokens, CommunityError> {
        self.login_with_profile(req).await.map(|res| res.tokens)
    }

    /// 登录并返回令牌及服务端响应中可选的用户昵称/用户名。
    pub async fn login_with_profile(
        &self,
        req: &AccountLoginRequest,
    ) -> Result<AccountLoginResponse, CommunityError> {
        let path = self.region.login_path();
        let label = format!("POST api/v2/{path}");
        let url = self.community_url("v2", path);
        let wire = req.to_wire_payload(self.region);
        let trimmed_account = req.account.trim();

        let outcome = match self.post_login_wire(&url, &wire, &label).await {
            Ok(outcome) => outcome,
            Err(CommunityError::ApiError { code: 6001, .. })
                if is_mainland_cn_phone(trimmed_account) =>
            {
                return Err(CommunityError::PhonePasswordUnsupported);
            }
            Err(err) => return Err(err),
        };

        let display_name = outcome.display_name().map(str::to_owned);
        self.auth
            .replace_session_with_profile(
                outcome.tokens.clone(),
                Some(mask_account_hint(trimmed_account)),
                display_name,
                outcome.user_uuid.clone(),
                outcome.email.clone(),
                outcome.profile_pic.clone(),
            )
            .await?;
        Ok(outcome)
    }

    async fn post_login_wire(
        &self,
        url: &str,
        wire: &WireLoginPayload,
        label: &str,
    ) -> Result<AccountLoginResponse, CommunityError> {
        let resp = self
            .send_json_request(self.api_http.post(url).json(wire), label)
            .await?;
        let env: ApiEnvelopeResponse<WireSessionTokens> = decode_json(resp, label).await?;
        let raw_tokens = unwrap_envelope(env, label)?;
        raw_tokens.into_login_response(None, label)
    }

    /// 发送注册用邮箱验证码（`POST /api/v1/email/send`，无 CAPTCHA，兼容 `code: 0 | 200`）。
    pub async fn send_email_verification_code(&self, email: &str) -> Result<(), CommunityError> {
        let normalized_email = validate_email_for_code(email)?;
        let label = "POST api/v1/email/send";
        let url = self.community_url("v1", "email/send");
        let payload = serde_json::json!({ "email": normalized_email });
        let resp = self
            .send_json_request(self.api_http.post(url).json(&payload), label)
            .await?;
        let env: ApiEnvelopeResponse<Value> = decode_json(resp, label).await?;
        let _ = unwrap_envelope_allow_empty_data(env, label)?;
        Ok(())
    }

    /// 使用邮箱验证码注册水月雨官方社区账号（`POST /api/v2/account` 或 `/api/v2/account/global`）。
    ///
    /// 发送前按官方 Hub `RegisterDialog` 严格校验字段边界（`username` 3–32、`email` 合法且 ≤180、
    /// `password` 6–12、`code` 非空），并解包信封错误码（精确透传 `1002`/`1003`/`1007`/`1008`/`6002` 等）。
    pub async fn register_with_email(
        &self,
        req: &AccountEmailRegisterRequest,
    ) -> Result<Value, CommunityError> {
        let validated = req.validate()?;
        let path = self.region.register_path();
        let label = format!("POST api/v2/{path}");
        let url = self.community_url("v2", path);
        let resp = self
            .send_json_request(self.api_http.post(url).json(&validated), &label)
            .await?;
        let env: ApiEnvelopeResponse<Value> = decode_json(resp, &label).await?;
        unwrap_envelope_allow_empty_data(env, &label)
    }

    /// 按当前区域调用 `POST /api/v2/account` 或 `POST /api/v2/account/global`。
    pub async fn register(&self, payload: &Value) -> Result<Value, CommunityError> {
        let path = self.region.register_path();
        let label = format!("POST api/v2/{path}");
        let url = self.community_url("v2", path);
        self.send_for_value(self.api_http.post(url).json(payload), &label)
            .await
    }

    /// 发送短信验证码（`POST /api/v1/sms/sendV2`）。
    pub async fn send_sms_code(&self, payload: &Value) -> Result<Value, CommunityError> {
        let label = "POST api/v1/sms/sendV2";
        let url = self.community_url("v1", "sms/sendV2");
        self.send_for_value(self.api_http.post(url).json(payload), label)
            .await
    }

    /// 发送邮箱验证码（`POST /api/v1/email/send`）。
    pub async fn send_email_code(&self, payload: &Value) -> Result<Value, CommunityError> {
        let label = "POST api/v1/email/send";
        let url = self.community_url("v1", "email/send");
        self.send_for_value(self.api_http.post(url).json(payload), label)
            .await
    }

    /// 获取当前登录用户信息（`GET /api/v2/account/mine`）。
    pub async fn get_mine(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/account/mine";
        let url = self.community_url("v2", "account/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        self.send_for_value(builder, label).await
    }

    /// 获取当前登录用户的强类型账号资料（`GET /api/v2/account/mine`）。
    pub async fn get_account_profile(&self) -> Result<CommunityAccountProfile, CommunityError> {
        let label = "GET api/v2/account/mine";
        let url = self.community_url("v2", "account/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        let resp = self.send_json_request(builder, label).await?;
        decode_envelope_or_direct(resp, label).await
    }

    /// 显式使用指定 `refresh_token` 刷新会话，并按 CAS 更新本地状态。
    pub async fn refresh_tokens(
        &self,
        refresh_token: &str,
    ) -> Result<AccountSessionTokens, CommunityError> {
        let next = self.post_refresh_token(refresh_token).await?;
        if self.auth.current().await.is_some() {
            self.auth
                .compare_and_swap(refresh_token, next.clone())
                .await?;
        } else {
            self.auth.persist_session(next.clone(), None).await?;
        }
        Ok(next)
    }

    pub(super) async fn post_refresh_token(
        &self,
        refresh_token: &str,
    ) -> Result<AccountSessionTokens, CommunityError> {
        let label = "POST api/v2/account/refresh";
        let url = self.community_url("v2", "account/refresh");
        let body = AccountRefreshRequest {
            refresh_token: refresh_token.to_owned(),
        };
        let resp = self
            .send_json_request(self.api_http.post(url).json(&body), label)
            .await?;
        let env: ApiEnvelopeResponse<WireSessionTokens> = decode_json(resp, label).await?;
        let raw_tokens = unwrap_envelope(env, label)?;
        raw_tokens.into_session_tokens(Some(refresh_token), label)
    }

    /// 退出登录：无论远端注销或令牌状态如何，均必定清空内存令牌并删除 `CredentialStore` 持久化凭据。
    pub async fn logout(&self) -> Result<Value, CommunityError> {
        let label = "POST api/v2/account/logout";
        let url = self.community_url("v2", "account/logout");
        let remote_res = match self.auth.current().await {
            Some(tokens) => match reqwest::header::HeaderValue::from_str(&tokens.access_token) {
                Ok(mut token_header) => {
                    token_header.set_sensitive(true);
                    let builder = self
                        .api_http
                        .request(Method::POST, url)
                        .bearer_auth(&tokens.access_token)
                        .header("token", token_header);
                    self.send_for_value(builder, label).await
                }
                Err(_) => Err(CommunityError::InvalidAuthInput {
                    field: "token",
                    reason: "会话令牌包含非法 HTTP 请求头字符".to_owned(),
                }),
            },
            None => Ok(Value::Null),
        };
        let delete_res = self.auth.clear_and_delete().await;
        delete_res?;
        remote_res
    }

    /// 找回或重置账号密码（`PATCH /api/v2/account/forgotpass`）。
    pub async fn forgot_password(
        &self,
        req: &ForgotPasswordRequest,
    ) -> Result<Value, CommunityError> {
        let label = "PATCH api/v2/account/forgotpass";
        let url = self.community_url("v2", "account/forgotpass");
        self.send_for_value(self.api_http.patch(url).json(req), label)
            .await
    }

    /// 绑定手机号（`POST /api/v2/account/bindPhone`）。
    pub async fn bind_phone(&self, req: &BindPhoneRequest) -> Result<Value, CommunityError> {
        let label = "POST api/v2/account/bindPhone";
        let url = self.community_url("v2", "account/bindPhone");
        let builder = self.auth_request(Method::POST, url).await?.json(req);
        self.send_for_value(builder, label).await
    }

    /// 注销当前账号并删除本地持久化凭据（`DELETE /api/v2/account`）。
    pub async fn delete_account(&self) -> Result<Value, CommunityError> {
        let label = "DELETE api/v2/account";
        let url = self.community_url("v2", "account");
        let builder = self.auth_request(Method::DELETE, url).await?;
        let result = self.send_for_value(builder, label).await;
        if result.is_ok() {
            self.auth.clear_and_delete().await?;
        }
        result
    }
}

/// 兼容线上 `cdn-service` 返回的 `{ token, refreshToken, accessTokenExpiresIn, username, nickname, profilepic, userUuid, email }`
/// 与内部契约 `{ accessToken, refreshToken, expiresAtUnixSec }` 的登录/刷新载荷解码器。
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireSessionTokens {
    #[serde(default, alias = "token", alias = "access_token")]
    access_token: Option<String>,
    #[serde(default, alias = "refresh_token")]
    refresh_token: Option<String>,
    #[serde(default, alias = "expires_at_unix_sec")]
    expires_at_unix_sec: Option<Value>,
    #[serde(
        default,
        alias = "access_token_expires_in",
        alias = "expiresIn",
        alias = "expires_in"
    )]
    access_token_expires_in: Option<Value>,
    #[serde(default, alias = "user_name", alias = "userName")]
    username: Option<String>,
    #[serde(default, alias = "nick_name", alias = "nickName")]
    nickname: Option<String>,
    #[serde(
        default,
        alias = "profilepic",
        alias = "profile_pic",
        alias = "avatar",
        alias = "avatarUrl",
        alias = "headImg"
    )]
    profile_pic: Option<String>,
    #[serde(default, alias = "useruuid", alias = "user_uuid", alias = "uuid")]
    user_uuid: Option<String>,
    #[serde(default, alias = "mail")]
    email: Option<String>,
    #[serde(default)]
    user: Option<Value>,
}

fn extract_trimmed_nested_field(user: Option<&Value>, keys: &[&str]) -> Option<String> {
    let obj = user?;
    for key in keys {
        if let Some(val) = obj.get(*key) {
            if let Some(s) = val.as_str() {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_owned());
                }
            } else if let Some(n) = val.as_u64() {
                return Some(n.to_string());
            } else if let Some(n) = val.as_i64() {
                return Some(n.to_string());
            }
        }
    }
    None
}

fn parse_flexible_u64(val: &Value) -> Option<u64> {
    if let Some(n) = val.as_u64() {
        return Some(n);
    }
    if let Some(s) = val.as_str() {
        return s.trim().parse::<u64>().ok();
    }
    None
}

impl WireSessionTokens {
    fn into_session_tokens(
        self,
        fallback_refresh_token: Option<&str>,
        endpoint: &str,
    ) -> Result<AccountSessionTokens, CommunityError> {
        self.into_login_response(fallback_refresh_token, endpoint)
            .map(|r| r.tokens)
    }

    fn into_login_response(
        self,
        fallback_refresh_token: Option<&str>,
        endpoint: &str,
    ) -> Result<AccountLoginResponse, CommunityError> {
        let access_token = self
            .access_token
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: "响应缺少非空 token / accessToken 字段".to_owned(),
            })?;
        let refresh_token = self
            .refresh_token
            .filter(|s| !s.trim().is_empty())
            .or_else(|| fallback_refresh_token.map(str::to_owned))
            .ok_or_else(|| CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: "响应缺少非空 refreshToken 字段".to_owned(),
            })?;

        let expires_at_unix_sec = if let Some(abs) = self
            .expires_at_unix_sec
            .as_ref()
            .and_then(parse_flexible_u64)
        {
            abs
        } else if let Some(ttl) = self
            .access_token_expires_in
            .as_ref()
            .and_then(parse_flexible_u64)
        {
            current_unix_sec().saturating_add(ttl)
        } else {
            current_unix_sec().saturating_add(DEFAULT_TOKEN_TTL_SECS)
        };

        let user_ref = self.user.as_ref();
        let nickname = self
            .nickname
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                extract_trimmed_nested_field(user_ref, &["nickname", "nickName", "nick_name"])
            });
        let username = self
            .username
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                extract_trimmed_nested_field(user_ref, &["username", "userName", "user_name"])
            });
        let profile_pic = self
            .profile_pic
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                extract_trimmed_nested_field(
                    user_ref,
                    &[
                        "profilepic",
                        "profilePic",
                        "profile_pic",
                        "avatar",
                        "avatarUrl",
                        "headImg",
                    ],
                )
            });
        let user_uuid = self
            .user_uuid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                extract_trimmed_nested_field(
                    user_ref,
                    &["userUuid", "useruuid", "user_uuid", "uuid", "id"],
                )
            });
        let email = self
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| extract_trimmed_nested_field(user_ref, &["email", "mail"]));

        Ok(AccountLoginResponse {
            tokens: AccountSessionTokens {
                access_token,
                refresh_token,
                expires_at_unix_sec,
            },
            username,
            nickname,
            profile_pic,
            user_uuid,
            email,
        })
    }
}
