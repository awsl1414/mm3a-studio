//! 系统安全凭据库桥接（`KeyringBackend` / `SystemKeyringBridge`）与分层回退存储（`LayeredCredentialStore`）。

use std::fmt;
use std::sync::Arc;

use crate::error::CommunityError;
use crate::region::CommunityRegion;

use super::{
    CredentialStore, IsolatedFileCredentialStore, KEYRING_SERVICE_NAME, StoredRegionCredentials,
    mark_regions, unavailable_backend_error, validate_credentials,
};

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
