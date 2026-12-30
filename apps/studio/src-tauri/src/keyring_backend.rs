//! 跨平台系统钥匙串（OS Keyring）后端适配器。
//!
//! - 桌面端（macOS Keychain / Windows Credential Manager / Linux Secret Service）直连 `keyring` Crate；
//! - 移动端或无头 CI 环境显式返回不可用，交由上层 `LayeredCredentialStore` / `LayeredAiSecretStore`
//!   受控回退至 `0o600` 隔离文件，绝不伪装已入系统钥匙串。

use mm3a_community::{CommunityError, KeyringBackend};

/// 环境变量开关：显式禁用系统钥匙串（用于无头容器、CI 或隔离回归环境强制走 `0o600` 隔离文件）。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const DISABLE_OS_KEYRING_ENV: &str = "MM3A_DISABLE_OS_KEYRING";

/// 基于系统原生凭据库的 [`KeyringBackend`] 实现。
#[derive(Debug, Default, Clone, Copy)]
pub struct OsKeyringBackend;

impl OsKeyringBackend {
    pub const fn new() -> Self {
        Self
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn is_disabled_by_env() -> bool {
        std::env::var(DISABLE_OS_KEYRING_ENV).is_ok_and(|raw| {
            let trimmed = raw.trim();
            trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
        })
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl KeyringBackend for OsKeyringBackend {
    fn name(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "macos-keychain"
        }
        #[cfg(target_os = "windows")]
        {
            "windows-credential-manager"
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            "linux-secret-service"
        }
    }

    fn is_available(&self) -> bool {
        if Self::is_disabled_by_env() {
            return false;
        }
        keyring::Entry::store_status().is_ok()
    }

    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>, CommunityError> {
        if !self.is_available() {
            return Err(CommunityError::CredentialStore {
                operation: "os_keyring_get",
                message: "系统钥匙串当前不可用".to_owned(),
            });
        }
        let entry = keyring::Entry::new(service, account).map_err(|err| {
            CommunityError::CredentialStore {
                operation: "os_keyring_entry",
                message: format!("创建系统钥匙串句柄失败：{err}"),
            }
        })?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(CommunityError::CredentialStore {
                operation: "os_keyring_get",
                message: format!("读取系统钥匙串失败：{err}"),
            }),
        }
    }

    fn set_secret(&self, service: &str, account: &str, secret: &str) -> Result<(), CommunityError> {
        if !self.is_available() {
            return Err(CommunityError::CredentialStore {
                operation: "os_keyring_set",
                message: "系统钥匙串当前不可用".to_owned(),
            });
        }
        let entry = keyring::Entry::new(service, account).map_err(|err| {
            CommunityError::CredentialStore {
                operation: "os_keyring_entry",
                message: format!("创建系统钥匙串句柄失败：{err}"),
            }
        })?;
        entry
            .set_password(secret)
            .map_err(|err| CommunityError::CredentialStore {
                operation: "os_keyring_set",
                message: format!("写入系统钥匙串失败：{err}"),
            })
    }

    fn delete_secret(&self, service: &str, account: &str) -> Result<(), CommunityError> {
        if !self.is_available() {
            return Err(CommunityError::CredentialStore {
                operation: "os_keyring_delete",
                message: "系统钥匙串当前不可用".to_owned(),
            });
        }
        let entry = keyring::Entry::new(service, account).map_err(|err| {
            CommunityError::CredentialStore {
                operation: "os_keyring_entry",
                message: format!("创建系统钥匙串句柄失败：{err}"),
            }
        })?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(CommunityError::CredentialStore {
                operation: "os_keyring_delete",
                message: format!("删除系统钥匙串条目失败：{err}"),
            }),
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
impl KeyringBackend for OsKeyringBackend {
    fn name(&self) -> &'static str {
        "mobile-sandbox-fallback"
    }

    fn is_available(&self) -> bool {
        false
    }

    fn get_secret(&self, _service: &str, _account: &str) -> Result<Option<String>, CommunityError> {
        Err(CommunityError::CredentialStore {
            operation: "os_keyring_get",
            message: "移动端未启用桌面钥匙串后端".to_owned(),
        })
    }

    fn set_secret(
        &self,
        _service: &str,
        _account: &str,
        _secret: &str,
    ) -> Result<(), CommunityError> {
        Err(CommunityError::CredentialStore {
            operation: "os_keyring_set",
            message: "移动端未启用桌面钥匙串后端".to_owned(),
        })
    }

    fn delete_secret(&self, _service: &str, _account: &str) -> Result<(), CommunityError> {
        Err(CommunityError::CredentialStore {
            operation: "os_keyring_delete",
            message: "移动端未启用桌面钥匙串后端".to_owned(),
        })
    }
}
