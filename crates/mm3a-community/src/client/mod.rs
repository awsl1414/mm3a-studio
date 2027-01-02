//! 面向 `cdn-service.moondroplab.tech`（社区 PEQ / 账号 / 产品 / OTA 目录）与静态 CDN
//! （`cdn.moondroplab.tech` / `kaigai.cdn.moondroplab.tech`）的 API-First 异步 HTTP 客户端。
//!
//! 对齐 `api/moondrop-community/openapi.json`：
//! - 统一使用 `{host}api/{version}/{path}` URL 构造；
//! - 禁止无超时默认客户端，强制配置连接超时、请求超时与明确 `User-Agent`；
//! - 内置 `AuthSessionManager`，支持过期前 5 分钟自动刷新与并发 CAS 防护；
//! - 所有 HTTP 状态码（401/403/404/429/5xx）、超时、非预期 HTML 响应与解码错误均结构化透传。

mod auth;
mod curves;
mod http;
mod ota;
mod presets;
mod social;

use std::sync::Arc;
use std::time::Duration;

use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
use serde_json::Value;

use crate::auth::{AccountSessionTokens, AuthSessionManager};
use crate::credentials::CredentialStore;
use crate::error::CommunityError;
use crate::models::{
    OtaCatalogFilterReport, OtaReleaseEntry, ProductCatalogEntry, filter_mm3a_ota_releases,
};
use crate::region::{CommunityRegion, build_api_url};

use http::{
    append_query_params, build_cdn_only_redirect_policy, build_ssrf_safe_redirect_policy,
    decode_envelope_or_direct, validate_client_base_url,
};

/// 默认建连超时（10 秒）。
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// 默认单次请求总超时（20 秒）。
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);
/// 官方 `.fot` 固件下载单次请求超时（45 秒，适配弱网与移动端）。
pub const DEFAULT_OTA_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(45);
/// 默认 `User-Agent` 标识。
pub const DEFAULT_USER_AGENT: &str = concat!("mm3a-studio/", env!("CARGO_PKG_VERSION"));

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
    /// 纯官方静态 CDN 下载客户端（仅允许官方静态 CDN 或同源 `cdn_base` 重定向，防 CDN→API Blind SSRF）。
    cdn_http: reqwest::Client,
    region: CommunityRegion,
    catalog_service_base: String,
    mitsukiai_base: String,
    cdn_base: String,
    has_custom_cdn_base: bool,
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
        let has_custom_cdn_base = config.cdn_base.is_some();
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

        let cdn_http = configure_platform_tls(
            reqwest::Client::builder()
                .connect_timeout(config.connect_timeout)
                .timeout(config.timeout)
                .user_agent(&config.user_agent)
                .redirect(build_cdn_only_redirect_policy(&cdn_base)),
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
            cdn_http,
            region,
            catalog_service_base,
            mitsukiai_base,
            cdn_base,
            has_custom_cdn_base,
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

    /// 对幂等只读 GET 请求执行可选的有界指数退避重试（仅重试 [`CommunityError::is_retryable`]，
    /// 尊重有上限的 `Retry-After`，严禁用于非幂等写操作）。
    pub async fn retry_idempotent_get<T, F, Fut>(
        &self,
        max_retries: usize,
        mut op: F,
    ) -> Result<T, CommunityError>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<T, CommunityError>>,
    {
        const MAX_ALLOWED_RETRIES: usize = 3;
        const BASE_BACKOFF_MS: u64 = 150;
        const MAX_BACKOFF_SECS: u64 = 5;

        let capped_retries = max_retries.min(MAX_ALLOWED_RETRIES);
        let mut attempt = 0_usize;
        loop {
            match op().await {
                Ok(val) => return Ok(val),
                Err(err) if attempt < capped_retries && err.is_retryable() => {
                    let delay = if let CommunityError::RateLimited {
                        retry_after_secs: Some(secs),
                        ..
                    } = &err
                    {
                        Duration::from_secs((*secs).min(MAX_BACKOFF_SECS))
                    } else {
                        let shift = u32::try_from(attempt).unwrap_or(0);
                        let exp_ms = BASE_BACKOFF_MS.saturating_mul(1_u64 << shift);
                        // 确定性微抖动，避免多请求同刻共振同时保持单测可预测。
                        let jitter_ms = u64::try_from((attempt + 1) * 23).unwrap_or(23);
                        Duration::from_millis((exp_ms + jitter_ms).min(MAX_BACKOFF_SECS * 1000))
                    };
                    attempt += 1;
                    tokio::time::sleep(delay).await;
                }
                Err(err) => return Err(err),
            }
        }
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

    // ---- 产品元数据与 OTA 资源发现（cdn-service）----

    /// 获取全部产品元数据目录（`GET /api/v1/products/all`）。
    pub async fn list_products(&self) -> Result<Vec<ProductCatalogEntry>, CommunityError> {
        let label = "GET api/v1/products/all";
        let resp = self
            .send_json_request(self.api_http.get(self.products_all_url()), label)
            .await?;
        decode_envelope_or_direct(resp, label).await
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
        let entries: Vec<OtaReleaseEntry> = decode_envelope_or_direct(resp, label).await?;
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
mod security_tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use reqwest::Method;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::http::current_unix_sec;
    use super::*;

    #[tokio::test]
    async fn authenticated_api_does_not_follow_redirects_or_leak_token_header() {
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
        assert!(CommunityClient::new().is_ok());
        assert!(
            CommunityClient::with_base_urls("http://127.0.0.1:8080", "http://localhost:8081")
                .is_ok()
        );
        assert!(
            CommunityClient::with_base_urls("http://[::1]:8080", "https://api.example.com").is_ok()
        );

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
