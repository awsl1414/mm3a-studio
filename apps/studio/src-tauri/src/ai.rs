//! Tauri 宿主侧 AI 多模型中心运行时状态管理（L2 结构化配置 + L4 纵深隔离密钥）。
//!
//! 安全隔离约束：
//! - 本模块不依赖、不持有任何硬件 HID/BLE/OTA/Flash 写入控制器；
//! - 非敏感多模型配置（`enabled`、`activeProfileId`、脱敏 `profiles` 元数据、`featureBindings`、功能开关）
//!   持久化于 L2 SQLite `app_kv_state`（`namespace = "ai"`, `key = "ai.providers_config"`），物理上不含 `apiKey` 字段；
//! - 全部明文 API Key 由 L4 `LayeredAiSecretStore` 管理：桌面端优先写入系统钥匙串（OS Keyring），
//!   仅在无头/CI/系统钥匙串不可用时受控回退至 `config_dir/ai-secrets.json`（Unix 目录 `0o700`、文件 `0o600`、
//!   临时文件 + `sync_all` + 原子重命名）；绝不写入 SQLite、绝不进导出 JSON、IPC 永不返回明文。

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use mm3a_ai::{
    AI_CONFIG_SCHEMA_VERSION, AiConfig, AiConnectionTestResult, AiDiagnosticAdvice,
    AiDiagnosticRequest, AiError, AiFeatureBindings, AiImportProfilesResult, AiMascotReply,
    AiMascotRequest, AiModelDiscoveryResult, AiModelProfile, AiOrchestrator, AiPeqRequest,
    AiPeqSuggestion, AiProviderKind, AiSecretKey, AiSecretStorageBackend, FetchAiModelsRequest,
    REDACTED_API_KEY, SaveAiConfigRequest, TestAiConnectionRequest, UpsertAiProfileRequest,
};
use mm3a_community::KeyringBackend;
#[cfg(test)]
use mm3a_community::UnavailableKeyringBackend;
use mm3a_storage::{KvNamespace, StorageEngine, now_unix_ms};
use serde::{Deserialize, Serialize};
use serde_json::json;
use zeroize::Zeroize;

use crate::dto::AiStatusDto;
use crate::error::CommandError;

/// L4 系统钥匙串中 AI 密钥条目的默认服务名。
pub const AI_KEYRING_SERVICE_NAME: &str = "tech.moondroplab.mm3a-studio.ai";
/// L4 系统钥匙串中 AI 密钥集合的账户名（单条目聚合存储，避免多配置反复触发系统授权弹窗）。
pub const AI_KEYRING_ACCOUNT_NAME: &str = "providers-v1";
/// L4 隔离回退明文密钥文件名（仅当系统钥匙串不可用时启用，Unix 严格 `0o600`）。
pub const AI_SECRETS_FILE_NAME: &str = "ai-secrets.json";
/// L2 SQLite `app_kv_state` 存储非敏感多模型配置的键名。
pub const AI_PROVIDERS_KV_KEY: &str = "ai.providers_config";
/// L4 密钥文件格式版本号。
const AI_SECRETS_SCHEMA_VERSION: u32 = 1;
static AI_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 写入 L2 SQLite 的单条脱敏模型配置元数据（物理上不包含任何 `api_key` 字段）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedAiProfileMeta {
    id: String,
    name: String,
    provider_kind: AiProviderKind,
    base_url: String,
    model: String,
    #[serde(default)]
    available_models: Vec<String>,
    timeout_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_test_ok: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_latency_ms: Option<u64>,
}

impl PersistedAiProfileMeta {
    fn from_profile(profile: &AiModelProfile) -> Self {
        Self {
            id: profile.id.clone(),
            name: profile.name.clone(),
            provider_kind: profile.provider_kind,
            base_url: profile.base_url.clone(),
            model: profile.model.clone(),
            available_models: profile.available_models.clone(),
            timeout_ms: profile.timeout_ms,
            last_test_ok: profile.last_test_ok,
            last_latency_ms: profile.last_latency_ms,
        }
    }

    fn into_profile(self, api_key: Option<String>) -> AiModelProfile {
        AiModelProfile {
            id: self.id,
            name: self.name,
            provider_kind: self.provider_kind,
            base_url: self.base_url,
            model: self.model,
            available_models: self.available_models,
            api_key: api_key.map_or_else(AiSecretKey::default, AiSecretKey::new),
            timeout_ms: self.timeout_ms,
            last_test_ok: self.last_test_ok,
            last_latency_ms: self.last_latency_ms,
        }
    }
}

/// 写入 L2 SQLite `app_kv_state` 的非敏感多模型配置载荷。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedAiProvidersConfig {
    schema_version: u32,
    enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_profile_id: Option<String>,
    #[serde(default)]
    profiles: Vec<PersistedAiProfileMeta>,
    #[serde(default)]
    feature_bindings: AiFeatureBindings,
    enable_mascot_chat: bool,
    enable_peq_assistant: bool,
    enable_diagnostics: bool,
}

impl PersistedAiProvidersConfig {
    fn from_config(cfg: &AiConfig) -> Self {
        Self {
            schema_version: AI_CONFIG_SCHEMA_VERSION,
            enabled: cfg.enabled,
            active_profile_id: cfg.active_profile_id.clone(),
            profiles: cfg
                .profiles
                .iter()
                .map(PersistedAiProfileMeta::from_profile)
                .collect(),
            feature_bindings: cfg.feature_bindings.clone(),
            enable_mascot_chat: cfg.enable_mascot_chat,
            enable_peq_assistant: cfg.enable_peq_assistant,
            enable_diagnostics: cfg.enable_diagnostics,
        }
    }

    fn into_config(self, secrets: &mut BTreeMap<String, String>) -> AiConfig {
        let profiles = self
            .profiles
            .into_iter()
            .map(|meta| {
                let key = secrets.remove(&meta.id);
                meta.into_profile(key)
            })
            .collect();
        // 清理未匹配的残留明文键，避免长期滞留堆内存。
        for value in secrets.values_mut() {
            value.zeroize();
        }
        secrets.clear();
        AiConfig {
            enabled: self.enabled,
            active_profile_id: self.active_profile_id,
            profiles,
            feature_bindings: self.feature_bindings,
            enable_mascot_chat: self.enable_mascot_chat,
            enable_peq_assistant: self.enable_peq_assistant,
            enable_diagnostics: self.enable_diagnostics,
        }
    }
}

/// L4 隔离密钥集合载荷（手动脱敏 `Debug`，Drop 时主动清零堆内存）。
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedAiSecretsFile {
    schema_version: u32,
    #[serde(default)]
    api_keys: BTreeMap<String, String>,
}

impl Drop for PersistedAiSecretsFile {
    fn drop(&mut self) {
        for value in self.api_keys.values_mut() {
            value.zeroize();
        }
    }
}

impl fmt::Debug for PersistedAiSecretsFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let masked: BTreeMap<&str, &str> = self
            .api_keys
            .keys()
            .map(|id| (id.as_str(), REDACTED_API_KEY))
            .collect();
        f.debug_struct("PersistedAiSecretsFile")
            .field("schema_version", &self.schema_version)
            .field("api_keys", &masked)
            .finish()
    }
}

impl PersistedAiSecretsFile {
    fn from_config(cfg: &AiConfig) -> Self {
        let mut api_keys = BTreeMap::new();
        for profile in &cfg.profiles {
            if !profile.api_key.is_empty() {
                api_keys.insert(profile.id.clone(), profile.api_key.expose().to_owned());
            }
        }
        Self {
            schema_version: AI_SECRETS_SCHEMA_VERSION,
            api_keys,
        }
    }
}

/// L4 分层 AI 密钥存储：桌面端优先系统钥匙串（OS Keyring），不可用时受控回退至 `0o600` 隔离文件。
struct LayeredAiSecretStore {
    keyring: Arc<dyn KeyringBackend>,
    fallback_path: Option<PathBuf>,
    active_backend: RwLock<AiSecretStorageBackend>,
}

impl fmt::Debug for LayeredAiSecretStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayeredAiSecretStore")
            .field("keyring_backend", &self.keyring.name())
            .field("keyring_available", &self.keyring.is_available())
            .field("fallback_path", &self.fallback_path)
            .field("active_backend", &self.active_backend())
            .finish()
    }
}

impl LayeredAiSecretStore {
    fn new(keyring: Arc<dyn KeyringBackend>, fallback_path: Option<PathBuf>) -> Self {
        let initial_backend = if keyring.is_available() {
            AiSecretStorageBackend::OsKeyring
        } else {
            AiSecretStorageBackend::IsolatedFile
        };
        Self {
            keyring,
            fallback_path,
            active_backend: RwLock::new(initial_backend),
        }
    }

    fn active_backend(&self) -> AiSecretStorageBackend {
        *self
            .active_backend
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn set_active_backend(&self, backend: AiSecretStorageBackend) {
        let mut guard = self
            .active_backend
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = backend;
    }

    fn load(&self) -> Result<BTreeMap<String, String>, String> {
        if self.keyring.is_available() {
            match self
                .keyring
                .get_secret(AI_KEYRING_SERVICE_NAME, AI_KEYRING_ACCOUNT_NAME)
            {
                Ok(Some(mut raw)) => {
                    let parsed = parse_secrets_json(raw.as_bytes());
                    raw.zeroize();
                    let map = parsed?;
                    self.set_active_backend(AiSecretStorageBackend::OsKeyring);
                    return Ok(map);
                }
                Ok(None) => {
                    if let Some(path) = self.fallback_path.as_deref() {
                        let fallback_map = read_secrets_file(path)?;
                        if !fallback_map.is_empty() {
                            // 诚实报告当前密钥仍来源于回退文件，直到下次写入迁移进系统钥匙串。
                            self.set_active_backend(AiSecretStorageBackend::IsolatedFile);
                            return Ok(fallback_map);
                        }
                    }
                    self.set_active_backend(AiSecretStorageBackend::OsKeyring);
                    return Ok(BTreeMap::new());
                }
                Err(err) => {
                    eprintln!("读取系统钥匙串中的 AI 密钥失败，回退至受限隔离文件：{err}");
                    self.set_active_backend(AiSecretStorageBackend::IsolatedFile);
                }
            }
        } else {
            self.set_active_backend(AiSecretStorageBackend::IsolatedFile);
        }

        match self.fallback_path.as_deref() {
            Some(path) => read_secrets_file(path),
            None => Ok(BTreeMap::new()),
        }
    }

    fn save(&self, cfg: &AiConfig) -> Result<(), CommandError> {
        let payload = PersistedAiSecretsFile::from_config(cfg);

        if payload.api_keys.is_empty() {
            // 清空密钥或删除最后一条带密钥的配置时，同步清理系统钥匙串与回退文件。
            let mut keyring_ok = false;
            if self.keyring.is_available() {
                match self
                    .keyring
                    .delete_secret(AI_KEYRING_SERVICE_NAME, AI_KEYRING_ACCOUNT_NAME)
                {
                    Ok(()) => keyring_ok = true,
                    Err(err) => {
                        eprintln!("清理系统钥匙串 AI 密钥条目失败：{err}");
                    }
                }
            }
            if let Some(path) = self.fallback_path.as_deref() {
                remove_file_if_exists(path)?;
            }
            self.set_active_backend(if keyring_ok {
                AiSecretStorageBackend::OsKeyring
            } else {
                AiSecretStorageBackend::IsolatedFile
            });
            return Ok(());
        }

        let mut encoded = serde_json::to_string_pretty(&payload)
            .map_err(|err| CommandError::internal(format!("序列化 AI 密钥载荷失败：{err}")))?;

        if self.keyring.is_available() {
            match self.keyring.set_secret(
                AI_KEYRING_SERVICE_NAME,
                AI_KEYRING_ACCOUNT_NAME,
                &encoded,
            ) {
                Ok(()) => {
                    encoded.zeroize();
                    // 写入系统钥匙串成功后立即删除遗留的回退文件，避免磁盘留存明文副本。
                    if let Some(path) = self.fallback_path.as_deref() {
                        remove_file_if_exists(path)?;
                    }
                    self.set_active_backend(AiSecretStorageBackend::OsKeyring);
                    return Ok(());
                }
                Err(err) => {
                    eprintln!("写入系统钥匙串失败，受控回退至 0o600 隔离文件：{err}");
                }
            }
        }

        let write_result = if let Some(path) = self.fallback_path.as_deref() {
            write_secrets_bytes_atomic(path, encoded.as_bytes())
        } else {
            Ok(())
        };
        encoded.zeroize();
        write_result?;
        self.set_active_backend(AiSecretStorageBackend::IsolatedFile);
        Ok(())
    }
}

/// 宿主侧 AI 多模型中心运行时状态容器（L2 SQLite 配置 + L4 分层隔离密钥）。
pub struct AiRuntimeState {
    orchestrator: AiOrchestrator,
    storage: Arc<StorageEngine>,
    secret_store: Arc<LayeredAiSecretStore>,
    io_lock: Arc<Mutex<()>>,
    load_lock: tokio::sync::Mutex<()>,
    loaded: AtomicBool,
}

impl fmt::Debug for AiRuntimeState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AiRuntimeState")
            .field("orchestrator", &self.orchestrator)
            .field("secret_store", &self.secret_store)
            .field("loaded", &self.loaded.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}

impl AiRuntimeState {
    /// 以受限隔离文件后端创建运行时状态（单测便捷入口，不触碰本机系统钥匙串）。
    #[cfg(test)]
    pub fn new(storage: Arc<StorageEngine>, secrets_path: Option<PathBuf>) -> Self {
        Self::new_with_keyring(storage, Arc::new(UnavailableKeyringBackend), secrets_path)
    }

    /// 以可注入系统钥匙串 + 受限回退文件创建运行时状态（立即同步载入，供测试与需要即时就绪的场景使用）。
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn new_with_keyring(
        storage: Arc<StorageEngine>,
        keyring: Arc<dyn KeyringBackend>,
        fallback_secrets_path: Option<PathBuf>,
    ) -> Self {
        let secret_store = Arc::new(LayeredAiSecretStore::new(keyring, fallback_secrets_path));
        let initial_cfg = load_split_config(&storage, &secret_store).unwrap_or_else(|err| {
            eprintln!("读取 AI 配置失败，回退至默认离线规则引擎：{err}");
            AiConfig::default()
        });

        Self {
            orchestrator: AiOrchestrator::new(initial_cfg),
            storage,
            secret_store,
            io_lock: Arc::new(Mutex::new(())),
            load_lock: tokio::sync::Mutex::new(()),
            loaded: AtomicBool::new(true),
        }
    }

    /// 懒加载构造入口：冷启动期间不触碰 SQLite 与 OS Keychain，由后台延迟预热或首次异步访问时按需加载。
    pub fn new_lazy_with_keyring(
        storage: Arc<StorageEngine>,
        keyring: Arc<dyn KeyringBackend>,
        fallback_secrets_path: Option<PathBuf>,
    ) -> Self {
        let secret_store = Arc::new(LayeredAiSecretStore::new(keyring, fallback_secrets_path));
        Self {
            orchestrator: AiOrchestrator::new(AiConfig::default()),
            storage,
            secret_store,
            io_lock: Arc::new(Mutex::new(())),
            load_lock: tokio::sync::Mutex::new(()),
            loaded: AtomicBool::new(false),
        }
    }

    fn decorate_status(&self, mut status: AiStatusDto) -> AiStatusDto {
        status.secret_storage_backend = self.secret_store.active_backend();
        status
    }

    /// 确保 L2 SQLite 与 L4 密钥库已完成异步载入（`spawn_blocking` 卸载，绝不阻塞主线程或 Tokio worker）。
    pub async fn ensure_loaded_async(&self) {
        if self.loaded.load(Ordering::Acquire) {
            return;
        }
        let _guard = self.load_lock.lock().await;
        if self.loaded.load(Ordering::Acquire) {
            return;
        }
        let storage = Arc::clone(&self.storage);
        let secret_store = Arc::clone(&self.secret_store);
        let io_lock = Arc::clone(&self.io_lock);
        let loaded = tokio::task::spawn_blocking(move || {
            let _io_guard = io_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            load_split_config(&storage, &secret_store)
        })
        .await;
        match loaded {
            Ok(Ok(cfg)) => {
                if let Err(err) = self.orchestrator.update_config(cfg) {
                    eprintln!("更新 AI 运行时配置失败，保持默认离线规则引擎：{err}");
                }
            }
            Ok(Err(err)) => {
                eprintln!("异步读取 AI 配置失败，保持默认离线规则引擎：{err}");
            }
            Err(err) => {
                eprintln!("异步载入 AI 配置任务异常：{err}");
            }
        }
        self.loaded.store(true, Ordering::Release);
    }

    /// 供冷启动延迟后台任务预热 OS Keychain 与 L2 AI 配置，避免首帧等待系统钥匙串响应。
    pub async fn warm_up_async(&self) {
        self.ensure_loaded_async().await;
    }

    pub fn status(&self) -> AiStatusDto {
        self.decorate_status(self.orchestrator.status())
    }

    pub async fn status_async(&self) -> AiStatusDto {
        self.ensure_loaded_async().await;
        self.status()
    }

    /// 整库备份导入后重新从 L2 SQLite 刷新非敏感配置，同时保留 L4 本地密钥映射（异步卸载阻塞 I/O）。
    pub async fn reload_from_storage_async(&self) -> Result<AiStatusDto, CommandError> {
        let storage = Arc::clone(&self.storage);
        let secret_store = Arc::clone(&self.secret_store);
        let io_lock = Arc::clone(&self.io_lock);
        let loaded = tokio::task::spawn_blocking(move || {
            let _guard = io_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            load_split_config(&storage, &secret_store)
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步重载 AI 配置任务异常：{err}")))?
        .map_err(|msg| CommandError::internal(format!("重新加载 AI 配置失败：{msg}")))?;
        let status = self
            .orchestrator
            .update_config(loaded)
            .map_err(ai_error_to_command_error)?;
        self.loaded.store(true, Ordering::Release);
        Ok(self.decorate_status(status))
    }

    pub async fn save_config_async(
        &self,
        req: SaveAiConfigRequest,
    ) -> Result<AiStatusDto, CommandError> {
        self.ensure_loaded_async().await;
        let status = self
            .orchestrator
            .save_hub_settings(req)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_async().await?;
        Ok(self.decorate_status(status))
    }

    pub async fn upsert_profile_async(
        &self,
        req: UpsertAiProfileRequest,
    ) -> Result<AiStatusDto, CommandError> {
        self.ensure_loaded_async().await;
        let status = self
            .orchestrator
            .upsert_profile(req)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_async().await?;
        Ok(self.decorate_status(status))
    }

    pub async fn delete_profile_async(
        &self,
        profile_id: &str,
    ) -> Result<AiStatusDto, CommandError> {
        self.ensure_loaded_async().await;
        let status = self
            .orchestrator
            .delete_profile(profile_id)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_async().await?;
        Ok(self.decorate_status(status))
    }

    pub async fn duplicate_profile_async(
        &self,
        profile_id: &str,
    ) -> Result<AiStatusDto, CommandError> {
        self.ensure_loaded_async().await;
        let status = self
            .orchestrator
            .duplicate_profile(profile_id)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_async().await?;
        Ok(self.decorate_status(status))
    }

    pub async fn activate_profile_async(
        &self,
        profile_id: Option<&str>,
        model: Option<&str>,
    ) -> Result<AiStatusDto, CommandError> {
        self.ensure_loaded_async().await;
        let status = self
            .orchestrator
            .activate_profile(profile_id, model)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_async().await?;
        Ok(self.decorate_status(status))
    }

    pub async fn export_profiles_json_async(&self) -> Result<String, CommandError> {
        self.ensure_loaded_async().await;
        self.orchestrator
            .export_profiles_json()
            .map_err(ai_error_to_command_error)
    }

    pub async fn import_profiles_json_async(
        &self,
        json_text: &str,
    ) -> Result<AiImportProfilesResult, CommandError> {
        self.ensure_loaded_async().await;
        let mut result = self
            .orchestrator
            .import_profiles_json(json_text)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_async().await?;
        result.status = self.decorate_status(result.status);
        Ok(result)
    }

    #[cfg(test)]
    pub fn save_config(&self, req: SaveAiConfigRequest) -> Result<AiStatusDto, CommandError> {
        let status = self
            .orchestrator
            .save_hub_settings(req)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_blocking()?;
        Ok(self.decorate_status(status))
    }

    #[cfg(test)]
    pub fn upsert_profile(&self, req: UpsertAiProfileRequest) -> Result<AiStatusDto, CommandError> {
        let status = self
            .orchestrator
            .upsert_profile(req)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_blocking()?;
        Ok(self.decorate_status(status))
    }

    #[cfg(test)]
    pub fn delete_profile(&self, profile_id: &str) -> Result<AiStatusDto, CommandError> {
        let status = self
            .orchestrator
            .delete_profile(profile_id)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_blocking()?;
        Ok(self.decorate_status(status))
    }

    #[cfg(test)]
    pub fn duplicate_profile(&self, profile_id: &str) -> Result<AiStatusDto, CommandError> {
        let status = self
            .orchestrator
            .duplicate_profile(profile_id)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_blocking()?;
        Ok(self.decorate_status(status))
    }

    #[cfg(test)]
    pub fn activate_profile(
        &self,
        profile_id: Option<&str>,
        model: Option<&str>,
    ) -> Result<AiStatusDto, CommandError> {
        let status = self
            .orchestrator
            .activate_profile(profile_id, model)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_blocking()?;
        Ok(self.decorate_status(status))
    }

    #[cfg(test)]
    pub fn export_profiles_json(&self) -> Result<String, CommandError> {
        self.orchestrator
            .export_profiles_json()
            .map_err(ai_error_to_command_error)
    }

    #[cfg(test)]
    pub fn import_profiles_json(
        &self,
        json_text: &str,
    ) -> Result<AiImportProfilesResult, CommandError> {
        let mut result = self
            .orchestrator
            .import_profiles_json(json_text)
            .map_err(ai_error_to_command_error)?;
        self.persist_current_blocking()?;
        result.status = self.decorate_status(result.status);
        Ok(result)
    }

    pub async fn test_connection(
        &self,
        req: Option<&TestAiConnectionRequest>,
    ) -> Result<(AiConnectionTestResult, Option<AiStatusDto>), CommandError> {
        self.ensure_loaded_async().await;
        match self.orchestrator.test_connection_with(req).await {
            Ok((res, updated_status)) => {
                if updated_status.is_some() {
                    self.persist_current_async().await?;
                }
                Ok((res, updated_status.map(|s| self.decorate_status(s))))
            }
            Err(err) => {
                if req.and_then(|r| r.draft.as_ref()).is_none() {
                    let _ = self.persist_current_async().await;
                }
                Err(ai_error_to_command_error(err))
            }
        }
    }

    pub async fn fetch_provider_models(
        &self,
        req: &FetchAiModelsRequest,
    ) -> Result<AiModelDiscoveryResult, CommandError> {
        self.ensure_loaded_async().await;
        self.orchestrator
            .fetch_provider_models(req)
            .await
            .map_err(ai_error_to_command_error)
    }

    pub async fn mascot_interact(
        &self,
        req: &AiMascotRequest,
    ) -> Result<AiMascotReply, CommandError> {
        self.ensure_loaded_async().await;
        self.orchestrator
            .mascot_interact(req)
            .await
            .map_err(ai_error_to_command_error)
    }

    pub async fn suggest_peq(&self, req: &AiPeqRequest) -> Result<AiPeqSuggestion, CommandError> {
        self.ensure_loaded_async().await;
        self.orchestrator
            .suggest_peq(req)
            .await
            .map_err(ai_error_to_command_error)
    }

    pub async fn diagnose_issue(
        &self,
        req: &AiDiagnosticRequest,
    ) -> Result<AiDiagnosticAdvice, CommandError> {
        self.ensure_loaded_async().await;
        self.orchestrator
            .diagnose_issue(req)
            .await
            .map_err(ai_error_to_command_error)
    }

    async fn persist_current_async(&self) -> Result<(), CommandError> {
        let cfg = self.orchestrator.config();
        let storage = Arc::clone(&self.storage);
        let secret_store = Arc::clone(&self.secret_store);
        let io_lock = Arc::clone(&self.io_lock);
        tokio::task::spawn_blocking(move || {
            persist_config_blocking(&cfg, &storage, &secret_store, &io_lock)
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步持久化 AI 配置任务异常：{err}")))?
    }

    #[cfg(test)]
    fn persist_current_blocking(&self) -> Result<(), CommandError> {
        let cfg = self.orchestrator.config();
        persist_config_blocking(&cfg, &self.storage, &self.secret_store, &self.io_lock)
    }
}

fn persist_config_blocking(
    cfg: &AiConfig,
    storage: &StorageEngine,
    secret_store: &LayeredAiSecretStore,
    io_lock: &Mutex<()>,
) -> Result<(), CommandError> {
    let _guard = io_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    // 1. L2 SQLite：仅写入严格脱敏的非敏感元数据，绝不接触明文 API Key。
    let providers_payload = PersistedAiProvidersConfig::from_config(cfg);
    let value = serde_json::to_value(&providers_payload)
        .map_err(|err| CommandError::internal(format!("序列化 AI 配置失败：{err}")))?;
    storage.set_kv(AI_PROVIDERS_KV_KEY, KvNamespace::Ai, &value, now_unix_ms())?;

    // 2. L4 纵深隔离密钥存储：优先系统钥匙串，不可用时回退至 `config_dir/ai-secrets.json`（0o600）。
    secret_store.save(cfg)?;
    Ok(())
}

/// 将 `mm3a_ai::AiError` 映射为前端可识别的结构化 `CommandError`（绝不暴露明文 API Key）。
pub fn ai_error_to_command_error(err: AiError) -> CommandError {
    let message = err.to_string();
    match err {
        AiError::Disabled { capability } => CommandError::invalid_args(
            message,
            Some(json!({
                "reason": "ai_capability_disabled",
                "capability": capability,
            })),
        ),
        AiError::InvalidConfig { field, reason } => CommandError::invalid_args(
            message,
            Some(json!({
                "reason": "ai_invalid_config",
                "field": field,
                "detail": reason,
            })),
        ),
        AiError::ApiKeyMissing { provider } => CommandError::invalid_args(
            message,
            Some(json!({
                "reason": "ai_api_key_missing",
                "provider": provider,
            })),
        ),
        AiError::Timeout { timeout_ms } => CommandError::transport_io(
            message,
            Some(json!({
                "reason": "ai_timeout",
                "timeoutMs": timeout_ms,
            })),
        ),
        AiError::Transport { .. } => CommandError::transport_io(
            message,
            Some(json!({
                "reason": "ai_transport_error",
            })),
        ),
        AiError::HttpStatus { status, .. } => CommandError::protocol_error(
            message,
            Some(json!({
                "reason": "ai_http_status",
                "status": status,
            })),
        ),
        AiError::ProtocolDecode { .. } => CommandError::protocol_error(
            message,
            Some(json!({
                "reason": "ai_protocol_decode",
            })),
        ),
        AiError::GuardRejected { reason } => CommandError::protocol_error(
            message,
            Some(json!({
                "reason": "ai_guard_rejected",
                "detail": reason,
            })),
        ),
        AiError::ClientFeatureDisabled | AiError::ClientBuild { .. } => {
            CommandError::internal(message)
        }
    }
}

fn load_split_config(
    storage: &StorageEngine,
    secret_store: &LayeredAiSecretStore,
) -> Result<AiConfig, String> {
    let entry = storage
        .get_kv(AI_PROVIDERS_KV_KEY)
        .map_err(|err| format!("读取 L2 AI 配置失败：{err}"))?;
    let Some(entry) = entry else {
        // 即使尚未配置模型，也同步探测钥匙串可用状态以诚实上报 `secretStorageBackend`。
        let _ = secret_store.load();
        return Ok(AiConfig::default());
    };

    let persisted: PersistedAiProvidersConfig =
        serde_json::from_value(entry.value).map_err(|err| format!("解析 L2 AI 配置失败：{err}"))?;
    if persisted.schema_version != AI_CONFIG_SCHEMA_VERSION {
        return Err(format!(
            "不支持的 AI 配置版本号 {}（期望 {AI_CONFIG_SCHEMA_VERSION}）",
            persisted.schema_version
        ));
    }

    let mut secrets = secret_store.load()?;
    let mut cfg = persisted.into_config(&mut secrets);
    cfg.normalize();
    cfg.validate_for_save().map_err(|err| err.to_string())?;
    Ok(cfg)
}

fn parse_secrets_json(raw: &[u8]) -> Result<BTreeMap<String, String>, String> {
    let mut parsed: PersistedAiSecretsFile =
        serde_json::from_slice(raw).map_err(|err| format!("AI 密钥文件 JSON 格式损坏：{err}"))?;
    if parsed.schema_version != AI_SECRETS_SCHEMA_VERSION {
        return Err(format!(
            "不支持的 AI 密钥文件版本号 {}（期望 {AI_SECRETS_SCHEMA_VERSION}）",
            parsed.schema_version
        ));
    }
    Ok(std::mem::take(&mut parsed.api_keys))
}

fn read_secrets_file(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut raw = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(err) => return Err(format!("读取 AI 密钥文件失败：{err}")),
    };
    let res = parse_secrets_json(&raw);
    raw.zeroize();
    res
}

fn remove_file_if_exists(path: &Path) -> Result<(), CommandError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(CommandError::internal(format!(
            "清理 AI 回退密钥文件失败：{err}"
        ))),
    }
}

fn write_secrets_bytes_atomic(path: &Path, encoded: &[u8]) -> Result<(), CommandError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| CommandError::internal(format!("创建 AI 密钥目录失败：{err}")))?;
        enforce_dir_permissions_0700(parent)?;
    }

    let seq = AI_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        ".{}.{}.{seq}.tmp",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(AI_SECRETS_FILE_NAME),
        std::process::id(),
    );
    let tmp_path = path.with_file_name(tmp_name);

    let write_res = (|| -> std::io::Result<()> {
        let mut file = open_restricted_temp_file(&tmp_path)?;
        file.write_all(encoded)?;
        file.sync_all()?;
        enforce_file_permissions_0600(&tmp_path)?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(CommandError::internal(format!(
            "写入 AI 密钥临时文件失败：{err}"
        )));
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(CommandError::internal(format!(
            "原子替换 AI 密钥文件失败：{err}"
        )));
    }
    enforce_file_permissions_0600(path)
        .map_err(|err| CommandError::internal(format!("收紧 AI 密钥文件权限失败：{err}")))?;
    Ok(())
}

#[cfg(unix)]
fn open_restricted_temp_file(path: &Path) -> std::io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;

    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn open_restricted_temp_file(path: &Path) -> std::io::Result<fs::File> {
    OpenOptions::new().create_new(true).write(true).open(path)
}

#[cfg(unix)]
fn enforce_dir_permissions_0700(dir: &Path) -> Result<(), CommandError> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .map_err(|err| CommandError::internal(format!("收紧 AI 密钥目录权限失败：{err}")))
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn enforce_dir_permissions_0700(_dir: &Path) -> Result<(), CommandError> {
    Ok(())
}

#[cfg(unix)]
fn enforce_file_permissions_0600(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn enforce_file_permissions_0600(_path: &Path) -> std::io::Result<()> {
    Ok(())
}
