//! 面向 `mitsukiai` 与 `cdn-service` 的 API-First 异步 HTTP 客户端。
//!
//! 对齐 `api/moondrop-community/openapi.json`：
//! - 统一使用 `{host}api/{version}/{path}` URL 构造；
//! - 禁止无超时默认客户端，强制配置连接超时、请求超时与明确 `User-Agent`；
//! - 内置 `AuthSessionManager`，支持过期前 5 分钟自动刷新与并发 CAS 防护；
//! - 所有 HTTP 状态码（401/403/404/429/5xx）、超时与解码错误均结构化透传。

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::auth::{
    AccountLoginRequest, AccountRefreshRequest, AccountSessionTokens, AuthSessionManager,
    BindPhoneRequest, ForgotPasswordRequest,
};
use crate::credentials::{CredentialStore, mask_account_hint};
use crate::error::CommunityError;
use crate::models::{
    ApiEnvelopeResponse, CommunityCommentCreateRequest, CommunityFileType, CommunityPeqConfig,
    FrequencyResponseCurve, OtaCatalogFilterReport, OtaReleaseEntry, PeqConfigPageResponse,
    PeqListQuery, ProductCatalogEntry, SpeakerTargetCurveId, filter_mm3a_ota_releases,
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
    http: reqwest::Client,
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
        let http = reqwest::Client::builder()
            .connect_timeout(config.connect_timeout)
            .timeout(config.timeout)
            .user_agent(&config.user_agent)
            .build()
            .map_err(|err| CommunityError::ClientBuild {
                message: err.to_string(),
            })?;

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

        let auth = if let Some(store) = config.credential_store {
            Arc::new(AuthSessionManager::with_credential_store(region, store))
        } else {
            Arc::new(AuthSessionManager::new_for_region(region, None))
        };

        Ok(Self {
            http,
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

    // ---- 认证与账号（mitsukiai）----

    /// 按当前区域调用 `POST /api/v2/account/login` 或 `POST /api/v2/account/global/login`，
    /// 并在成功后将令牌与脱敏账号提示写入绑定的 `CredentialStore`。
    pub async fn login(
        &self,
        req: &AccountLoginRequest,
    ) -> Result<AccountSessionTokens, CommunityError> {
        let path = self.region.login_path();
        let label = format!("POST api/v2/{path}");
        let url = self.community_url("v2", path);
        let resp = self
            .send_json_request(self.http.post(url).json(req), &label)
            .await?;
        let env: ApiEnvelopeResponse<AccountSessionTokens> = decode_json(resp, &label).await?;
        let tokens = unwrap_envelope(env, &label)?;
        self.auth
            .persist_session(tokens.clone(), Some(mask_account_hint(&req.account)))
            .await?;
        Ok(tokens)
    }

    /// 按当前区域调用 `POST /api/v2/account` 或 `POST /api/v2/account/global`。
    pub async fn register(&self, payload: &Value) -> Result<Value, CommunityError> {
        let path = self.region.register_path();
        let label = format!("POST api/v2/{path}");
        let url = self.community_url("v2", path);
        self.send_for_value(self.http.post(url).json(payload), &label)
            .await
    }

    /// 发送短信验证码（`POST /api/v1/sms/sendV2`）。
    pub async fn send_sms_code(&self, payload: &Value) -> Result<Value, CommunityError> {
        let label = "POST api/v1/sms/sendV2";
        let url = self.community_url("v1", "sms/sendV2");
        self.send_for_value(self.http.post(url).json(payload), label)
            .await
    }

    /// 发送邮箱验证码（`POST /api/v1/email/send`）。
    pub async fn send_email_code(&self, payload: &Value) -> Result<Value, CommunityError> {
        let label = "POST api/v1/email/send";
        let url = self.community_url("v1", "email/send");
        self.send_for_value(self.http.post(url).json(payload), label)
            .await
    }

    /// 获取当前登录用户信息（`GET /api/v2/account/mine`）。
    pub async fn get_mine(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/account/mine";
        let url = self.community_url("v2", "account/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        self.send_for_value(builder, label).await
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
            .send_json_request(self.http.post(url).json(&body), label)
            .await?;
        let env: ApiEnvelopeResponse<AccountSessionTokens> = decode_json(resp, label).await?;
        unwrap_envelope(env, label)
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
        self.send_for_value(self.http.patch(url).json(req), label)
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
    pub async fn list_peq_configs(
        &self,
        query: &PeqListQuery,
    ) -> Result<PeqConfigPageResponse, CommunityError> {
        let label = "GET api/v2/peq-configs/all";
        let mut params = Vec::new();
        if let Some(page) = query.page {
            params.push(("page", page.to_string()));
        }
        if let Some(page_size) = query.page_size {
            params.push(("pageSize", page_size.to_string()));
        }
        if let Some(keyword) = &query.keyword {
            params.push(("keyword", keyword.clone()));
        }
        if let Some(model) = &query.model {
            params.push(("model", model.clone()));
        }
        if let Some(tag_id) = &query.tag_id {
            params.push(("tagId", tag_id.clone()));
        }
        let url = append_query_params(&self.community_configs_all_url(), &params);
        let resp = self.send_json_request(self.http.get(url), label).await?;
        decode_json(resp, label).await
    }

    /// 获取单条社区 PEQ 详情（`GET /api/v2/peq-configs/{id}`）。
    pub async fn get_peq_config(&self, id: &str) -> Result<CommunityPeqConfig, CommunityError> {
        validate_path_segment("id", id)?;
        let label = "GET api/v2/peq-configs/{id}";
        let resp = self
            .send_json_request(self.http.get(self.community_config_detail_url(id)), label)
            .await?;
        decode_json(resp, label).await
    }

    /// 一键拉取社区 PEQ 详情并立即经 [`sanitize_community_peq_for_mm3a`] 执行勘误 E-07 安全钳位转换。
    pub async fn fetch_and_sanitize_peq_config(
        &self,
        id: &str,
    ) -> Result<(CommunityPeqConfig, SanitizedPeq), CommunityError> {
        let config = self.get_peq_config(id).await?;
        let sanitized = sanitize_community_peq_for_mm3a(&config)?;
        Ok((config, sanitized))
    }

    /// 获取当前用户上传的 PEQ 列表（`GET /api/v2/peq-configs/mine`）。
    pub async fn list_my_peq_configs(&self) -> Result<PeqConfigPageResponse, CommunityError> {
        let label = "GET api/v2/peq-configs/mine";
        let url = self.community_url("v2", "peq-configs/mine");
        let builder = self.auth_request(Method::GET, url).await?;
        let resp = self.send_json_request(builder, label).await?;
        decode_json(resp, label).await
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
        validate_path_segment("id", id)?;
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
        validate_path_segment("id", id)?;
        let label = format!("PATCH api/v2/peq-configs/{{id}}/{action}");
        let url = self.community_url("v2", &format!("peq-configs/{id}/{action}"));
        let builder = if auth_required {
            self.auth_request(Method::PATCH, url).await?
        } else {
            self.http.patch(url)
        };
        self.send_for_value(builder, &label).await
    }

    /// 获取当前用户收藏的社区 PEQ 列表（`GET /api/v2/peq-config-favorites/list`）。
    pub async fn list_peq_favorites(&self) -> Result<PeqConfigPageResponse, CommunityError> {
        let label = "GET api/v2/peq-config-favorites/list";
        let url = self.community_url("v2", "peq-config-favorites/list");
        let builder = self.auth_request(Method::GET, url).await?;
        let resp = self.send_json_request(builder, label).await?;
        decode_json(resp, label).await
    }

    /// 获取调音评论列表（`GET /api/v2/peq-config-comments/all?peqConfigId=...`）。
    pub async fn list_peq_comments(&self, peq_config_id: &str) -> Result<Value, CommunityError> {
        let label = "GET api/v2/peq-config-comments/all";
        let base_url = self.community_url("v2", "peq-config-comments/all");
        let url = append_query_params(&base_url, &[("peqConfigId", peq_config_id.to_owned())]);
        self.send_for_value(self.http.get(url), label).await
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

    /// 获取 PEQ 标签列表（`GET /api/v2/peq-config-tags/list`）。
    pub async fn list_peq_tags(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/peq-config-tags/list";
        self.send_for_value(self.http.get(self.community_tags_url()), label)
            .await
    }

    /// 获取 PEQ 标签分类列表（`GET /api/v2/peq-config-tags/typelist`）。
    pub async fn list_peq_tag_types(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/peq-config-tags/typelist";
        let url = self.community_url("v2", "peq-config-tags/typelist");
        self.send_for_value(self.http.get(url), label).await
    }

    /// 获取适用设备型号列表（`GET /api/v2/headphone-models/list`）。
    pub async fn list_device_models(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/headphone-models/list";
        let url = self.community_url("v2", "headphone-models/list");
        self.send_for_value(self.http.get(url), label).await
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
        self.send_for_value(self.http.get(url), label).await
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
        self.send_for_value(self.http.get(url), label).await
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
        let url = resolve_cdn_url(&self.cdn_base, url_or_path);
        let resp = self.send_json_request(self.http.get(url), label).await?;
        let text = resp
            .text()
            .await
            .map_err(|err| map_reqwest_error(err, label))?;
        FrequencyResponseCurve::parse_tsv(name, product_uuid, &text)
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
            .send_json_request(self.http.get(self.products_all_url()), label)
            .await?;
        decode_json(resp, label).await
    }

    /// 获取 MM3A 单品元数据详情（`GET /api/v1/products/{MM3A_PRODUCT_UUID}`）。
    pub async fn fetch_mm3a_product(&self) -> Result<ProductCatalogEntry, CommunityError> {
        let label = "GET api/v1/products/{mm3a_uuid}";
        let resp = self
            .send_json_request(self.http.get(self.mm3a_product_url()), label)
            .await?;
        decode_json(resp, label).await
    }

    /// 拉取并强制执行勘误 E-10 过滤的 OTA 固件清单（`GET /api/v1/ota-configs/all`）。
    pub async fn fetch_mm3a_ota_releases(&self) -> Result<OtaCatalogFilterReport, CommunityError> {
        let label = "GET api/v1/ota-configs/all";
        let resp = self
            .send_json_request(self.http.get(self.ota_configs_all_url()), label)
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
        let mut req = self.http.get(url);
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
        Ok(self.http.request(method, url).bearer_auth(token))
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

/// 验证并拒绝包含路径分隔符或遍历片段的动态路径参数。
fn validate_path_segment(param: &'static str, value: &str) -> Result<(), CommunityError> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.contains("..")
    {
        return Err(CommunityError::InvalidPathSegment {
            param,
            reason: "参数为空或包含非法路径字符".to_owned(),
        });
    }
    Ok(())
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

fn extract_error_message(body_text: &str, status: StatusCode) -> String {
    if let Ok(val) = serde_json::from_str::<Value>(body_text)
        && let Some(msg) = val.get("message").and_then(Value::as_str)
        && !msg.trim().is_empty()
    {
        return msg.to_owned();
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

fn unwrap_envelope<T>(env: ApiEnvelopeResponse<T>, endpoint: &str) -> Result<T, CommunityError> {
    if let Some(code) = env.code
        && !API_SUCCESS_CODES.contains(&code)
    {
        return Err(CommunityError::ApiError {
            endpoint: endpoint.to_owned(),
            code,
            message: env
                .message
                .unwrap_or_else(|| "服务端返回业务错误".to_owned()),
        });
    }
    env.data.ok_or_else(|| CommunityError::Decode {
        endpoint: endpoint.to_owned(),
        message: "响应信封缺少 data 字段".to_owned(),
    })
}
