//! 面向 `cdn-service.moondroplab.tech`（社区 PEQ / 账号 / 产品 / OTA 目录）与静态 CDN
//! （`cdn.moondroplab.tech` / `kaigai.cdn.moondroplab.tech`）的 API-First 异步 HTTP 客户端。
//!
//! 对齐 `api/moondrop-community/openapi.json`：
//! - 统一使用 `{host}api/{version}/{path}` URL 构造；
//! - 禁止无超时默认客户端，强制配置连接超时、请求超时与明确 `User-Agent`；
//! - 内置 `AuthSessionManager`，支持过期前 5 分钟自动刷新与并发 CAS 防护；
//! - 所有 HTTP 状态码（401/403/404/429/5xx）、超时与解码错误均结构化透传。

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
use reqwest::{Method, RequestBuilder, Response, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::auth::{
    AccountEmailRegisterRequest, AccountLoginRequest, AccountLoginResponse, AccountRefreshRequest,
    AccountSessionTokens, AuthSessionManager, BindPhoneRequest, DEFAULT_TOKEN_TTL_SECS,
    ForgotPasswordRequest, WireLoginPayload, is_mainland_cn_phone, validate_email_for_code,
};
use crate::credentials::{CredentialStore, mask_account_hint};
use crate::error::CommunityError;
use crate::models::{
    ApiEnvelopeResponse, CommunityAccountProfile, CommunityComment, CommunityCommentCreateRequest,
    CommunityFileType, CommunityPeqBand, CommunityPeqConfig, CommunityTagItem,
    FrequencyResponseCurve, OtaCatalogFilterReport, OtaReleaseEntry, PeqConfigPageResponse,
    PeqListQuery, ProductCatalogEntry, ReferenceCurveCatalogItem, SpeakerTargetCurveId,
    filter_mm3a_ota_releases, parse_peq_file_json,
};
use crate::region::{CommunityRegion, build_api_url, resolve_cdn_url};
use crate::sanitizer::{SanitizedPeq, sanitize_community_peq_for_mm3a};

/// 默认建连超时（10 秒）。
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// 默认单次请求总超时（20 秒）。
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);
/// 默认 `User-Agent` 标识。
pub const DEFAULT_USER_AGENT: &str = concat!("mm3a-studio/", env!("CARGO_PKG_VERSION"));
/// HTTP 非 JSON 报错响应体摘录最大字符数。
const MAX_ERROR_BODY_PREVIEW_CHARS: usize = 240;
/// 单个社区 PEQ `.txt` 配置文件下载字节上限（256 KiB，防止异常响应耗尽内存）。
const MAX_PEQ_FILE_BYTES: usize = 256 * 1024;
/// 单个社区头像图片下载字节上限（512 KiB，防内存耗尽与超大资源注入）。
const MAX_AVATAR_BYTES: usize = 512 * 1024;
/// 单个频响 TSV 文本下载字节上限（2 MiB）。
const MAX_FR_TSV_BYTES: usize = 2 * 1024 * 1024;
/// 允许直接下载静态 PEQ 文件的官方 CDN 域名白名单（防 SSRF）。
const ALLOWED_OFFICIAL_CDN_HOSTS: [&str; 2] =
    ["cdn.moondroplab.tech", "kaigai.cdn.moondroplab.tech"];
/// 允许代理下载头像与频响静态资源的官方域名白名单（强制 HTTPS 默认端口 443，防 SSRF）。
const ALLOWED_OFFICIAL_MEDIA_HOSTS: [&str; 3] = [
    "cdn.moondroplab.tech",
    "kaigai.cdn.moondroplab.tech",
    "cdn-service.moondroplab.tech",
];
/// HTTP 重定向允许的最大跳数（配合逐跳白名单校验防 Blind SSRF 与重定向死循环）。
const MAX_REDIRECT_HOPS: usize = 5;
/// 社区接口信封表示业务成功的状态码集合（`0` 与 `200`）。
const API_SUCCESS_CODES: [i64; 2] = [0, 200];

/// `CommunityClient` 初始化配置。
#[derive(Clone)]
pub struct CommunityClientConfig {
    pub region: CommunityRegion,
    pub community_api_base: Option<String>,
    pub catalog_api_base: Option<String>,
    pub cdn_base: Option<String>,
    pub connect_timeout: Duration,
    pub timeout: Duration,
    pub user_agent: String,
    pub credential_store: Option<Arc<dyn CredentialStore>>,
}

impl std::fmt::Debug for CommunityClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommunityClientConfig")
            .field("region", &self.region)
            .field("community_api_base", &self.community_api_base)
            .field("catalog_api_base", &self.catalog_api_base)
            .field("cdn_base", &self.cdn_base)
            .field("connect_timeout", &self.connect_timeout)
            .field("timeout", &self.timeout)
            .field("user_agent", &self.user_agent)
            .field("has_credential_store", &self.credential_store.is_some())
            .finish()
    }
}

impl Default for CommunityClientConfig {
    fn default() -> Self {
        Self::for_region(CommunityRegion::Cn)
    }
}

impl CommunityClientConfig {
    pub fn for_region(region: CommunityRegion) -> Self {
        Self {
            region,
            community_api_base: None,
            catalog_api_base: None,
            cdn_base: None,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            timeout: DEFAULT_TIMEOUT,
            user_agent: DEFAULT_USER_AGENT.to_owned(),
            credential_store: None,
        }
    }
}

/// 面向 MOONDROP CDN 目录与 `MitsukiAI` 社区接口的 API-First HTTP 客户端。
#[derive(Debug, Clone)]
pub struct CommunityClient {
    /// 账号与社区 JSON API 客户端（禁用重定向，杜绝自定义 `token` 头跨主机泄露）。
    api_http: reqwest::Client,
    /// 静态 CDN / 头像 / 频响 TSV 下载客户端（无鉴权，保留逐跳 SSRF 白名单重定向校验）。
    media_http: reqwest::Client,
    region: CommunityRegion,
    catalog_service_base: String,
    mitsukiai_base: String,
    cdn_base: String,
    auth: Arc<AuthSessionManager>,
}

impl CommunityClient {
    /// 使用默认中国区配置构建客户端（含 10s 连接超时 / 20s 请求超时 / `User-Agent`）。
    pub fn new() -> Result<Self, CommunityError> {
        Self::with_config(CommunityClientConfig::default())
    }

    /// 按指定区域构建客户端。
    pub fn with_region(region: CommunityRegion) -> Result<Self, CommunityError> {
        Self::with_config(CommunityClientConfig::for_region(region))
    }

    /// 便捷覆写目录服务与社区 API 基址（常用于本地 HTTP stub 测试或私有镜像）。
    pub fn with_base_urls(
        cdn_service_base: impl Into<String>,
        mitsukiai_base: impl Into<String>,
    ) -> Result<Self, CommunityError> {
        let cfg = CommunityClientConfig {
            catalog_api_base: Some(cdn_service_base.into()),
            community_api_base: Some(mitsukiai_base.into()),
            ..CommunityClientConfig::default()
        };
        Self::with_config(cfg)
    }

    /// 使用完整配置构建客户端。
    pub fn with_config(config: CommunityClientConfig) -> Result<Self, CommunityError> {
        let region = config.region;
        let catalog_service_base = config
            .catalog_api_base
            .unwrap_or_else(|| region.catalog_api_base().to_owned());
        let mitsukiai_base = config
            .community_api_base
            .unwrap_or_else(|| region.community_api_base().to_owned());
        let cdn_base = config
            .cdn_base
            .unwrap_or_else(|| region.cdn_base().to_owned());

        validate_client_base_url("catalog_api_base", &catalog_service_base)?;
        validate_client_base_url("community_api_base", &mitsukiai_base)?;
        validate_client_base_url("cdn_base", &cdn_base)?;

        let api_http = configure_platform_tls(
            reqwest::Client::builder()
                .connect_timeout(config.connect_timeout)
                .timeout(config.timeout)
                .user_agent(&config.user_agent)
                .redirect(reqwest::redirect::Policy::none()),
        )?
        .build()
        .map_err(|err| CommunityError::ClientBuild {
            message: err.to_string(),
        })?;

        let redirect_policy = build_ssrf_safe_redirect_policy(&[
            cdn_base.as_str(),
            mitsukiai_base.as_str(),
            catalog_service_base.as_str(),
        ]);

        let media_http = configure_platform_tls(
            reqwest::Client::builder()
                .connect_timeout(config.connect_timeout)
                .timeout(config.timeout)
                .user_agent(&config.user_agent)
                .redirect(redirect_policy),
        )?
        .build()
        .map_err(|err| CommunityError::ClientBuild {
            message: err.to_string(),
        })?;

        let auth = if let Some(store) = config.credential_store {
            Arc::new(AuthSessionManager::with_credential_store(region, store))
        } else {
            Arc::new(AuthSessionManager::new_for_region(region, None))
        };

        Ok(Self {
            api_http,
            media_http,
            region,
            catalog_service_base,
            mitsukiai_base,
            cdn_base,
            auth,
        })
    }

    /// 替换客户端绑定的持久化安全凭据存储（建议在初始化时链式调用）。
    #[must_use]
    pub fn with_credential_store(mut self, store: Arc<dyn CredentialStore>) -> Self {
        self.auth = Arc::new(AuthSessionManager::with_credential_store(
            self.region,
            store,
        ));
        self
    }

    /// 启动时从绑定的 `CredentialStore` 恢复当前区域会话令牌。
    pub async fn restore_session(&self) -> Result<Option<AccountSessionTokens>, CommunityError> {
        self.auth.restore_from_store().await
    }

    /// 返回当前客户端绑定的区域。
    pub const fn region(&self) -> CommunityRegion {
        self.region
    }

    /// 返回当前区域对应的静态 CDN 基址。
    pub fn cdn_base(&self) -> &str {
        &self.cdn_base
    }

    /// 返回当前区域对应的静态 CDN 基址（`cdn_base` 语义别名）。
    pub fn cdn_static_base(&self) -> &str {
        &self.cdn_base
    }

    /// 返回关联的并发安全会话管理器。
    pub fn auth_manager(&self) -> Arc<AuthSessionManager> {
        Arc::clone(&self.auth)
    }

    /// 设置当前会话令牌（供桌面/移动端从系统安全凭据库恢复）。
    pub async fn set_session(&self, tokens: AccountSessionTokens) {
        self.auth.set_session(tokens).await;
    }

    /// 清除本地会话令牌。
    pub async fn clear_session(&self) {
        self.auth.clear().await;
    }

    /// 返回可用的 `access_token`；距过期不足 5 分钟时自动经 `/api/v2/account/refresh` 刷新。
    pub async fn ensure_valid_access_token(
        &self,
        now_unix_sec: u64,
    ) -> Result<String, CommunityError> {
        self.auth
            .ensure_valid_access_token(now_unix_sec, |refresh_token| async move {
                self.post_refresh_token(&refresh_token).await
            })
            .await
    }

    // ---- URL 构造辅助（严格遵循 {host}api/{version}/{path}）----

    pub fn community_url(&self, version: &str, path: &str) -> String {
        build_api_url(&self.mitsukiai_base, version, path)
    }

    pub fn catalog_url(&self, version: &str, path: &str) -> String {
        build_api_url(&self.catalog_service_base, version, path)
    }

    pub fn products_all_url(&self) -> String {
        self.catalog_url("v1", "products/all")
    }

    pub fn mm3a_product_url(&self) -> String {
        self.catalog_url("v1", &format!("products/{MM3A_PRODUCT_UUID}"))
    }

    pub fn ota_configs_all_url(&self) -> String {
        self.catalog_url("v1", "ota-configs/all")
    }

    pub fn prompt_tone_otas_all_url(&self) -> String {
        self.catalog_url("v1", "prompt-tone-otas/all")
    }

    pub fn community_configs_all_url(&self) -> String {
        self.community_url("v2", "peq-configs/all")
    }

    pub fn community_config_detail_url(&self, id: &str) -> String {
        self.community_url("v2", &format!("peq-configs/{id}"))
    }

    pub fn community_tags_url(&self) -> String {
        self.community_url("v2", "peq-config-tags/list")
    }

    // ---- 认证与账号（cdn-service）----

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
            .persist_session_with_profile(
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

    async fn post_refresh_token(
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

    /// 退出登录、清空内存令牌并同步删除 `CredentialStore` 中的持久化凭据（`POST /api/v2/account/logout`）。
    pub async fn logout(&self) -> Result<Value, CommunityError> {
        let label = "POST api/v2/account/logout";
        let url = self.community_url("v2", "account/logout");
        let builder = self.auth_request(Method::POST, url).await?;
        let result = self.send_for_value(builder, label).await;
        let delete_result = self.auth.clear_and_delete().await;
        match result {
            Ok(val) => {
                delete_result?;
                Ok(val)
            }
            Err(err) => Err(err),
        }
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

    // ---- 社区 PEQ 与互动（api/v2/）----

    /// 分页浏览或搜索社区 PEQ 配置（`GET /api/v2/peq-configs/all`）。
    ///
    /// 严格按线上契约发送 `pageIndex`、`pageSize`、驼峰 `productUuid`、`title`、`tagUuid`、
    /// `orderType`、`isDesc` 与 `type`，
    /// 并同时兼容信封格式 `{"code":0,"desc":"success","data":{"list":[...],"total":...}}`
    /// 与直接 `{"list":[...],"total":...}` 响应。
    pub async fn list_peq_configs(
        &self,
        query: &PeqListQuery,
    ) -> Result<PeqConfigPageResponse, CommunityError> {
        let label = "GET api/v2/peq-configs/all";
        let mut params = Vec::new();
        if let Some(page) = query.page {
            params.push(("pageIndex", page.to_string()));
        }
        if let Some(page_size) = query.page_size {
            params.push(("pageSize", page_size.to_string()));
        }
        if let Some(product_uuid) = query.resolved_product_uuid() {
            params.push(("productUuid", product_uuid));
        }
        if let Some(keyword) = query
            .keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            params.push(("title", keyword.to_owned()));
        }
        if let Some(tag_uuid) = query
            .tag_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            params.push(("tagUuid", tag_uuid.to_owned()));
        }
        if let Some(order_type) = query.order_type {
            params.push(("orderType", order_type.as_query_str().to_owned()));
            let desc = query.is_desc.unwrap_or(true);
            params.push(("isDesc", if desc { "true" } else { "false" }.to_owned()));
        } else if let Some(desc) = query.is_desc {
            params.push(("isDesc", if desc { "true" } else { "false" }.to_owned()));
        }
        if let Some(config_type) = query.config_type {
            params.push(("type", config_type.as_query_str().to_owned()));
        }
        let url = append_query_params(&self.community_configs_all_url(), &params);
        let resp = self
            .send_json_request(self.api_http.get(url), label)
            .await?;
        decode_peq_page_response(resp, label).await
    }

    /// 从静态 CDN 安全下载并解析社区 PEQ 配置文件（如 `peq-config-file/<id>.txt`）。
    ///
    /// 安全门禁：
    /// - 拒绝空路径、控制字符、查询串/片段、反斜杠、`..` 路径穿越与百分号编码绕过；
    /// - 若传入完整 URL，仅放行官方 CDN 域名（`cdn.moondroplab.tech` / `kaigai.cdn.moondroplab.tech`）
    ///   或与当前客户端 `cdn_base` 严格同源的地址（防 SSRF）；
    /// - 限制单文件大小上限 256 KiB。
    pub async fn fetch_peq_file(
        &self,
        file_path: &str,
    ) -> Result<Vec<CommunityPeqBand>, CommunityError> {
        let label = "GET cdn/peq-config-file";
        let url = validate_and_resolve_cdn_file_url(&self.cdn_base, file_path)?;
        let resp = self
            .send_json_request(self.media_http.get(url), label)
            .await?;
        let allowed_bases = [
            self.cdn_base.as_str(),
            self.mitsukiai_base.as_str(),
            self.catalog_service_base.as_str(),
        ];
        // 防御重定向绕过：二次校验最终落地 URL 主机、协议与端口仍在白名单内。
        validate_media_url_host(resp.url(), &allowed_bases, "file")?;
        let bytes = read_bounded_response_bytes(resp, MAX_PEQ_FILE_BYTES, "peq_file").await?;
        let text = std::str::from_utf8(&bytes).map_err(|err| CommunityError::Decode {
            endpoint: label.to_owned(),
            message: format!("PEQ 配置文件非合法 UTF-8 文本：{err}"),
        })?;
        parse_peq_file_json(text)
    }

    /// 获取单条社区 PEQ 详情（`GET /api/v2/peq-configs/{id}`），兼容信封与直出格式。
    pub async fn get_peq_config(&self, id: &str) -> Result<CommunityPeqConfig, CommunityError> {
        let id = validate_path_segment("id", id)?;
        let label = "GET api/v2/peq-configs/{id}";
        let resp = self
            .send_json_request(
                self.api_http.get(self.community_config_detail_url(id)),
                label,
            )
            .await?;
        decode_envelope_or_direct(resp, label).await
    }

    /// 一键拉取社区 PEQ 详情（若未内联 `bands` 且存在 `file` 则自动下载静态 CDN 文件）
    /// 并立即经 [`sanitize_community_peq_for_mm3a`] 执行勘误 E-07 安全钳位转换。
    pub async fn fetch_and_sanitize_peq_config(
        &self,
        id: &str,
    ) -> Result<(CommunityPeqConfig, SanitizedPeq), CommunityError> {
        let mut config = self.get_peq_config(id).await?;
        if config.bands.is_empty()
            && let Some(file_path) = config.file.clone()
        {
            config.bands = self.fetch_peq_file(&file_path).await?;
        }
        let sanitized = sanitize_community_peq_for_mm3a(&config)?;
        Ok((config, sanitized))
    }

    /// 获取当前用户上传的 PEQ 列表（`GET /api/v2/peq-configs/mine`）。
    pub async fn list_my_peq_configs(&self) -> Result<PeqConfigPageResponse, CommunityError> {
        let label = "GET api/v2/peq-configs/mine";
        let url = self.community_url("v2", "peq-configs/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        let resp = self.send_json_request(builder, label).await?;
        decode_peq_page_response(resp, label).await
    }

    /// 上传并发布新社区 PEQ 配置（`POST /api/v2/peq-configs`）。
    pub async fn create_peq_config(
        &self,
        config: &CommunityPeqConfig,
    ) -> Result<Value, CommunityError> {
        let label = "POST api/v2/peq-configs";
        let url = self.community_url("v2", "peq-configs");
        let builder = self.auth_request(Method::POST, url).await?.json(config);
        self.send_for_value(builder, label).await
    }

    /// 删除我发布的社区 PEQ 配置（`DELETE /api/v2/peq-configs/{id}`）。
    pub async fn delete_peq_config(&self, id: &str) -> Result<Value, CommunityError> {
        let id = validate_path_segment("id", id)?;
        let label = "DELETE api/v2/peq-configs/{id}";
        let url = self.community_config_detail_url(id);
        let builder = self.auth_request(Method::DELETE, url).await?;
        self.send_for_value(builder, label).await
    }

    /// 为社区 PEQ 点赞（`PATCH /api/v2/peq-configs/{id}/addLike`）。
    pub async fn add_peq_like(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "addLike", true).await
    }

    /// 取消社区 PEQ 点赞（`PATCH /api/v2/peq-configs/{id}/cancelLike`）。
    pub async fn cancel_peq_like(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "cancelLike", true).await
    }

    /// 收藏社区 PEQ（`PATCH /api/v2/peq-configs/{id}/addFavorite`）。
    pub async fn add_peq_favorite(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "addFavorite", true).await
    }

    /// 取消收藏社区 PEQ（`PATCH /api/v2/peq-configs/{id}/cancelFavorite`）。
    pub async fn cancel_peq_favorite(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "cancelFavorite", true).await
    }

    /// 递增社区 PEQ 下载/应用次数（`PATCH /api/v2/peq-configs/{id}/addDownloadCount`）。
    pub async fn add_peq_download_count(&self, id: &str) -> Result<Value, CommunityError> {
        self.patch_peq_action(id, "addDownloadCount", false).await
    }

    async fn patch_peq_action(
        &self,
        id: &str,
        action: &str,
        auth_required: bool,
    ) -> Result<Value, CommunityError> {
        let id = validate_path_segment("id", id)?;
        let label = format!("PATCH api/v2/peq-configs/{{id}}/{action}");
        let url = self.community_url("v2", &format!("peq-configs/{id}/{action}"));
        let builder = if auth_required {
            self.auth_request(Method::PATCH, url).await?
        } else {
            self.api_http.patch(url)
        };
        self.send_for_value(builder, &label).await
    }

    /// 获取当前用户收藏的社区 PEQ 列表（`GET /api/v2/peq-config-favorites/list`）。
    pub async fn list_peq_favorites(&self) -> Result<PeqConfigPageResponse, CommunityError> {
        let label = "GET api/v2/peq-config-favorites/list";
        let url = self.community_url("v2", "peq-config-favorites/list");
        let builder = self.auth_request(Method::GET, url).await?;
        let resp = self.send_json_request(builder, label).await?;
        decode_peq_page_response(resp, label).await
    }

    /// 获取调音评论列表（`GET /api/v2/peq-config-comments/all?peqConfigUuid=...`）。
    ///
    /// 已登录时自动附带可选鉴权头（与官方 Web 客户端一致），未登录时匿名请求。
    pub async fn list_peq_comments(&self, peq_config_uuid: &str) -> Result<Value, CommunityError> {
        let label = "GET api/v2/peq-config-comments/all";
        let base_url = self.community_url("v2", "peq-config-comments/all");
        let url = append_query_params(&base_url, &[("peqConfigUuid", peq_config_uuid.to_owned())]);
        let builder = self.optional_auth_request(Method::GET, url).await;
        self.send_for_value(builder, label).await
    }

    /// 获取强类型调音评论列表（`GET /api/v2/peq-config-comments/all?peqConfigUuid=...`）。
    ///
    /// 兼容直接数组、`{ code, data: [...] }` 及 `{ code, data: { list | rows | records: [...] } }` 分页信封；
    /// 已登录时自动附带可选鉴权头，未登录时匿名请求。
    pub async fn list_peq_comments_typed(
        &self,
        peq_config_uuid: &str,
    ) -> Result<Vec<CommunityComment>, CommunityError> {
        let trimmed_id = peq_config_uuid.trim();
        if trimmed_id.is_empty() {
            return Err(CommunityError::InvalidPathSegment {
                param: "peqConfigUuid",
                reason: "不能为空".to_owned(),
            });
        }
        let label = "GET api/v2/peq-config-comments/all";
        let base_url = self.community_url("v2", "peq-config-comments/all");
        let url = append_query_params(&base_url, &[("peqConfigUuid", trimmed_id.to_owned())]);
        let builder = self.optional_auth_request(Method::GET, url).await;
        let resp = self.send_json_request(builder, label).await?;
        let mut comments: Vec<CommunityComment> =
            decode_envelope_or_direct_list(resp, label).await?;
        for comment in &mut comments {
            if comment.config_id.is_empty() {
                trimmed_id.clone_into(&mut comment.config_id);
            }
        }
        Ok(comments)
    }

    /// 发表调音评论（`POST /api/v2/peq-config-comments`）。
    pub async fn create_peq_comment(
        &self,
        req: &CommunityCommentCreateRequest,
    ) -> Result<Value, CommunityError> {
        let label = "POST api/v2/peq-config-comments";
        let url = self.community_url("v2", "peq-config-comments");
        let builder = self.auth_request(Method::POST, url).await?.json(req);
        self.send_for_value(builder, label).await
    }

    /// 发表调音评论并校验业务状态码信封（`POST /api/v2/peq-config-comments`）。
    ///
    /// 若服务端返回完整或部分评论对象则解析为 `Some(CommunityComment)`；若仅返回空确认 `{ code: 0, data: {} }` 则返回 `Ok(None)`。
    pub async fn create_peq_comment_typed(
        &self,
        req: &CommunityCommentCreateRequest,
    ) -> Result<Option<CommunityComment>, CommunityError> {
        let label = "POST api/v2/peq-config-comments";
        let url = self.community_url("v2", "peq-config-comments");
        let builder = self.auth_request(Method::POST, url).await?.json(req);
        let val = self.send_for_value(builder, label).await?;
        let payload = extract_envelope_payload_allow_null(val, label)?;
        if payload.is_null() {
            return Ok(None);
        }
        if let Some(obj) = payload.as_object()
            && obj.is_empty()
        {
            return Ok(None);
        }
        let comment: CommunityComment =
            serde_json::from_value(payload).map_err(|err| CommunityError::Decode {
                endpoint: label.to_owned(),
                message: err.to_string(),
            })?;
        if comment.id.is_empty() && comment.content.is_empty() && comment.author_name.is_empty() {
            return Ok(None);
        }
        Ok(Some(comment))
    }

    /// 获取 PEQ 标签列表（`GET /api/v2/peq-config-tags/list`）。
    pub async fn list_peq_tags(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/peq-config-tags/list";
        self.send_for_value(self.api_http.get(self.community_tags_url()), label)
            .await
    }

    /// 获取强类型社区 PEQ 标签列表（`GET /api/v2/peq-config-tags/list`）。
    pub async fn list_peq_tag_items(&self) -> Result<Vec<CommunityTagItem>, CommunityError> {
        let label = "GET api/v2/peq-config-tags/list";
        let resp = self
            .send_json_request(self.api_http.get(self.community_tags_url()), label)
            .await?;
        decode_envelope_or_direct_list(resp, label).await
    }

    /// 获取 PEQ 标签分类列表（`GET /api/v2/peq-config-tags/typelist`）。
    pub async fn list_peq_tag_types(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/peq-config-tags/typelist";
        let url = self.community_url("v2", "peq-config-tags/typelist");
        self.send_for_value(self.api_http.get(url), label).await
    }

    /// 获取适用设备型号列表（`GET /api/v2/headphone-models/list`）。
    pub async fn list_device_models(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/headphone-models/list";
        let url = self.community_url("v2", "headphone-models/list");
        self.send_for_value(self.api_http.get(url), label).await
    }

    /// 构造文件上传端点 URL（`POST /api/v2/file/{type}`）。
    pub fn file_upload_url(&self, file_type: CommunityFileType) -> String {
        self.community_url("v2", &format!("file/{}", file_type.as_path_segment()))
    }

    // ---- 参考频响曲线 ----

    /// 获取官方与社区参考/目标频响曲线列表（`GET /api/v2/refresponse/list`）。
    pub async fn list_reference_responses(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/refresponse/list";
        let url = self.community_url("v2", "refresponse/list");
        self.send_for_value(self.api_http.get(url), label).await
    }

    /// 获取强类型参考频响曲线目录（`GET /api/v2/refresponse/list`）。
    pub async fn list_reference_curve_items(
        &self,
    ) -> Result<Vec<ReferenceCurveCatalogItem>, CommunityError> {
        let label = "GET api/v2/refresponse/list";
        let url = self.community_url("v2", "refresponse/list");
        let resp = self
            .send_json_request(self.api_http.get(url), label)
            .await?;
        decode_envelope_or_direct_list(resp, label).await
    }

    /// 经 SSRF 白名单、512 KiB 体积上限与图片魔数检测代理拉取社区头像，并编码为 `data:<mime>;base64,...`。
    ///
    /// 仅识别 PNG / JPEG / WebP / GIF 二进制魔数，坚决拒绝 HTML / SVG 等可能携带脚本的内容。
    pub async fn fetch_avatar_data_url(&self, path_or_url: &str) -> Result<String, CommunityError> {
        let label = "GET cdn/avatar";
        let allowed_bases = [
            self.cdn_base.as_str(),
            self.mitsukiai_base.as_str(),
            self.catalog_service_base.as_str(),
        ];
        let target_url =
            validate_and_resolve_media_url(&self.cdn_base, &allowed_bases, path_or_url, "avatar")?;
        let resp = self
            .send_json_request(self.media_http.get(target_url), label)
            .await?;
        // 重定向防绕过：二次校验最终落地 URL 主机与协议仍在白名单内。
        validate_media_url_host(resp.url(), &allowed_bases, "avatar")?;
        let bytes = read_bounded_response_bytes(resp, MAX_AVATAR_BYTES, label).await?;
        let mime = detect_safe_image_mime(&bytes).ok_or_else(|| CommunityError::Decode {
            endpoint: label.to_owned(),
            message: "头像资源未通过 PNG/JPEG/WebP/GIF 图片魔数校验".to_owned(),
        })?;
        let encoded = encode_base64(&bytes);
        Ok(format!("data:{mime};base64,{encoded}"))
    }

    /// 获取我的参考曲线（`GET /api/v2/refresponse/mine`）。
    pub async fn list_my_reference_responses(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/refresponse/mine";
        let url = self.community_url("v2", "refresponse/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        self.send_for_value(builder, label).await
    }

    /// 获取全部频响库索引（`GET /api/v1/responselib/all`）。
    pub async fn list_response_library(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v1/responselib/all";
        let url = self.community_url("v1", "responselib/all");
        self.send_for_value(self.api_http.get(url), label).await
    }

    /// 获取我的测量频响列表（`GET /api/v2/freq-response/mine`）。
    pub async fn list_my_freq_responses(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/freq-response/mine";
        let url = self.community_url("v2", "freq-response/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        self.send_for_value(builder, label).await
    }

    /// 从 CDN 或完整 URL 拉取官方频响文本文件并安全解析为 [`FrequencyResponseCurve`]。
    pub async fn fetch_frequency_response_tsv(
        &self,
        url_or_path: &str,
        name: impl Into<String>,
        product_uuid: Option<String>,
    ) -> Result<FrequencyResponseCurve, CommunityError> {
        let label = "GET frequency-response-tsv";
        let allowed_bases = [
            self.cdn_base.as_str(),
            self.mitsukiai_base.as_str(),
            self.catalog_service_base.as_str(),
        ];
        let url =
            validate_and_resolve_media_url(&self.cdn_base, &allowed_bases, url_or_path, "file")?;
        let resp = self
            .send_json_request(self.media_http.get(url), label)
            .await?;
        validate_media_url_host(resp.url(), &allowed_bases, "file")?;
        let bytes = read_bounded_response_bytes(resp, MAX_FR_TSV_BYTES, label).await?;
        let text = std::str::from_utf8(&bytes).map_err(|err| CommunityError::Decode {
            endpoint: label.to_owned(),
            message: format!("频响曲线文件非合法 UTF-8 文本：{err}"),
        })?;
        FrequencyResponseCurve::parse_tsv(name, product_uuid, text)
    }

    /// 按官方 4 组音箱校准目标曲线标识（`hifi` / `monitor` / `movie` / `vocal`）拉取并解析 TSV 曲线。
    pub async fn fetch_official_target_curve(
        &self,
        curve_id: SpeakerTargetCurveId,
        base_path: &str,
    ) -> Result<FrequencyResponseCurve, CommunityError> {
        let meta = curve_id.meta();
        let relative = format!("{}/{}", base_path.trim_end_matches('/'), meta.file_name);
        self.fetch_frequency_response_tsv(&relative, meta.display_name_en, None)
            .await
    }

    // ---- 产品元数据与 OTA 资源发现（cdn-service）----

    /// 获取全部产品元数据目录（`GET /api/v1/products/all`）。
    pub async fn list_products(&self) -> Result<Vec<ProductCatalogEntry>, CommunityError> {
        let label = "GET api/v1/products/all";
        let resp = self
            .send_json_request(self.api_http.get(self.products_all_url()), label)
            .await?;
        decode_json(resp, label).await
    }

    /// 获取 MM3A 单品元数据详情（`GET /api/v1/products/{MM3A_PRODUCT_UUID}`）。
    pub async fn fetch_mm3a_product(&self) -> Result<ProductCatalogEntry, CommunityError> {
        let label = "GET api/v1/products/{mm3a_uuid}";
        let resp = self
            .send_json_request(self.api_http.get(self.mm3a_product_url()), label)
            .await?;
        decode_envelope_or_direct(resp, label).await
    }

    /// 拉取并强制执行勘误 E-10 过滤的 OTA 固件清单（`GET /api/v1/ota-configs/all`）。
    pub async fn fetch_mm3a_ota_releases(&self) -> Result<OtaCatalogFilterReport, CommunityError> {
        let label = "GET api/v1/ota-configs/all";
        let resp = self
            .send_json_request(self.api_http.get(self.ota_configs_all_url()), label)
            .await?;
        let entries: Vec<OtaReleaseEntry> = decode_json(resp, label).await?;
        Ok(filter_mm3a_ota_releases(entries))
    }

    /// 拉取提示音包清单（`GET /api/v1/prompt-tone-otas/all`）。
    pub async fn list_prompt_tone_otas(
        &self,
        product_uuid: Option<&str>,
        sku: Option<&str>,
        language: Option<&str>,
    ) -> Result<Value, CommunityError> {
        let label = "GET api/v1/prompt-tone-otas/all";
        let mut params = Vec::new();
        if let Some(uuid) = product_uuid {
            params.push(("productUuid", uuid.to_owned()));
        }
        if let Some(sku) = sku {
            params.push(("sku", sku.to_owned()));
        }
        let url = append_query_params(&self.prompt_tone_otas_all_url(), &params);
        let mut req = self.api_http.get(url);
        if let Some(lang) = language {
            req = req.header("language", lang);
        }
        self.send_for_value(req, label).await
    }

    // ---- 内部通用发送与错误映射 ----

    async fn auth_request(
        &self,
        method: Method,
        url: String,
    ) -> Result<RequestBuilder, CommunityError> {
        let now = current_unix_sec();
        let token = self.ensure_valid_access_token(now).await?;
        let mut token_header = reqwest::header::HeaderValue::from_str(&token).map_err(|_| {
            CommunityError::InvalidAuthInput {
                field: "token",
                reason: "会话令牌包含非法 HTTP 请求头字符".to_owned(),
            }
        })?;
        token_header.set_sensitive(true);
        // 官方 cdn-service 使用 `token` 请求头鉴权，同时携带标准 `Authorization: Bearer`。
        Ok(self
            .api_http
            .request(method, url)
            .bearer_auth(&token)
            .header("token", token_header))
    }

    /// 若当前已登录且存在有效会话令牌则附带鉴权头，否则静默回退匿名请求（供公开读取接口对齐官方 Web 客户端行为）。
    async fn optional_auth_request(&self, method: Method, url: String) -> RequestBuilder {
        let now = current_unix_sec();
        if let Ok(token) = self.ensure_valid_access_token(now).await
            && let Ok(mut token_header) = reqwest::header::HeaderValue::from_str(&token)
        {
            token_header.set_sensitive(true);
            self.api_http
                .request(method, url)
                .bearer_auth(&token)
                .header("token", token_header)
        } else {
            self.api_http.request(method, url)
        }
    }

    async fn send_for_value(
        &self,
        builder: RequestBuilder,
        endpoint: &str,
    ) -> Result<Value, CommunityError> {
        let resp = self.send_json_request(builder, endpoint).await?;
        decode_json(resp, endpoint).await
    }

    async fn send_json_request(
        &self,
        builder: RequestBuilder,
        endpoint: &str,
    ) -> Result<Response, CommunityError> {
        let resp = builder
            .send()
            .await
            .map_err(|err| map_reqwest_error(err, endpoint))?;

        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }

        let retry_after_secs = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());

        let body_text = resp.text().await.unwrap_or_default();
        let message = extract_error_message(&body_text, status);
        Err(map_status_error(
            status,
            endpoint,
            retry_after_secs,
            message,
        ))
    }
}

/// 验证并拒绝包含路径分隔符、百分号编码、首尾/内部空白、控制字符或遍历片段的动态路径参数。
fn validate_path_segment<'a>(
    param: &'static str,
    value: &'a str,
) -> Result<&'a str, CommunityError> {
    let trimmed = value.trim();
    if trimmed != value
        || trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.contains('%')
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(CommunityError::InvalidPathSegment {
            param,
            reason: "参数为空、含首尾空白或包含非法路径/编码字符".to_owned(),
        });
    }
    Ok(trimmed)
}

/// 按 RFC 3986 对查询参数键值进行百分号编码并拼接至 URL。
fn append_query_params(base_url: &str, params: &[(&str, String)]) -> String {
    if params.is_empty() {
        return base_url.to_owned();
    }
    let sep = if base_url.contains('?') { '&' } else { '?' };
    let encoded = params
        .iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                encode_query_component(k),
                encode_query_component(v)
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    format!("{base_url}{sep}{encoded}")
}

fn encode_query_component(input: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn current_unix_sec() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn map_reqwest_error(err: reqwest::Error, endpoint: &str) -> CommunityError {
    if err.is_timeout() {
        CommunityError::Timeout {
            endpoint: endpoint.to_owned(),
        }
    } else if err.is_decode() {
        CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message: err.without_url().to_string(),
        }
    } else if err.is_redirect() {
        let detail = if let Some(src) = std::error::Error::source(&err) {
            src.to_string()
        } else {
            err.without_url().to_string()
        };
        CommunityError::Transport {
            endpoint: endpoint.to_owned(),
            message: format!("重定向被安全策略拦截：{detail}"),
        }
    } else {
        CommunityError::Transport {
            endpoint: endpoint.to_owned(),
            message: err.without_url().to_string(),
        }
    }
}

fn map_status_error(
    status: StatusCode,
    endpoint: &str,
    retry_after_secs: Option<u64>,
    message: String,
) -> CommunityError {
    let ep = endpoint.to_owned();
    match status {
        StatusCode::UNAUTHORIZED => CommunityError::Unauthorized {
            endpoint: ep,
            message,
        },
        StatusCode::FORBIDDEN => CommunityError::Forbidden {
            endpoint: ep,
            message,
        },
        StatusCode::NOT_FOUND => CommunityError::NotFound {
            endpoint: ep,
            message,
        },
        StatusCode::TOO_MANY_REQUESTS => CommunityError::RateLimited {
            endpoint: ep,
            retry_after_secs,
            message,
        },
        s if s.is_server_error() => CommunityError::ServerError {
            endpoint: ep,
            status: s.as_u16(),
            message,
        },
        s => CommunityError::HttpStatus {
            endpoint: ep,
            status: s.as_u16(),
            message,
        },
    }
}

/// 校验并解析静态 CDN PEQ 文件路径，防御 SSRF 与路径穿越攻击。
fn validate_and_resolve_cdn_file_url(
    cdn_base: &str,
    file_path: &str,
) -> Result<String, CommunityError> {
    let trimmed = file_path.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed != file_path
        || trimmed.starts_with("//")
        || trimmed.contains('\\')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.contains("..")
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(CommunityError::InvalidPathSegment {
            param: "file",
            reason: "PEQ 文件路径包含非法字符、空白或路径穿越片段".to_owned(),
        });
    }

    if lower.starts_with("http://") || lower.starts_with("https://") {
        let parsed = Url::parse(trimmed).map_err(|_| CommunityError::InvalidPathSegment {
            param: "file",
            reason: "PEQ 文件 URL 格式非法".to_owned(),
        })?;
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(CommunityError::InvalidPathSegment {
                param: "file",
                reason: "PEQ 文件 URL 不允许携带内嵌凭据".to_owned(),
            });
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| CommunityError::InvalidPathSegment {
                param: "file",
                reason: "PEQ 文件 URL 缺少主机名".to_owned(),
            })?;
        let is_official_cdn = parsed.scheme() == "https"
            && (parsed.port().is_none() || parsed.port() == Some(443))
            && ALLOWED_OFFICIAL_CDN_HOSTS
                .iter()
                .any(|allowed| host.eq_ignore_ascii_case(allowed));
        let matches_configured_cdn = Url::parse(cdn_base).is_ok_and(|base| {
            let scheme_allowed =
                parsed.scheme() == "https" || (parsed.scheme() == "http" && is_loopback_host(host));
            scheme_allowed
                && base.scheme() == parsed.scheme()
                && base
                    .host_str()
                    .is_some_and(|bh| bh.eq_ignore_ascii_case(host))
                && base.port_or_known_default() == parsed.port_or_known_default()
        });
        if !is_official_cdn && !matches_configured_cdn {
            return Err(CommunityError::InvalidPathSegment {
                param: "file",
                reason: format!("拒绝非官方 CDN 主机 `{host}`（防 SSRF）"),
            });
        }
        return Ok(parsed.to_string());
    }

    let relative = trimmed.trim_start_matches('/');
    if relative.is_empty() {
        return Err(CommunityError::InvalidPathSegment {
            param: "file",
            reason: "PEQ 文件相对路径不能为空".to_owned(),
        });
    }
    for (idx, seg) in relative.split('/').enumerate() {
        if seg.is_empty() || seg == "." || seg == ".." || (idx == 0 && seg.contains(':')) {
            return Err(CommunityError::InvalidPathSegment {
                param: "file",
                reason: "PEQ 文件相对路径包含非法路径段或协议前缀".to_owned(),
            });
        }
    }
    Ok(resolve_cdn_url(cdn_base, relative))
}

/// 校验并解析静态媒体资源路径（头像 / 频响曲线），强制 SSRF 白名单与路径穿越拦截。
fn validate_and_resolve_media_url(
    cdn_base: &str,
    allowed_bases: &[&str],
    path_or_url: &str,
    param: &'static str,
) -> Result<Url, CommunityError> {
    let trimmed = path_or_url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.starts_with("//")
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || trimmed.chars().any(char::is_control)
    {
        return Err(CommunityError::InvalidPathSegment {
            param,
            reason: "静态资源路径为空或包含非法字符/路径穿越片段".to_owned(),
        });
    }

    if lower.starts_with("http://") || lower.starts_with("https://") {
        let parsed = Url::parse(trimmed).map_err(|_| CommunityError::InvalidPathSegment {
            param,
            reason: "静态资源 URL 格式非法".to_owned(),
        })?;
        validate_media_url_host(&parsed, allowed_bases, param)?;
        return Ok(parsed);
    }

    let path_without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let relative = path_without_query.trim_start_matches('/');
    if relative.is_empty() {
        return Err(CommunityError::InvalidPathSegment {
            param,
            reason: "静态资源相对路径不能为空".to_owned(),
        });
    }
    for (idx, seg) in relative.split('/').enumerate() {
        if seg.is_empty() || seg == "." || seg == ".." || (idx == 0 && seg.contains(':')) {
            return Err(CommunityError::InvalidPathSegment {
                param,
                reason: "静态资源相对路径包含非法路径段或协议前缀".to_owned(),
            });
        }
    }

    let resolved = resolve_cdn_url(cdn_base, trimmed.trim_start_matches('/'));
    let parsed = Url::parse(&resolved).map_err(|_| CommunityError::InvalidPathSegment {
        param,
        reason: "无法解析拼接后的静态资源 URL".to_owned(),
    })?;
    validate_media_url_host(&parsed, allowed_bases, param)?;
    Ok(parsed)
}

fn is_loopback_host(host: &str) -> bool {
    let normalized = host.trim_matches(|ch| ch == '[' || ch == ']');
    normalized.eq_ignore_ascii_case("localhost") || normalized == "127.0.0.1" || normalized == "::1"
}

/// 校验客户端初始化基址：禁止内嵌 `userinfo`（`user:pass@`），且非本机回环主机强制使用 `https://`。
fn validate_client_base_url(field: &'static str, raw: &str) -> Result<(), CommunityError> {
    let parsed = Url::parse(raw).map_err(|err| CommunityError::ClientBuild {
        message: format!("`{field}` 不是合法 URL：{err}"),
    })?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CommunityError::ClientBuild {
            message: format!("`{field}` 不允许包含内嵌凭据（userinfo）"),
        });
    }
    let Some(host) = parsed.host_str() else {
        return Err(CommunityError::ClientBuild {
            message: format!("`{field}` 缺少有效主机名"),
        });
    };
    match parsed.scheme() {
        "https" => Ok(()),
        "http" if is_loopback_host(host) => Ok(()),
        "http" => Err(CommunityError::ClientBuild {
            message: format!("`{field}` 指向非本机回环地址 `{host}` 时必须使用 https:// 加密连接"),
        }),
        other => Err(CommunityError::ClientBuild {
            message: format!("`{field}` 不支持协议 `{other}`，仅允许 https:// 或本机回环 http://"),
        }),
    }
}

/// 构造逐跳校验白名单的 HTTP 重定向策略：在发起下一跳请求前即拦截任何非白名单主机/端口（防 Blind SSRF）。
fn build_ssrf_safe_redirect_policy(allowed_bases: &[&str]) -> reqwest::redirect::Policy {
    let parsed_bases: Vec<Url> = allowed_bases
        .iter()
        .filter_map(|raw| Url::parse(raw).ok())
        .collect();
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() > MAX_REDIRECT_HOPS {
            return attempt.error(format!(
                "HTTP 重定向次数超过安全上限（最多 {MAX_REDIRECT_HOPS} 跳）"
            ));
        }
        if let Err(reason) = validate_parsed_url_against_whitelist(attempt.url(), &parsed_bases) {
            return attempt.error(reason);
        }
        attempt.follow()
    })
}

fn validate_parsed_url_against_whitelist(
    parsed: &Url,
    allowed_bases: &[Url],
) -> Result<(), String> {
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("静态资源 URL 不允许携带内嵌凭据".to_owned());
    }
    let Some(host) = parsed.host_str() else {
        return Err("静态资源 URL 缺少主机名".to_owned());
    };
    let scheme = parsed.scheme();
    if scheme != "https" && scheme != "http" {
        return Err(format!("拒绝非 HTTP(S) 协议 `{scheme}`"));
    }

    let is_official_https = scheme == "https"
        && (parsed.port().is_none() || parsed.port() == Some(443))
        && ALLOWED_OFFICIAL_MEDIA_HOSTS
            .iter()
            .any(|allowed| host.eq_ignore_ascii_case(allowed));
    let matches_configured_base = allowed_bases.iter().any(|base| {
        let scheme_allowed = scheme == "https" || (scheme == "http" && is_loopback_host(host));
        scheme_allowed
            && base.scheme() == scheme
            && base
                .host_str()
                .is_some_and(|bh| bh.eq_ignore_ascii_case(host))
            && base.port_or_known_default() == parsed.port_or_known_default()
    });

    if !is_official_https && !matches_configured_base {
        return Err(format!("拒绝非白名单主机或端口 `{host}`（防 SSRF）"));
    }
    Ok(())
}

fn validate_media_url_host(
    parsed: &Url,
    allowed_bases: &[&str],
    param: &'static str,
) -> Result<(), CommunityError> {
    let parsed_bases: Vec<Url> = allowed_bases
        .iter()
        .filter_map(|raw| Url::parse(raw).ok())
        .collect();
    validate_parsed_url_against_whitelist(parsed, &parsed_bases)
        .map_err(|reason| CommunityError::InvalidPathSegment { param, reason })
}

/// 分块流式读取响应体并严格执行上限，避免恶意超大响应耗尽内存。
async fn read_bounded_response_bytes(
    mut resp: Response,
    max_bytes: usize,
    endpoint: &str,
) -> Result<Vec<u8>, CommunityError> {
    if let Some(len) = resp.content_length()
        && len > max_bytes as u64
    {
        return Err(CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message: format!("响应体积 {len} B 超过安全上限 {max_bytes} B"),
        });
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|err| map_reqwest_error(err, endpoint))?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: format!("响应体积超过安全上限 {max_bytes} B"),
            });
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// 仅通过二进制文件头魔数识别安全位图格式（坚决拒绝 SVG / HTML 防止 XSS）。
fn detect_safe_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.len() >= 3 && bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Some("image/gif");
    }
    None
}

/// 零依赖纯 Rust 标准 RFC 4648 Base64 编码器（无 `unsafe`）。
fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from(TABLE[((triple >> 18) & 0x3F) as usize]));
        out.push(char::from(TABLE[((triple >> 12) & 0x3F) as usize]));
        if chunk.len() > 1 {
            out.push(char::from(TABLE[((triple >> 6) & 0x3F) as usize]));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(TABLE[(triple & 0x3F) as usize]));
        } else {
            out.push('=');
        }
    }
    out
}

fn extract_error_message(body_text: &str, status: StatusCode) -> String {
    if let Ok(val) = serde_json::from_str::<Value>(body_text) {
        for key in ["message", "desc", "detail"] {
            if let Some(msg) = val.get(key).and_then(Value::as_str)
                && !msg.trim().is_empty()
            {
                return msg.to_owned();
            }
        }
    }
    let trimmed = body_text.trim();
    if trimmed.is_empty() {
        status
            .canonical_reason()
            .unwrap_or("未知 HTTP 错误")
            .to_owned()
    } else {
        trimmed.chars().take(MAX_ERROR_BODY_PREVIEW_CHARS).collect()
    }
}

async fn decode_json<T: DeserializeOwned>(
    resp: Response,
    endpoint: &str,
) -> Result<T, CommunityError> {
    resp.json::<T>()
        .await
        .map_err(|err| CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message: err.without_url().to_string(),
        })
}

/// 解码兼容线上信封 `{ code, desc, data }` 与直接 JSON 对象的响应。
async fn decode_envelope_or_direct<T: DeserializeOwned>(
    resp: Response,
    endpoint: &str,
) -> Result<T, CommunityError> {
    let val: Value = decode_json(resp, endpoint).await?;
    extract_envelope_payload(val, endpoint)
}

/// 解码兼容 `{ code, data: [...] }`、`{ code, data: { list|rows|records|items: [...] } }` 与直接 `[...]` 的列表响应。
async fn decode_envelope_or_direct_list<T: DeserializeOwned>(
    resp: Response,
    endpoint: &str,
) -> Result<Vec<T>, CommunityError> {
    let val: Value = decode_json(resp, endpoint).await?;
    decode_list_value(val, endpoint)
}

fn decode_list_value<T: DeserializeOwned>(
    val: Value,
    endpoint: &str,
) -> Result<Vec<T>, CommunityError> {
    let payload = extract_envelope_payload_allow_null(val, endpoint)?;
    if payload.is_null() {
        return Ok(Vec::new());
    }
    if payload.is_array() {
        return serde_json::from_value(payload).map_err(|err| CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message: err.to_string(),
        });
    }
    for key in ["list", "rows", "records", "items"] {
        if let Some(arr) = payload.get(key).filter(|v| v.is_array()).cloned() {
            return serde_json::from_value(arr).map_err(|err| CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: err.to_string(),
            });
        }
    }
    Err(CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: "响应载荷既非 JSON 数组也未包含 list/rows/records 数组".to_owned(),
    })
}

fn extract_envelope_payload_allow_null(
    val: Value,
    endpoint: &str,
) -> Result<Value, CommunityError> {
    if let Some(obj) = val.as_object()
        && obj.contains_key("data")
        && (obj.contains_key("code") || obj.contains_key("desc") || obj.contains_key("message"))
    {
        if let Some(code) = obj.get("code").and_then(Value::as_i64)
            && !API_SUCCESS_CODES.contains(&code)
        {
            let message = obj
                .get("message")
                .or_else(|| obj.get("desc"))
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("服务端返回业务错误")
                .to_owned();
            return Err(CommunityError::ApiError {
                endpoint: endpoint.to_owned(),
                code,
                message,
            });
        }
        return Ok(obj.get("data").cloned().unwrap_or(Value::Null));
    }
    Ok(val)
}

/// 解码兼容线上分页信封 `{ code, desc, data: { list, total } }`、列表信封 `{ code, data: [...] }`
/// 与直接 `{ list, total }` 的 PEQ 分页响应。
async fn decode_peq_page_response(
    resp: Response,
    endpoint: &str,
) -> Result<PeqConfigPageResponse, CommunityError> {
    let val: Value = decode_json(resp, endpoint).await?;
    let payload: Value = extract_envelope_payload(val, endpoint)?;
    if payload.is_array() {
        let list: Vec<CommunityPeqConfig> =
            serde_json::from_value(payload).map_err(|err| CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: err.to_string(),
            })?;
        let total = list.len() as u64;
        return Ok(PeqConfigPageResponse { list, total });
    }
    serde_json::from_value(payload).map_err(|err| CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: err.to_string(),
    })
}

fn extract_envelope_payload<T: DeserializeOwned>(
    val: Value,
    endpoint: &str,
) -> Result<T, CommunityError> {
    if let Some(obj) = val.as_object()
        && obj.contains_key("data")
        && (obj.contains_key("code") || obj.contains_key("desc") || obj.contains_key("message"))
    {
        if let Some(code) = obj.get("code").and_then(Value::as_i64)
            && !API_SUCCESS_CODES.contains(&code)
        {
            let message = obj
                .get("message")
                .or_else(|| obj.get("desc"))
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("服务端返回业务错误")
                .to_owned();
            return Err(CommunityError::ApiError {
                endpoint: endpoint.to_owned(),
                code,
                message,
            });
        }
        let data = obj
            .get("data")
            .cloned()
            .filter(|v| !v.is_null())
            .ok_or_else(|| CommunityError::Decode {
                endpoint: endpoint.to_owned(),
                message: "响应信封缺少非空 data 字段".to_owned(),
            })?;
        return serde_json::from_value(data).map_err(|err| CommunityError::Decode {
            endpoint: endpoint.to_owned(),
            message: err.to_string(),
        });
    }

    serde_json::from_value(val).map_err(|err| CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: err.to_string(),
    })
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

fn parse_flexible_u64(val: &Value) -> Option<u64> {
    if let Some(n) = val.as_u64() {
        return Some(n);
    }
    if let Some(s) = val.as_str() {
        return s.trim().parse::<u64>().ok();
    }
    None
}

fn unwrap_envelope<T>(env: ApiEnvelopeResponse<T>, endpoint: &str) -> Result<T, CommunityError> {
    if let Some(code) = env.code
        && !API_SUCCESS_CODES.contains(&code)
    {
        let message = env
            .display_message()
            .unwrap_or("服务端返回业务错误")
            .to_owned();
        return Err(CommunityError::ApiError {
            endpoint: endpoint.to_owned(),
            code,
            message,
        });
    }
    env.data.ok_or_else(|| CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: "响应信封缺少 data 字段".to_owned(),
    })
}

fn unwrap_envelope_allow_empty_data(
    env: ApiEnvelopeResponse<Value>,
    endpoint: &str,
) -> Result<Value, CommunityError> {
    if let Some(code) = env.code
        && !API_SUCCESS_CODES.contains(&code)
    {
        let message = env
            .display_message()
            .unwrap_or("服务端返回业务错误")
            .to_owned();
        return Err(CommunityError::ApiError {
            endpoint: endpoint.to_owned(),
            code,
            message,
        });
    }
    Ok(env.data.unwrap_or(Value::Null))
}

/// 构造基于 Mozilla `webpki-roots` 与 `aws-lc-rs` 的零 `unsafe` `rustls::ClientConfig`。
///
/// Android 平台若未经 JNI + Kotlin 构件初始化 `rustls-platform-verifier`，`reqwest 0.13` 默认构建会直接 panic；
/// 因此 Android 端改用静态受信任根证书（含 SNI 与 HTTP/2 + HTTP/1.1 ALPN），其余桌面与 iOS 端保留系统根证书校验。
#[cfg(any(target_os = "android", test))]
fn build_webpki_rustls_config() -> Result<rustls::ClientConfig, CommunityError> {
    let provider = rustls::crypto::CryptoProvider::get_default()
        .cloned()
        .unwrap_or_else(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| CommunityError::ClientBuild {
            message: format!("初始化 rustls TLS 协议版本失败：{err}"),
        })?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.enable_sni = true;
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(tls)
}

#[cfg(target_os = "android")]
fn configure_platform_tls(
    builder: reqwest::ClientBuilder,
) -> Result<reqwest::ClientBuilder, CommunityError> {
    let tls = build_webpki_rustls_config()?;
    Ok(builder.tls_backend_preconfigured(tls))
}

#[cfg(not(target_os = "android"))]
#[allow(clippy::unnecessary_wraps)]
fn configure_platform_tls(
    builder: reqwest::ClientBuilder,
) -> Result<reqwest::ClientBuilder, CommunityError> {
    Ok(builder)
}

#[cfg(test)]
mod comment_envelope_tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_single_response_server(status: u16, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("测试监听端口绑定失败");
        let addr = listener.local_addr().expect("读取本地地址失败");
        tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn decode_list_value_handles_all_comment_envelopes_and_errors() {
        // 1. 直接数组
        let direct: Vec<CommunityComment> = decode_list_value(
            serde_json::json!([
                {
                    "id": "c-1",
                    "authorName": "ListenerA",
                    "content": "直出数组测试",
                    "createdAtMs": 1_735_540_000_000_i64
                }
            ]),
            "test",
        )
        .expect("直接数组应解码成功");
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].id, "c-1");

        // 2. { code: 0, data: [...] }
        let data_arr: Vec<CommunityComment> = decode_list_value(
            serde_json::json!({
                "code": 0,
                "data": [{ "uuid": "c-2", "nickname": "ListenerB", "content": "信封数组" }]
            }),
            "test",
        )
        .expect("信封数组应解码成功");
        assert_eq!(data_arr.len(), 1);
        assert_eq!(data_arr[0].author_name, "ListenerB");

        // 3. { code: 0, data: { list / rows / records: [...] } }
        for key in ["list", "rows", "records"] {
            let paged: Vec<CommunityComment> = decode_list_value(
                serde_json::json!({
                    "code": 200,
                    "data": {
                        key: [{ "id": "c-page", "author": "PagedUser", "content": key }]
                    }
                }),
                "test",
            )
            .expect("分页信封应解码成功");
            assert_eq!(paged.len(), 1);
            assert_eq!(paged[0].content, key);
        }

        // 4. { code: 0, data: null } 视为合法空列表
        let empty: Vec<CommunityComment> =
            decode_list_value(serde_json::json!({ "code": 0, "data": null }), "test")
                .expect("成功码空数据应返回空列表");
        assert_eq!(empty.len(), 0);

        // 5. 非成功业务码必须报错不吞错
        let api_err = decode_list_value::<CommunityComment>(
            serde_json::json!({ "code": 4003, "message": "无权访问评论", "data": null }),
            "test",
        )
        .expect_err("业务错误码不得被吞掉");
        assert!(matches!(
            api_err,
            CommunityError::ApiError { code: 4003, .. }
        ));
    }

    #[tokio::test]
    async fn list_peq_comments_typed_fills_missing_config_id_and_rejects_empty_id() {
        let base = spawn_single_response_server(
            200,
            r#"{"code":0,"data":{"records":[{"id":"cmt-1","user":{"nickname":"DeskHiFi","profilepic":"profilepic/u1.png"},"content":"中频很自然","createdAt":"2026-03-01T10:00:00Z"}]}}"#,
        )
        .await;
        let client = CommunityClient::with_base_urls(&base, &base).expect("构建客户端失败");

        let empty_err = client
            .list_peq_comments_typed("   ")
            .await
            .expect_err("空 peqConfigUuid 必须拒绝");
        assert!(matches!(
            empty_err,
            CommunityError::InvalidPathSegment {
                param: "peqConfigUuid",
                ..
            }
        ));

        let comments = client
            .list_peq_comments_typed("preset-42")
            .await
            .expect("强类型评论拉取应成功");
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].id, "cmt-1");
        assert_eq!(comments[0].config_id, "preset-42");
        assert_eq!(comments[0].author_name, "DeskHiFi");
        assert_eq!(comments[0].avatar_url.as_deref(), Some("profilepic/u1.png"));
        assert_eq!(comments[0].content, "中频很自然");
        assert_eq!(comments[0].created_at_ms, 1_772_359_200_000);
    }

    #[tokio::test]
    async fn list_peq_comments_typed_attaches_optional_auth_when_signed_in() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(tokio::sync::Mutex::new(String::new()));
        let captured_srv = Arc::clone(&captured);

        tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = vec![0_u8; 4096];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                *captured_srv.lock().await = String::from_utf8_lossy(&buf[..n]).into_owned();
                let body = r#"{"code":0,"desc":"success","data":[]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let base = format!("http://{addr}");
        let creds = Arc::new(crate::InMemoryCredentialStore::new());
        let client = CommunityClient::with_base_urls(&base, &base)
            .expect("构建客户端失败")
            .with_credential_store(creds);
        let now = current_unix_sec();
        client
            .set_session(AccountSessionTokens {
                access_token: "test-tok-123".to_owned(),
                refresh_token: String::new(),
                expires_at_unix_sec: now + 3600,
            })
            .await;

        let comments = client
            .list_peq_comments_typed("preset-auth-test")
            .await
            .expect("空数组响应应正常解码");
        assert_eq!(comments.len(), 0);

        let raw_req = captured.lock().await.to_ascii_lowercase();
        assert!(
            raw_req.contains("authorization: bearer test-tok-123"),
            "已登录时应附带 Authorization 头，实际请求：{raw_req}"
        );
        assert!(
            raw_req.contains("token: test-tok-123"),
            "已登录时应附带 token 头，实际请求：{raw_req}"
        );
    }

    #[tokio::test]
    async fn authenticated_api_does_not_follow_redirects_or_leak_token_header() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let target_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_addr = target_listener.local_addr().unwrap();
        let target_hit = Arc::new(AtomicBool::new(false));
        let target_hit_srv = Arc::clone(&target_hit);

        tokio::spawn(async move {
            if let Ok((mut stream, _)) = target_listener.accept().await {
                target_hit_srv.store(true, Ordering::SeqCst);
                let mut buf = [0_u8; 2048];
                let _ = stream.read(&mut buf).await;
                let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let api_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api_addr = api_listener.local_addr().unwrap();
        let redirect_location = format!("http://{target_addr}/leak-target");

        tokio::spawn(async move {
            if let Ok((mut stream, _)) = api_listener.accept().await {
                let mut buf = [0_u8; 4096];
                let _ = stream.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 302 Found\r\nLocation: {redirect_location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let base = format!("http://{api_addr}");
        let client = CommunityClient::with_base_urls(&base, &base).expect("构建客户端失败");
        let now = current_unix_sec();
        client
            .set_session(AccountSessionTokens {
                access_token: "secret-session-token-do-not-leak".to_owned(),
                refresh_token: "secret-refresh".to_owned(),
                expires_at_unix_sec: now + 3600,
            })
            .await;

        // 直接确认自定义 `token` 头标记为 sensitive，防调试日志误打印。
        let built_req = client
            .auth_request(Method::GET, format!("{base}/api/v2/account/mine"))
            .await
            .expect("构造鉴权请求失败")
            .build()
            .expect("构建 Request 失败");
        let token_val = built_req
            .headers()
            .get("token")
            .expect("应携带自定义 token 请求头");
        assert!(
            token_val.is_sensitive(),
            "自定义 token 头必须标记 sensitive"
        );

        let err = client
            .get_mine()
            .await
            .expect_err("认证 API 遇到 302 重定向不得跟随");
        assert!(
            matches!(err, CommunityError::HttpStatus { status: 302, .. }),
            "期望拦截为 HTTP 302 状态错误，实际：{err:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(
            !target_hit.load(Ordering::SeqCst),
            "认证 API 重定向目标绝不可收到请求或 token"
        );
    }

    #[test]
    fn with_config_rejects_non_loopback_http_and_userinfo_base_urls() {
        // 允许官方默认 HTTPS 与本机回环 HTTP 测试地址
        assert!(CommunityClient::new().is_ok());
        assert!(
            CommunityClient::with_base_urls("http://127.0.0.1:8080", "http://localhost:8081")
                .is_ok()
        );
        assert!(
            CommunityClient::with_base_urls("http://[::1]:8080", "https://api.example.com").is_ok()
        );

        // 拒绝非回环明文 HTTP、内嵌 userinfo（含 user:pass@ 与 localhost@evil.com 伪装）及非法协议
        for bad_url in [
            "http://api.example.com/",
            "http://192.168.1.20:8080/",
            "http://localhost.evil.com/",
            "http://localhost@evil.com/",
            "https://user:pass@cdn-service.moondroplab.tech/",
            "http://user:pass@127.0.0.1:8080/",
            "file:///etc/passwd",
        ] {
            let err_api = CommunityClient::with_config(CommunityClientConfig {
                community_api_base: Some(bad_url.to_owned()),
                ..CommunityClientConfig::default()
            })
            .expect_err(&format!("community_api_base 应拒绝 `{bad_url}`"));
            assert!(
                matches!(err_api, CommunityError::ClientBuild { .. }),
                "意外错误类型（community_api_base={bad_url}）：{err_api:?}"
            );

            let err_cat = CommunityClient::with_config(CommunityClientConfig {
                catalog_api_base: Some(bad_url.to_owned()),
                ..CommunityClientConfig::default()
            })
            .expect_err(&format!("catalog_api_base 应拒绝 `{bad_url}`"));
            assert!(
                matches!(err_cat, CommunityError::ClientBuild { .. }),
                "意外错误类型（catalog_api_base={bad_url}）：{err_cat:?}"
            );

            let err_cdn = CommunityClient::with_config(CommunityClientConfig {
                cdn_base: Some(bad_url.to_owned()),
                ..CommunityClientConfig::default()
            })
            .expect_err(&format!("cdn_base 应拒绝 `{bad_url}`"));
            assert!(
                matches!(err_cdn, CommunityError::ClientBuild { .. }),
                "意外错误类型（cdn_base={bad_url}）：{err_cdn:?}"
            );
        }
    }

    #[test]
    fn webpki_android_tls_config_builds_reqwest_client_cleanly() {
        let tls = build_webpki_rustls_config().expect("构建 Android webpki-roots TLS 配置不应失败");
        assert!(tls.enable_sni, "应启用 TLS SNI");
        assert_eq!(
            tls.alpn_protocols,
            vec![b"h2".to_vec(), b"http/1.1".to_vec()],
            "应保留 HTTP/2 与 HTTP/1.1 ALPN 协商"
        );
        let client = reqwest::Client::builder()
            .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
            .timeout(DEFAULT_TIMEOUT)
            .user_agent(DEFAULT_USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .tls_backend_preconfigured(tls)
            .build();
        assert!(
            client.is_ok(),
            "预配置 webpki-roots rustls 后端应无 panic 且成功构建 reqwest::Client"
        );
    }
}
