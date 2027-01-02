//! 水月雨官方社区桥接核心：会话缓存、登录/注册/登出与预设列表分页。

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mm3a_community::{
    AccountEmailRegisterRequest, AccountLoginRequest, CommunityClient, CommunityClientConfig,
    CommunityPeqBand, CommunityRegion, CredentialStore, PeqConfigType, PeqListQuery, PeqOrderType,
    mask_account_hint,
};
use serde_json::json;

use crate::dto::{
    CommunityAuthMode, CommunityLoginRequest, CommunityPresetPageDto, CommunityPresetRemoteDto,
    CommunityRegionDto, CommunityRegisterRequest, CommunityRegisterResultDto, CommunitySessionDto,
};
use crate::error::CommandError;

const COMMUNITY_DEFAULT_PAGE_SIZE: u32 = 20;
const COMMUNITY_MAX_PAGE_SIZE: u32 = 100;
const COMMUNITY_AVATAR_CACHE_LIMIT: usize = 128;
const COMMUNITY_PROFILE_TIMEOUT: Duration = Duration::from_secs(8);

pub(super) struct CommunityCache {
    /// 每次 login / logout 单调递增，用于丢弃跨会话/跨区的在途慢响应。
    pub(super) auth_epoch: u64,
    pub(super) session: CommunitySessionDto,
    pub(super) presets: Vec<CommunityPresetRemoteDto>,
    pub(super) favorites: Vec<CommunityPresetRemoteDto>,
    /// 按静态 CDN `file` 路径缓存已下载并解析的 PEQ 频段，避免刷新/翻页重复下载。
    pub(super) peq_files: HashMap<String, Vec<CommunityPeqBand>>,
    /// 有界头像缓存（最多 128 条 `key -> data URL` + FIFO 淘汰顺序）。
    pub(super) avatars: HashMap<String, String>,
    avatar_order: VecDeque<String>,
}

pub(super) fn stale_auth_error(action_hint: &str) -> CommandError {
    CommandError::invalid_args(
        format!("社区登录态已变更，已放弃过期的{action_hint}结果，请重试"),
        Some(json!({ "reason": "community_auth_stale" })),
    )
}

impl CommunityCache {
    /// 切换账号、区域或登出时递增代际并无条件清空账号敏感缓存。
    pub(super) fn reset_for_auth_change(&mut self, next_session: CommunitySessionDto) -> u64 {
        self.auth_epoch = self.auth_epoch.saturating_add(1);
        self.favorites.clear();
        self.presets.clear();
        self.session = next_session;
        self.auth_epoch
    }

    pub(super) fn is_auth_current(
        &self,
        epoch_before: u64,
        region_before: CommunityRegionDto,
    ) -> bool {
        self.auth_epoch == epoch_before && self.session.region == region_before
    }

    pub(super) fn insert_avatar(&mut self, key: String, data_url: String) {
        if let Some(slot) = self.avatars.get_mut(&key) {
            *slot = data_url;
            return;
        }
        while self.avatars.len() >= COMMUNITY_AVATAR_CACHE_LIMIT {
            if let Some(oldest) = self.avatar_order.pop_front() {
                self.avatars.remove(&oldest);
            } else {
                self.avatars.clear();
                break;
            }
        }
        self.avatar_order.push_back(key.clone());
        self.avatars.insert(key, data_url);
    }
}

/// 线程安全的水月雨官方社区会话与 PEQ 桥接器。
///
/// 凭据一律交由 `CredentialStore` 托管，内存中仅缓存脱敏 `account_hint` 与过期时间戳。
pub struct CommunityBridge {
    credential_store: Arc<dyn CredentialStore>,
    api_base_override: Option<String>,
    cache: Mutex<CommunityCache>,
    /// 按社区区域缓存复用 HTTP/2 连接池与 TLS 配置（认证客户端在登录/登出时自动重置）。
    auth_clients: Mutex<HashMap<CommunityRegionDto, CommunityClient>>,
    anon_clients: Mutex<HashMap<CommunityRegionDto, CommunityClient>>,
}

impl CommunityBridge {
    pub fn new(credential_store: Arc<dyn CredentialStore>) -> Self {
        Self::with_api_base(credential_store, None)
    }

    pub fn with_api_base(
        credential_store: Arc<dyn CredentialStore>,
        api_base_override: Option<String>,
    ) -> Self {
        Self {
            credential_store,
            api_base_override,
            cache: Mutex::new(CommunityCache {
                auth_epoch: 0,
                session: CommunitySessionDto::default(),
                presets: Vec::new(),
                favorites: Vec::new(),
                peq_files: HashMap::new(),
                avatars: HashMap::new(),
                avatar_order: VecDeque::new(),
            }),
            auth_clients: Mutex::new(HashMap::new()),
            anon_clients: Mutex::new(HashMap::new()),
        }
    }

    pub(super) fn build_client(
        &self,
        region: CommunityRegionDto,
    ) -> Result<CommunityClient, CommandError> {
        if let Ok(guard) = self.auth_clients.lock()
            && let Some(cached) = guard.get(&region)
        {
            return Ok(cached.clone());
        }
        let mut cfg = CommunityClientConfig::for_region(region.to_community_region());
        cfg.credential_store = Some(Arc::clone(&self.credential_store));
        if let Some(base) = &self.api_base_override {
            cfg.community_api_base = Some(base.clone());
            cfg.catalog_api_base = Some(base.clone());
            cfg.cdn_base = Some(base.clone());
        }
        let client = CommunityClient::with_config(cfg)?;
        if let Ok(mut guard) = self.auth_clients.lock() {
            guard.insert(region, client.clone());
        }
        Ok(client)
    }

    /// 构造无需登录的匿名官方资源客户端（复用按区域缓存的 HTTP 连接池与开发/测试覆写基址）。
    pub(crate) fn build_anonymous_client(&self) -> Result<CommunityClient, CommandError> {
        let region = self
            .cache
            .lock()
            .map_or(CommunityRegionDto::Cn, |c| c.session.region);
        if let Ok(guard) = self.anon_clients.lock()
            && let Some(cached) = guard.get(&region)
        {
            return Ok(cached.clone());
        }
        let mut cfg = CommunityClientConfig::for_region(region.to_community_region());
        if let Some(base) = &self.api_base_override {
            cfg.community_api_base = Some(base.clone());
            cfg.catalog_api_base = Some(base.clone());
            cfg.cdn_base = Some(base.clone());
        }
        let client = CommunityClient::with_config(cfg)?;
        if let Ok(mut guard) = self.anon_clients.lock() {
            guard.insert(region, client.clone());
        }
        Ok(client)
    }

    fn clear_auth_clients(&self) {
        if let Ok(mut guard) = self.auth_clients.lock() {
            guard.clear();
        }
    }

    pub(super) fn lock_cache(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, CommunityCache>, CommandError> {
        self.cache
            .lock()
            .map_err(|_| CommandError::internal("社区会话缓存锁已损坏"))
    }

    /// 异步读取缓存会话；未命中时先释放锁，再在 `spawn_blocking` 中访问 OS Keyring 恢复。
    async fn get_cached_session(&self) -> Result<CommunitySessionDto, CommandError> {
        let epoch_before = {
            let cache = self.lock_cache()?;
            if cache.session.signed_in {
                return Ok(cache.session.clone());
            }
            cache.auth_epoch
        };
        let store = Arc::clone(&self.credential_store);
        let restored =
            tokio::task::spawn_blocking(move || restore_session_from_store(store.as_ref()))
                .await
                .map_err(|err| {
                    CommandError::internal(format!("异步恢复社区会话任务异常：{err}"))
                })?;

        let mut cache = self.lock_cache()?;
        if cache.auth_epoch == epoch_before && !cache.session.signed_in && restored.signed_in {
            cache.session = restored;
        }
        Ok(cache.session.clone())
    }

    /// 供冷启动延迟后台任务预热 OS Keychain 社区凭据缓存，避免阻塞启动首帧。
    pub async fn warm_up_session(&self) {
        let _ = self.get_cached_session().await;
    }

    /// 构造已恢复认证会话的客户端，未登录或凭据缺失时统一返回 `community_auth_required`。
    pub(super) async fn require_authenticated_client(
        &self,
        action_hint: &str,
    ) -> Result<(u64, CommunitySessionDto, CommunityClient), CommandError> {
        let session = self.get_cached_session().await?;
        let (epoch_before, region_before) = {
            let cache = self.lock_cache()?;
            if !cache.session.signed_in {
                return Err(CommandError::invalid_args(
                    format!("请先登录水月雨官方社区账号后再执行{action_hint}"),
                    Some(json!({ "reason": "community_auth_required" })),
                ));
            }
            (cache.auth_epoch, cache.session.region)
        };
        let client = self.build_client(session.region)?;
        if client.restore_session().await?.is_none() {
            return Err(CommandError::invalid_args(
                "本地社区登录态已过期，请重新登录水月雨官方社区",
                Some(json!({ "reason": "community_auth_required" })),
            ));
        }
        {
            let cache = self.lock_cache()?;
            if !cache.is_auth_current(epoch_before, region_before) {
                return Err(stale_auth_error(action_hint));
            }
        }
        Ok((epoch_before, session, client))
    }

    pub async fn get_session(&self) -> Result<CommunitySessionDto, CommandError> {
        let mut session = self.get_cached_session().await?;
        if !session.signed_in {
            return Ok(session);
        }
        let (epoch_before, region_before) = {
            let cache = self.lock_cache()?;
            if !cache.session.signed_in {
                return Ok(cache.session.clone());
            }
            (cache.auth_epoch, cache.session.region)
        };
        if let Ok(client) = self.build_client(region_before)
            && matches!(client.restore_session().await, Ok(Some(_)))
        {
            if let Ok(Ok(profile)) =
                tokio::time::timeout(COMMUNITY_PROFILE_TIMEOUT, client.get_account_profile()).await
            {
                if profile.username.is_some() {
                    session.username = profile.username;
                }
                session.nickname = profile.nickname.or(session.nickname).or_else(|| {
                    session
                        .username
                        .clone()
                        .or_else(|| session.account_hint.clone())
                });
                if profile.user_uuid.is_some() {
                    session.user_uuid = profile.user_uuid;
                }
                if profile.email.is_some() {
                    session.email = profile.email;
                }
                if profile.bio.is_some() {
                    session.bio = profile.bio;
                }
                if let Some(pic) = profile.profile_pic {
                    if session.avatar_url.as_deref() != Some(pic.as_str()) {
                        session.avatar_data_url = None;
                    }
                    session.avatar_url = Some(pic);
                }
            }
            if let Some(avatar_url) = session.avatar_url.clone()
                && session.avatar_data_url.is_none()
                && let Ok(data_url) = self.fetch_avatar_with_client(&client, &avatar_url).await
            {
                session.avatar_data_url = Some(data_url);
            }
        }
        let mut cache = self.lock_cache()?;
        if !cache.is_auth_current(epoch_before, region_before) {
            return Ok(cache.session.clone());
        }
        session.favorites_count = session.favorites_count.or(cache.session.favorites_count);
        session.published_count = session.published_count.or(cache.session.published_count);
        cache.session = session.clone();
        Ok(session)
    }

    pub async fn login(
        &self,
        req: CommunityLoginRequest,
    ) -> Result<CommunitySessionDto, CommandError> {
        if req.auth_mode == CommunityAuthMode::Code {
            return Err(CommandError::invalid_args(
                "水月雨官方社区暂未开放独立验证码登录接口，请使用密码登录",
                Some(json!({ "reason": "community_code_login_unsupported", "authMode": "code" })),
            ));
        }
        let (account, secret) = (req.account.trim(), req.secret.trim());
        if account.is_empty() || secret.is_empty() {
            return Err(CommandError::invalid_args(
                "请输入水月雨社区账号以及密码或验证码",
                Some(json!({ "reason": "community_credentials_required" })),
            ));
        }
        let client = self.build_client(req.region)?;
        let outcome = client
            .login_with_profile(&AccountLoginRequest {
                account: account.to_owned(),
                password: secret.to_owned(),
            })
            .await?;
        let hint = mask_account_hint(account);
        let nickname = outcome
            .display_name()
            .map(str::to_owned)
            .or_else(|| Some(hint.clone()));
        let avatar_data_url = match outcome.profile_pic.as_deref() {
            Some(path) => self.fetch_avatar_with_client(&client, path).await.ok(),
            None => None,
        };
        let session = CommunitySessionDto {
            signed_in: true,
            region: req.region,
            account_hint: Some(hint),
            nickname,
            expires_at_epoch_sec: Some(outcome.tokens.expires_at_unix_sec),
            username: outcome.username,
            user_uuid: outcome.user_uuid,
            email: outcome.email,
            bio: None,
            avatar_url: outcome.profile_pic,
            avatar_data_url,
            published_count: None,
            favorites_count: None,
        };
        let mut cache = self.lock_cache()?;
        // 无论脱敏 hint 是否碰撞，每次登录都递增 auth_epoch 并无条件清空旧账号列表与收藏缓存。
        cache.reset_for_auth_change(session.clone());
        drop(cache);
        self.clear_auth_clients();
        Ok(session)
    }

    pub async fn send_email_code(
        &self,
        region: CommunityRegionDto,
        email: &str,
    ) -> Result<(), CommandError> {
        let client = self.build_client(region)?;
        client.send_email_verification_code(email).await?;
        Ok(())
    }

    pub async fn register(
        &self,
        req: CommunityRegisterRequest,
    ) -> Result<CommunityRegisterResultDto, CommandError> {
        let client = self.build_client(req.region)?;
        let validated = AccountEmailRegisterRequest {
            username: req.username,
            email: req.email,
            password: req.password,
            code: req.code,
        }
        .validate()?;
        let _ = client.register_with_email(&validated).await?;
        Ok(CommunityRegisterResultDto {
            region: req.region,
            username: validated.username,
            email_hint: mask_account_hint(&validated.email),
        })
    }

    pub async fn logout(&self) -> Result<CommunitySessionDto, CommandError> {
        let signed_out;
        let current_region;
        let logout_epoch;
        {
            let mut cache = self.lock_cache()?;
            current_region = cache.session.region;
            signed_out = CommunitySessionDto {
                region: current_region,
                ..CommunitySessionDto::default()
            };
            // 先立即递增代际并清空内存会话与列表缓存，防止并发慢请求在远端登出期间复活旧账号。
            logout_epoch = cache.reset_for_auth_change(signed_out.clone());
        }
        if let Ok(client) = self.build_client(current_region) {
            let _ = client.restore_session().await;
            let _ = client.logout().await;
        }
        self.clear_auth_clients();
        // 仅当期间没有发生更新的 login/logout 时在 spawn_blocking 中清理 OS Keyring，避免阻塞异步工作线程或误删新账号凭据。
        if self.lock_cache()?.auth_epoch == logout_epoch {
            let store = Arc::clone(&self.credential_store);
            let _ = tokio::task::spawn_blocking(move || {
                for region in CommunityRegion::ALL {
                    let _ = store.delete(region);
                }
            })
            .await;
        }
        Ok(signed_out)
    }

    pub async fn list_presets(
        &self,
        query: Option<String>,
        tag_id: Option<String>,
        page: Option<u32>,
        page_size: Option<u32>,
        sort: Option<String>,
        featured_only: Option<bool>,
    ) -> Result<CommunityPresetPageDto, CommandError> {
        let (epoch_before, region) = {
            let cache = self.lock_cache()?;
            (cache.auth_epoch, cache.session.region)
        };
        let client = self.build_client(region)?;
        let keyword = query.map(|q| q.trim().to_owned()).filter(|q| !q.is_empty());
        let normalized_tag_id = tag_id
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty());
        let page_index = page.unwrap_or(1).max(1);
        let page_limit = page_size
            .unwrap_or(COMMUNITY_DEFAULT_PAGE_SIZE)
            .clamp(1, COMMUNITY_MAX_PAGE_SIZE);
        let order_type = map_sort_mode_to_order_type(sort.as_deref());
        let config_type = featured_only
            .unwrap_or(false)
            .then_some(PeqConfigType::Star);

        let mut mm3a_query = PeqListQuery::for_mm3a()
            .with_page(page_index, page_limit)
            .with_keyword(keyword.clone())
            .with_order(order_type, true);
        mm3a_query.tag_id.clone_from(&normalized_tag_id);
        mm3a_query.config_type = config_type;
        let mut page_resp = client.list_peq_configs(&mm3a_query).await?;

        if page_resp.list.is_empty() && page_index == 1 && keyword.is_some() {
            let mut fallback = PeqListQuery::default()
                .with_page(page_index, page_limit)
                .with_keyword(keyword)
                .with_order(order_type, true);
            fallback.tag_id = normalized_tag_id;
            fallback.config_type = config_type;
            if let Ok(resp) = client.list_peq_configs(&fallback).await {
                page_resp = resp;
            }
        }

        let raw_list_len = page_resp.list.len();
        let presets = self
            .hydrate_peq_list(&client, &page_resp.list, region, false)
            .await?;
        let total = page_resp.total.max(presets.len() as u64);
        let has_more =
            raw_list_len > 0 && u64::from(page_index).saturating_mul(u64::from(page_limit)) < total;

        {
            let mut cache = self.lock_cache()?;
            if cache.is_auth_current(epoch_before, region) {
                if page_index == 1 {
                    cache.presets.clone_from(&presets);
                } else {
                    let existing: HashSet<String> =
                        cache.presets.iter().map(|item| item.id.clone()).collect();
                    for item in &presets {
                        if !existing.contains(&item.id) {
                            cache.presets.push(item.clone());
                        }
                    }
                }
            }
        }
        Ok(CommunityPresetPageDto {
            items: presets,
            total,
            page: page_index,
            page_size: page_limit,
            has_more,
        })
    }

    #[cfg(test)]
    pub(crate) fn debug_cache_snapshot(&self) -> (u64, CommunitySessionDto, usize, usize) {
        let cache = self.cache.lock().expect("community cache lock");
        (
            cache.auth_epoch,
            cache.session.clone(),
            cache.presets.len(),
            cache.favorites.len(),
        )
    }
}

fn map_sort_mode_to_order_type(sort: Option<&str>) -> PeqOrderType {
    match sort.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("likes" | "like") => PeqOrderType::Like,
        Some("favorites" | "favorite") => PeqOrderType::Favorite,
        Some("comments" | "comment") => PeqOrderType::Comment,
        Some("recommended" | "rating") => PeqOrderType::Rating,
        _ => PeqOrderType::Download,
    }
}

fn restore_session_from_store(store: &dyn CredentialStore) -> CommunitySessionDto {
    let Ok(regions) = store.list_regions() else {
        return CommunitySessionDto::default();
    };
    for region in regions {
        if let Ok(Some(creds)) = store.load(region) {
            let nickname = creds.nickname.or_else(|| creds.account_hint.clone());
            return CommunitySessionDto {
                signed_in: true,
                region: CommunityRegionDto::from_community_region(creds.region),
                account_hint: creds.account_hint,
                nickname,
                expires_at_epoch_sec: Some(creds.tokens.expires_at_unix_sec),
                username: None,
                user_uuid: creds.user_uuid,
                email: creds.email,
                bio: None,
                avatar_url: creds.avatar_path,
                avatar_data_url: None,
                published_count: None,
                favorites_count: None,
            };
        }
    }
    CommunitySessionDto::default()
}
