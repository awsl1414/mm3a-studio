//! 社区账号安全凭据存储抽象与多后端实现。
//!
//! 设计约束：
//! - 与普通偏好文件（`StudioPreferences`）物理隔离，默认落盘文件名固定为 `community-credentials.json`；
//! - Unix 平台强制设置目录权限 `0o700` 与文件权限 `0o600`，并通过同目录临时文件 + `sync_all()` + 原子 `rename` 防撕裂；
//! - 所有凭据结构体实现脱敏 `Debug`，严禁在日志、报错或 `Debug` 输出中泄露明文 Token 或密码；
//! - 提供 `KeyringBackend` / `SystemKeyringBridge` + `LayeredCredentialStore`，在桌面/移动端可零侵入接入系统凭据库，
//!   同时在无系统 Keyring 的 Headless Linux / CI 环境安全回退至 `0o600` 隔离文件。

use std::collections::BTreeMap;
use std::fmt;
#[cfg(unix)]
use std::fs::File;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::auth::AccountSessionTokens;
use crate::error::CommunityError;
use crate::region::CommunityRegion;

/// 独立隔离凭据文件名（与普通 `StudioPreferences` 分离）。
pub const CREDENTIALS_FILE_NAME: &str = "community-credentials.json";
/// 隔离凭据文件格式版本号。
pub const CREDENTIALS_FILE_SCHEMA_VERSION: u32 = 1;
/// 系统 Keyring 默认服务名。
pub const KEYRING_SERVICE_NAME: &str = "tech.moondroplab.mm3a-studio.community";
/// 临时文件序号，避免同进程并发写入发生文件名冲突。
static TEMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

/// 按区域隔离持久化的社区账号会话凭据。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StoredRegionCredentials {
    pub region: CommunityRegion,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_path: Option<String>,
    pub tokens: AccountSessionTokens,
    pub saved_at_unix_sec: u64,
}

impl StoredRegionCredentials {
    /// 以当前系统 Unix 时间戳构造待持久化凭据记录。
    pub fn new(
        region: CommunityRegion,
        account_hint: Option<String>,
        tokens: AccountSessionTokens,
    ) -> Self {
        Self::with_nickname(region, account_hint, None, tokens)
    }

    /// 以当前系统 Unix 时间戳构造包含展示昵称的待持久化凭据记录。
    pub fn with_nickname(
        region: CommunityRegion,
        account_hint: Option<String>,
        nickname: Option<String>,
        tokens: AccountSessionTokens,
    ) -> Self {
        Self::with_profile(region, account_hint, nickname, None, None, None, tokens)
    }

    /// 以当前系统 Unix 时间戳构造包含完整账号资料元数据的待持久化凭据记录。
    pub fn with_profile(
        region: CommunityRegion,
        account_hint: Option<String>,
        nickname: Option<String>,
        user_uuid: Option<String>,
        email: Option<String>,
        avatar_path: Option<String>,
        tokens: AccountSessionTokens,
    ) -> Self {
        Self {
            region,
            account_hint,
            nickname,
            user_uuid,
            email,
            avatar_path,
            tokens,
            saved_at_unix_sec: current_unix_sec(),
        }
    }
}

impl fmt::Debug for StoredRegionCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // AccountSessionTokens::fmt 已对 access_token/refresh_token 输出 [REDACTED]。
        let masked_email = self.email.as_deref().map(mask_account_hint);
        f.debug_struct("StoredRegionCredentials")
            .field("region", &self.region)
            .field("account_hint", &self.account_hint)
            .field("nickname", &self.nickname)
            .field("user_uuid", &self.user_uuid)
            .field("email", &masked_email)
            .field("avatar_path", &self.avatar_path)
            .field("tokens", &self.tokens)
            .field("saved_at_unix_sec", &self.saved_at_unix_sec)
            .finish()
    }
}

/// 生成供 UI 展示与凭据元数据存储使用的轻度脱敏账号提示（避免保存完整手机号/邮箱明文）。
pub fn mask_account_hint(account: &str) -> String {
    let trimmed = account.trim();
    if let Some((local, domain)) = trimmed.split_once('@') {
        let visible: String = local.chars().take(2).collect();
        return format!("{visible}***@{domain}");
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() >= 7 {
        let prefix: String = chars[..3].iter().collect();
        let suffix: String = chars[chars.len() - 4..].iter().collect();
        return format!("{prefix}****{suffix}");
    }
    if chars.len() > 1 {
        return format!("{}***", chars[0]);
    }
    "***".to_owned()
}

/// 对象安全的社区账号安全凭据存储抽象（支持 `Arc<dyn CredentialStore>`）。
pub trait CredentialStore: Send + Sync {
    fn load(
        &self,
        region: CommunityRegion,
    ) -> Result<Option<StoredRegionCredentials>, CommunityError>;
    fn save(&self, creds: &StoredRegionCredentials) -> Result<(), CommunityError>;
    fn delete(&self, region: CommunityRegion) -> Result<(), CommunityError>;
    fn list_regions(&self) -> Result<Vec<CommunityRegion>, CommunityError>;
}

/// 线程安全的内存凭据存储（供单元测试与无盘环境使用）。
#[derive(Default)]
pub struct InMemoryCredentialStore {
    inner: RwLock<BTreeMap<String, StoredRegionCredentials>>,
}

impl InMemoryCredentialStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl fmt::Debug for InMemoryCredentialStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let regions = self
            .inner
            .read()
            .ok()
            .map(|guard| canonical_regions_from_keys(guard.keys().map(String::as_str)));
        f.debug_struct("InMemoryCredentialStore")
            .field("regions", &regions)
            .finish()
    }
}

impl CredentialStore for InMemoryCredentialStore {
    fn load(
        &self,
        region: CommunityRegion,
    ) -> Result<Option<StoredRegionCredentials>, CommunityError> {
        let guard = self.inner.read().map_err(|_| lock_poisoned_error("load"))?;
        Ok(guard.get(region.as_str()).cloned())
    }

    fn save(&self, creds: &StoredRegionCredentials) -> Result<(), CommunityError> {
        validate_credentials(creds, creds.region)?;
        let mut guard = self
            .inner
            .write()
            .map_err(|_| lock_poisoned_error("save"))?;
        guard.insert(creds.region.as_str().to_owned(), creds.clone());
        Ok(())
    }

    fn delete(&self, region: CommunityRegion) -> Result<(), CommunityError> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| lock_poisoned_error("delete"))?;
        guard.remove(region.as_str());
        Ok(())
    }

    fn list_regions(&self) -> Result<Vec<CommunityRegion>, CommunityError> {
        let guard = self
            .inner
            .read()
            .map_err(|_| lock_poisoned_error("list_regions"))?;
        Ok(canonical_regions_from_keys(
            guard.keys().map(String::as_str),
        ))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CredentialFilePayload {
    schema_version: u32,
    regions: BTreeMap<String, StoredRegionCredentials>,
}

impl Default for CredentialFilePayload {
    fn default() -> Self {
        Self {
            schema_version: CREDENTIALS_FILE_SCHEMA_VERSION,
            regions: BTreeMap::new(),
        }
    }
}

/// 独立于普通偏好文件的隔离凭据文件存储（`<dir>/community-credentials.json`）。
///
/// - 每次写入采用同目录临时文件 + `sync_all()` + 原子 `rename`，失败自动清理临时文件；
/// - Unix 平台强制目录权限 `0o700`、凭据文件权限 `0o600`；
/// - 反序列化时严格校验版本号、区域键一致性与非空令牌字段。
pub struct IsolatedFileCredentialStore {
    dir: PathBuf,
    file_path: PathBuf,
    io_lock: Mutex<()>,
}

impl IsolatedFileCredentialStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let file_path = dir.join(CREDENTIALS_FILE_NAME);
        Self {
            dir,
            file_path,
            io_lock: Mutex::new(()),
        }
    }

    /// 返回隔离凭据文件所在目录路径。
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// 返回隔离凭据文件完整路径。
    pub fn file_path(&self) -> &Path {
        &self.file_path
    }

    fn read_payload_locked(&self) -> Result<Option<CredentialFilePayload>, CommunityError> {
        let bytes = match fs::read(&self.file_path) {
            Ok(data) => data,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => {
                return Err(CommunityError::CredentialStore {
                    operation: "read_file",
                    message: format!("读取凭据文件失败：{err}"),
                });
            }
        };

        let payload: CredentialFilePayload =
            serde_json::from_slice(&bytes).map_err(|err| CommunityError::CredentialStore {
                operation: "decode_file",
                message: format!(
                    "凭据文件格式损坏（line {}, column {}）",
                    err.line(),
                    err.column()
                ),
            })?;

        if payload.schema_version != CREDENTIALS_FILE_SCHEMA_VERSION {
            return Err(CommunityError::CredentialStore {
                operation: "validate_file",
                message: format!(
                    "不支持的凭据文件版本号 {}（期望 {CREDENTIALS_FILE_SCHEMA_VERSION}）",
                    payload.schema_version
                ),
            });
        }

        for (key, entry) in &payload.regions {
            let Some(parsed_region) = CommunityRegion::from_region_key(key) else {
                return Err(CommunityError::CredentialStore {
                    operation: "validate_file",
                    message: format!("凭据文件包含未知区域键 `{key}`"),
                });
            };
            validate_credentials(entry, parsed_region)?;
        }

        Ok(Some(payload))
    }

    fn write_payload_atomic_locked(
        &self,
        payload: &CredentialFilePayload,
    ) -> Result<(), CommunityError> {
        let encoded =
            serde_json::to_vec_pretty(payload).map_err(|err| CommunityError::CredentialStore {
                operation: "encode_file",
                message: format!("序列化凭据载荷失败：{err}"),
            })?;

        fs::create_dir_all(&self.dir).map_err(|err| CommunityError::CredentialStore {
            operation: "create_dir",
            message: format!("创建凭据目录失败：{err}"),
        })?;
        enforce_dir_permissions_0700(&self.dir)?;

        let seq = TEMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_name = format!(".{CREDENTIALS_FILE_NAME}.{}.{seq}.tmp", std::process::id());
        let tmp_path = self.dir.join(tmp_name);
        let mut guard = TempFileGuard::new(tmp_path.clone());

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // 创建瞬间即限定为 0o600，避免在 chmod 前出现任何宽权限窗口。
            options.mode(0o600);
        }

        let mut file = options
            .open(&tmp_path)
            .map_err(|err| CommunityError::CredentialStore {
                operation: "create_temp",
                message: format!("创建临时凭据文件失败：{err}"),
            })?;

        file.write_all(&encoded)
            .and_then(|()| file.flush())
            .and_then(|()| file.sync_all())
            .map_err(|err| CommunityError::CredentialStore {
                operation: "write_temp",
                message: format!("写入或刷盘临时凭据文件失败：{err}"),
            })?;
        drop(file);

        // 防御异常 umask 或文件系统忽略 OpenOptions::mode，rename 前再次锁定精确 0o600。
        enforce_file_permissions_0600(&tmp_path)?;

        fs::rename(&tmp_path, &self.file_path).map_err(|err| CommunityError::CredentialStore {
            operation: "rename_temp",
            message: format!("原子替换凭据文件失败：{err}"),
        })?;
        guard.defuse();

        sync_parent_dir(&self.dir)?;
        Ok(())
    }
}

impl fmt::Debug for IsolatedFileCredentialStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IsolatedFileCredentialStore")
            .field("file_path", &self.file_path)
            .finish_non_exhaustive()
    }
}

impl CredentialStore for IsolatedFileCredentialStore {
    fn load(
        &self,
        region: CommunityRegion,
    ) -> Result<Option<StoredRegionCredentials>, CommunityError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| lock_poisoned_error("load"))?;
        let Some(mut payload) = self.read_payload_locked()? else {
            return Ok(None);
        };
        Ok(payload.regions.remove(region.as_str()))
    }

    fn save(&self, creds: &StoredRegionCredentials) -> Result<(), CommunityError> {
        validate_credentials(creds, creds.region)?;
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| lock_poisoned_error("save"))?;
        let mut payload = self.read_payload_locked()?.unwrap_or_default();
        payload
            .regions
            .insert(creds.region.as_str().to_owned(), creds.clone());
        self.write_payload_atomic_locked(&payload)
    }

    fn delete(&self, region: CommunityRegion) -> Result<(), CommunityError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| lock_poisoned_error("delete"))?;
        let Some(mut payload) = (match self.read_payload_locked() {
            Ok(v) => v,
            Err(CommunityError::CredentialStore {
                operation: "decode_file" | "validate_file",
                ..
            }) => {
                return remove_file_and_sync(&self.file_path, &self.dir);
            }
            Err(err) => return Err(err),
        }) else {
            return Ok(());
        };
        if payload.regions.remove(region.as_str()).is_none() {
            return Ok(());
        }
        if payload.regions.is_empty() {
            return remove_file_and_sync(&self.file_path, &self.dir);
        }
        self.write_payload_atomic_locked(&payload)
    }

    fn list_regions(&self) -> Result<Vec<CommunityRegion>, CommunityError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| lock_poisoned_error("list_regions"))?;
        let Some(payload) = self.read_payload_locked()? else {
            return Ok(Vec::new());
        };
        Ok(canonical_regions_from_keys(
            payload.regions.keys().map(String::as_str),
        ))
    }
}

fn remove_file_and_sync(file_path: &Path, dir: &Path) -> Result<(), CommunityError> {
    match fs::remove_file(file_path) {
        Ok(()) => sync_parent_dir(dir),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(CommunityError::CredentialStore {
            operation: "remove_file",
            message: format!("删除凭据文件失败：{err}"),
        }),
    }
}

/// 可注入系统安全凭据库后端适配器 Trait（macOS Keychain / Linux Secret Service /
/// Windows Credential Manager / Android Keystore / iOS Keychain）。
pub trait KeyringBackend: Send + Sync {
    /// 后端名称标识（用于诊断展示，不包含敏感数据）。
    fn name(&self) -> &'static str;

    /// 当前运行环境是否可用（如 Headless Linux 无 Secret Service 时返回 `false`）。
    fn is_available(&self) -> bool {
        true
    }

    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>, CommunityError>;
    fn set_secret(&self, service: &str, account: &str, secret: &str) -> Result<(), CommunityError>;
    fn delete_secret(&self, service: &str, account: &str) -> Result<(), CommunityError>;
}

/// 显式表示无系统 Keyring 的后端实现（用于 Headless Linux / CI 触发隔离文件回退）。
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableKeyringBackend;

impl KeyringBackend for UnavailableKeyringBackend {
    fn name(&self) -> &'static str {
        "unavailable"
    }

    fn is_available(&self) -> bool {
        false
    }

    fn get_secret(&self, _service: &str, _account: &str) -> Result<Option<String>, CommunityError> {
        Err(unavailable_backend_error(self.name()))
    }

    fn set_secret(
        &self,
        _service: &str,
        _account: &str,
        _secret: &str,
    ) -> Result<(), CommunityError> {
        Err(unavailable_backend_error(self.name()))
    }

    fn delete_secret(&self, _service: &str, _account: &str) -> Result<(), CommunityError> {
        Err(unavailable_backend_error(self.name()))
    }
}

/// 基于可注入 [`KeyringBackend`] 的系统安全凭据库桥接实现。
pub struct SystemKeyringBridge {
    service: String,
    backend: Arc<dyn KeyringBackend>,
}

impl SystemKeyringBridge {
    pub fn new(backend: Arc<dyn KeyringBackend>) -> Self {
        Self::with_service(KEYRING_SERVICE_NAME, backend)
    }

    pub fn with_service(service: impl Into<String>, backend: Arc<dyn KeyringBackend>) -> Self {
        Self {
            service: service.into(),
            backend,
        }
    }

    pub fn service(&self) -> &str {
        &self.service
    }

    pub fn backend_name(&self) -> &'static str {
        self.backend.name()
    }

    pub fn is_available(&self) -> bool {
        self.backend.is_available()
    }

    fn ensure_available(&self) -> Result<(), CommunityError> {
        if self.backend.is_available() {
            Ok(())
        } else {
            Err(unavailable_backend_error(self.backend.name()))
        }
    }
}

impl fmt::Debug for SystemKeyringBridge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SystemKeyringBridge")
            .field("service", &self.service)
            .field("backend", &self.backend.name())
            .field("available", &self.backend.is_available())
            .finish()
    }
}

impl CredentialStore for SystemKeyringBridge {
    fn load(
        &self,
        region: CommunityRegion,
    ) -> Result<Option<StoredRegionCredentials>, CommunityError> {
        self.ensure_available()?;
        let Some(raw) = self.backend.get_secret(&self.service, region.as_str())? else {
            return Ok(None);
        };
        let creds: StoredRegionCredentials =
            serde_json::from_str(&raw).map_err(|err| CommunityError::CredentialStore {
                operation: "decode_keyring",
                message: format!(
                    "系统凭据库载荷损坏（line {}, column {}）",
                    err.line(),
                    err.column()
                ),
            })?;
        validate_credentials(&creds, region)?;
        Ok(Some(creds))
    }

    fn save(&self, creds: &StoredRegionCredentials) -> Result<(), CommunityError> {
        validate_credentials(creds, creds.region)?;
        self.ensure_available()?;
        let encoded =
            serde_json::to_string(creds).map_err(|err| CommunityError::CredentialStore {
                operation: "encode_keyring",
                message: format!("序列化系统凭据载荷失败：{err}"),
            })?;
        self.backend
            .set_secret(&self.service, creds.region.as_str(), &encoded)
    }

    fn delete(&self, region: CommunityRegion) -> Result<(), CommunityError> {
        self.ensure_available()?;
        self.backend.delete_secret(&self.service, region.as_str())
    }

    fn list_regions(&self) -> Result<Vec<CommunityRegion>, CommunityError> {
        self.ensure_available()?;
        let mut regions = Vec::new();
        for region in CommunityRegion::ALL {
            if self
                .backend
                .get_secret(&self.service, region.as_str())?
                .is_some()
            {
                regions.push(region);
            }
        }
        Ok(regions)
    }
}

/// 分层组合凭据存储：优先使用系统安全凭据库，仅在后端不可用时安全回退至 `0o600` 隔离文件。
///
/// - 仅当主后端返回 [`CommunityError::CredentialStoreUnavailable`] 时回退；
/// - 若主后端返回数据损坏或其他硬错误，立即 fail-closed 向上透传，绝不静默掩盖；
/// - `delete` 同时清除主后端与回退文件中的残余凭据。
pub struct LayeredCredentialStore {
    primary: Option<Arc<dyn CredentialStore>>,
    fallback: Arc<dyn CredentialStore>,
}

impl LayeredCredentialStore {
    pub fn new(
        primary: Option<Arc<dyn CredentialStore>>,
        fallback: Arc<dyn CredentialStore>,
    ) -> Self {
        Self { primary, fallback }
    }

    pub fn with_keyring_and_file(
        bridge: SystemKeyringBridge,
        fallback: IsolatedFileCredentialStore,
    ) -> Self {
        Self::new(Some(Arc::new(bridge)), Arc::new(fallback))
    }

    pub fn file_only(fallback: IsolatedFileCredentialStore) -> Self {
        Self::new(None, Arc::new(fallback))
    }
}

impl fmt::Debug for LayeredCredentialStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayeredCredentialStore")
            .field("has_primary", &self.primary.is_some())
            .finish_non_exhaustive()
    }
}

impl CredentialStore for LayeredCredentialStore {
    fn load(
        &self,
        region: CommunityRegion,
    ) -> Result<Option<StoredRegionCredentials>, CommunityError> {
        if let Some(primary) = &self.primary {
            match primary.load(region) {
                Ok(Some(creds)) => return Ok(Some(creds)),
                Ok(None) => {}
                Err(err) if err.is_credential_store_unavailable() => {}
                Err(err) => return Err(err),
            }
        }
        self.fallback.load(region)
    }

    fn save(&self, creds: &StoredRegionCredentials) -> Result<(), CommunityError> {
        validate_credentials(creds, creds.region)?;
        if let Some(primary) = &self.primary {
            match primary.save(creds) {
                Ok(()) => {
                    // 主后端已成功托管最新凭据，顺带清理回退文件中的旧副本防陈旧 Token 滞留。
                    self.fallback.delete(creds.region)?;
                    return Ok(());
                }
                Err(err) if err.is_credential_store_unavailable() => {}
                Err(err) => return Err(err),
            }
        }
        self.fallback.save(creds)
    }

    fn delete(&self, region: CommunityRegion) -> Result<(), CommunityError> {
        let mut first_err: Option<CommunityError> = None;
        if let Some(primary) = &self.primary
            && let Err(err) = primary.delete(region)
            && !err.is_credential_store_unavailable()
        {
            first_err = Some(err);
        }
        if let Err(err) = self.fallback.delete(region)
            && first_err.is_none()
        {
            first_err = Some(err);
        }
        if let Some(err) = first_err {
            Err(err)
        } else {
            Ok(())
        }
    }

    fn list_regions(&self) -> Result<Vec<CommunityRegion>, CommunityError> {
        let mut present = [false; 4];
        if let Some(primary) = &self.primary {
            match primary.list_regions() {
                Ok(regions) => mark_regions(&mut present, &regions),
                Err(err) if err.is_credential_store_unavailable() => {}
                Err(err) => return Err(err),
            }
        }
        let fallback_regions = self.fallback.list_regions()?;
        mark_regions(&mut present, &fallback_regions);

        Ok(CommunityRegion::ALL
            .into_iter()
            .enumerate()
            .filter_map(|(idx, region)| present[idx].then_some(region))
            .collect())
    }
}

struct TempFileGuard {
    path: PathBuf,
    active: bool,
}

impl TempFileGuard {
    const fn new(path: PathBuf) -> Self {
        Self { path, active: true }
    }

    const fn defuse(&mut self) {
        self.active = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.active {
            drop(fs::remove_file(&self.path));
        }
    }
}

fn validate_credentials(
    creds: &StoredRegionCredentials,
    expected_region: CommunityRegion,
) -> Result<(), CommunityError> {
    if creds.region != expected_region {
        return Err(CommunityError::CredentialStore {
            operation: "validate",
            message: format!(
                "凭据区域 `{}` 与请求区域 `{}` 不一致",
                creds.region.as_str(),
                expected_region.as_str()
            ),
        });
    }
    if creds.tokens.access_token.trim().is_empty() {
        return Err(CommunityError::CredentialStore {
            operation: "validate",
            message: "access_token 不能为空".to_owned(),
        });
    }
    if creds.tokens.refresh_token.trim().is_empty() {
        return Err(CommunityError::CredentialStore {
            operation: "validate",
            message: "refresh_token 不能为空".to_owned(),
        });
    }
    Ok(())
}

fn canonical_regions_from_keys<'a>(keys: impl Iterator<Item = &'a str>) -> Vec<CommunityRegion> {
    let mut present = [false; 4];
    for key in keys {
        if let Some(region) = CommunityRegion::from_region_key(key) {
            present[region_index(region)] = true;
        }
    }
    CommunityRegion::ALL
        .into_iter()
        .enumerate()
        .filter_map(|(idx, region)| present[idx].then_some(region))
        .collect()
}

fn mark_regions(present: &mut [bool; 4], regions: &[CommunityRegion]) {
    for &region in regions {
        present[region_index(region)] = true;
    }
}

const fn region_index(region: CommunityRegion) -> usize {
    match region {
        CommunityRegion::Cn => 0,
        CommunityRegion::Global => 1,
        CommunityRegion::Hmt => 2,
        CommunityRegion::Jp => 3,
    }
}

fn lock_poisoned_error(operation: &'static str) -> CommunityError {
    CommunityError::CredentialStore {
        operation,
        message: "内部同步锁状态异常".to_owned(),
    }
}

fn unavailable_backend_error(backend: &str) -> CommunityError {
    CommunityError::CredentialStoreUnavailable {
        backend: backend.to_owned(),
        message: "当前环境未提供可用系统安全凭据库".to_owned(),
    }
}

fn current_unix_sec() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(unix)]
fn enforce_dir_permissions_0700(path: &Path) -> Result<(), CommunityError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|err| {
        CommunityError::CredentialStore {
            operation: "chmod_dir",
            message: format!("设置凭据目录权限 0700 失败：{err}"),
        }
    })
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn enforce_dir_permissions_0700(_path: &Path) -> Result<(), CommunityError> {
    Ok(())
}

#[cfg(unix)]
fn enforce_file_permissions_0600(path: &Path) -> Result<(), CommunityError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|err| {
        CommunityError::CredentialStore {
            operation: "chmod_file",
            message: format!("设置凭据文件权限 0600 失败：{err}"),
        }
    })
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn enforce_file_permissions_0600(_path: &Path) -> Result<(), CommunityError> {
    Ok(())
}

#[cfg(unix)]
fn sync_parent_dir(dir: &Path) -> Result<(), CommunityError> {
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(|err| CommunityError::CredentialStore {
            operation: "sync_dir",
            message: format!("同步凭据目录元数据失败：{err}"),
        })
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn sync_parent_dir(_dir: &Path) -> Result<(), CommunityError> {
    Ok(())
}

#[cfg(test)]
#[path = "credentials_tests.rs"]
mod tests;
