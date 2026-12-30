//! 跨 5 端与多进程统一分级存储路径解析器。
//!
//! 目录语义严格区分三类生命周期与系统备份边界：
//! - `config_dir`：L1 极薄冷启配置（`preferences.json`）与无 Keyring 时的受限回退凭据；
//! - `data_dir`：L2 业务 SQLite（`mm3a.db`）与 L3 独立二进制资产目录（`blobs/`）；
//!   Windows 强制落于 `%LOCALAPPDATA%` 以避免漫游配置破坏 WAL 共享内存锁，
//!   iOS 落于 `Application Support`、Android 落于 `filesDir` 以防低存储时被系统自动清除；
//! - `cache_dir`：L3 可重建缓存（`offline-builds/` 等），允许系统按需清理且不纳入用户备份。

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{StorageError, StorageResult};

/// 覆盖 `config_dir` 的环境变量名。
pub const ENV_CONFIG_DIR: &str = "MM3A_CONFIG_DIR";
/// 覆盖 `data_dir` 的环境变量名。
pub const ENV_DATA_DIR: &str = "MM3A_DATA_DIR";
/// 覆盖 `cache_dir` 的环境变量名。
pub const ENV_CACHE_DIR: &str = "MM3A_CACHE_DIR";

/// macOS / Windows 平台统一应用标识符（与 Tauri 宿主目录对齐）。
pub const APP_BUNDLE_ID: &str = "com.mm3a.studio";
/// Linux XDG 目录应用子目录名（与 `mm3a-daemon` / `mm3a-cli` 对齐）。
pub const XDG_APP_NAME: &str = "mm3a-studio";

/// L2 SQLite 主库文件名。
pub const DB_FILE_NAME: &str = "mm3a.db";
/// L3 独立二进制资产子目录名。
pub const BLOBS_DIR_NAME: &str = "blobs";
/// L3 可重建离线固件构建产物缓存子目录名。
pub const OFFLINE_BUILDS_DIR_NAME: &str = "offline-builds";
/// L1 极薄冷启偏好文件名。
pub const PREFERENCES_FILE_NAME: &str = "preferences.json";

/// 目标运行平台枚举（支持在不修改进程环境变量的情况下对全部 5 端规则做确定性测试）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TargetPlatform {
    MacOs,
    Windows,
    Linux,
    Ios,
    Android,
}

impl TargetPlatform {
    /// 返回当前编译目标对应的平台枚举。
    pub const fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "ios")]
        {
            Self::Ios
        }
        #[cfg(target_os = "android")]
        {
            Self::Android
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "windows",
            target_os = "ios",
            target_os = "android"
        )))]
        {
            Self::Linux
        }
    }
}

/// 跨 5 端与多进程共享的分级目录集合。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StoragePaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl StoragePaths {
    /// 直接从三组目录构造路径配置（适用于宿主应用显式注入与测试目录）。
    pub fn new(
        config_dir: impl Into<PathBuf>,
        data_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            config_dir: config_dir.into(),
            data_dir: data_dir.into(),
            cache_dir: cache_dir.into(),
        }
    }

    /// 由 Tauri 等宿主显式注入平台标准目录。
    pub const fn from_host_dirs(
        config_dir: PathBuf,
        data_dir: PathBuf,
        cache_dir: PathBuf,
    ) -> Self {
        Self {
            config_dir,
            data_dir,
            cache_dir,
        }
    }

    /// 在单一根目录下派生隔离的 `config` / `data` / `cache` 子目录（常用于沙盒或集成测试）。
    pub fn under_root(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref();
        Self {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
            cache_dir: root.join("cache"),
        }
    }

    /// 构造符合 iOS 沙盒语义的路径：`Application Support` 承接持久化库与资产，`Caches` 仅存可重建缓存。
    pub fn for_ios_sandbox(sandbox_root: impl AsRef<Path>) -> Self {
        let library = sandbox_root.as_ref().join("Library");
        let app_support = library.join("Application Support");
        let caches = library.join("Caches");
        Self {
            config_dir: app_support.clone(),
            data_dir: app_support,
            cache_dir: caches,
        }
    }

    /// 构造符合 Android 沙盒语义的路径：`filesDir/{config,data}` 承接持久化数据，`cacheDir` 仅存可重建缓存。
    pub fn for_android_app(files_dir: impl AsRef<Path>, cache_dir: impl AsRef<Path>) -> Self {
        let files = files_dir.as_ref();
        Self {
            config_dir: files.join("config"),
            data_dir: files.join("data"),
            cache_dir: cache_dir.as_ref().to_path_buf(),
        }
    }

    /// 按当前运行平台与进程环境变量解析多进程共享路径。
    pub fn resolve_shared() -> StorageResult<Self> {
        Self::resolve_with_env(TargetPlatform::current(), |key| std::env::var(key).ok())
    }

    /// 按指定平台语义与自定义环境变量查询函数解析路径（纯函数，无进程全局状态副作用）。
    pub fn resolve_with_env<F>(platform: TargetPlatform, env_get: F) -> StorageResult<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let non_empty = |key: &str| -> Option<PathBuf> {
            env_get(key).and_then(|raw| {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(trimmed))
                }
            })
        };

        let override_config = non_empty(ENV_CONFIG_DIR);
        let override_data = non_empty(ENV_DATA_DIR);
        let override_cache = non_empty(ENV_CACHE_DIR);

        // 若三项覆盖变量均已显式提供，则不强求平台基础目录环境变量存在（适配无 HOME 的精简容器）。
        if let (Some(config_dir), Some(data_dir), Some(cache_dir)) = (
            override_config.as_ref(),
            override_data.as_ref(),
            override_cache.as_ref(),
        ) {
            return Ok(Self {
                config_dir: config_dir.clone(),
                data_dir: data_dir.clone(),
                cache_dir: cache_dir.clone(),
            });
        }

        let (default_config, default_data, default_cache) = match platform {
            TargetPlatform::MacOs => {
                let home = non_empty("HOME").ok_or_else(|| StorageError::MissingBaseDirectory {
                    reason: "macOS 缺少 HOME 环境变量，且未通过 MM3A_* 覆盖全部路径".to_owned(),
                })?;
                let app_support = home
                    .join("Library")
                    .join("Application Support")
                    .join(APP_BUNDLE_ID);
                let caches = home.join("Library").join("Caches").join(APP_BUNDLE_ID);
                (app_support.clone(), app_support, caches)
            }
            TargetPlatform::Windows => {
                let roaming_base = non_empty("APPDATA").or_else(|| {
                    non_empty("USERPROFILE").map(|p| p.join("AppData").join("Roaming"))
                });
                let local_base = non_empty("LOCALAPPDATA")
                    .or_else(|| non_empty("USERPROFILE").map(|p| p.join("AppData").join("Local")));
                let config_base =
                    roaming_base.ok_or_else(|| StorageError::MissingBaseDirectory {
                        reason: "Windows 缺少 APPDATA/USERPROFILE 环境变量".to_owned(),
                    })?;
                // SQLite WAL (-wal/-shm) 严禁落入漫游目录 APPDATA，必须使用 LOCALAPPDATA。
                let local_root = local_base.ok_or_else(|| StorageError::MissingBaseDirectory {
                    reason: "Windows 缺少 LOCALAPPDATA/USERPROFILE 环境变量".to_owned(),
                })?;
                let data_dir = local_root.join(APP_BUNDLE_ID);
                let cache_dir = data_dir.join("cache");
                (config_base.join(APP_BUNDLE_ID), data_dir, cache_dir)
            }
            TargetPlatform::Linux => resolve_linux_defaults(&non_empty)?,
            TargetPlatform::Ios => {
                let home = non_empty("HOME").ok_or_else(|| StorageError::MissingBaseDirectory {
                    reason: "iOS 缺少沙盒 HOME 环境变量".to_owned(),
                })?;
                let paths = Self::for_ios_sandbox(home);
                (paths.config_dir, paths.data_dir, paths.cache_dir)
            }
            TargetPlatform::Android => {
                let files_dir = non_empty("ANDROID_FILES_DIR")
                    .or_else(|| non_empty("HOME"))
                    .ok_or_else(|| StorageError::MissingBaseDirectory {
                        reason: "Android 缺少 ANDROID_FILES_DIR/HOME 环境变量".to_owned(),
                    })?;
                let cache_dir =
                    non_empty("ANDROID_CACHE_DIR").unwrap_or_else(|| files_dir.join("cache"));
                let paths = Self::for_android_app(files_dir, cache_dir);
                (paths.config_dir, paths.data_dir, paths.cache_dir)
            }
        };

        Ok(Self {
            config_dir: override_config.unwrap_or(default_config),
            data_dir: override_data.unwrap_or(default_data),
            cache_dir: override_cache.unwrap_or(default_cache),
        })
    }

    /// 返回 L2 SQLite 主数据库路径（`data_dir/mm3a.db`）。
    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join(DB_FILE_NAME)
    }

    /// 返回 L3 独立二进制资产目录路径（`data_dir/blobs`）。
    pub fn blobs_dir(&self) -> PathBuf {
        self.data_dir.join(BLOBS_DIR_NAME)
    }

    /// 返回 L3 可重建离线固件构建目录路径（`cache_dir/offline-builds`）。
    pub fn offline_builds_dir(&self) -> PathBuf {
        self.cache_dir.join(OFFLINE_BUILDS_DIR_NAME)
    }

    /// 返回 L1 极薄冷启偏好文件路径（`config_dir/preferences.json`）。
    pub fn preferences_path(&self) -> PathBuf {
        self.config_dir.join(PREFERENCES_FILE_NAME)
    }

    /// 返回位于 `data_dir` 下的数据库备份文件路径（`mm3a.db.<suffix>`）。
    pub fn db_backup_path(&self, suffix: &str) -> PathBuf {
        self.data_dir.join(format!("{DB_FILE_NAME}.{suffix}"))
    }

    /// 确保各级存储目录均已存在。
    pub fn ensure_dirs(&self) -> StorageResult<()> {
        for (dir, ctx) in [
            (&self.config_dir, "create config_dir"),
            (&self.data_dir, "create data_dir"),
            (&self.blobs_dir(), "create blobs_dir"),
            (&self.cache_dir, "create cache_dir"),
            (&self.offline_builds_dir(), "create offline_builds_dir"),
        ] {
            fs::create_dir_all(dir).map_err(|err| StorageError::io(ctx, err))?;
        }
        Ok(())
    }
}

fn resolve_linux_defaults(
    non_empty: &dyn Fn(&str) -> Option<PathBuf>,
) -> StorageResult<(PathBuf, PathBuf, PathBuf)> {
    let home = non_empty("HOME");
    let config_dir = match non_empty("XDG_CONFIG_HOME") {
        Some(base) => base.join(XDG_APP_NAME),
        None => home
            .as_ref()
            .map(|h| h.join(".config").join(XDG_APP_NAME))
            .ok_or_else(|| StorageError::MissingBaseDirectory {
                reason: "Linux 缺少 XDG_CONFIG_HOME 与 HOME 环境变量".to_owned(),
            })?,
    };
    let data_dir = match non_empty("XDG_DATA_HOME") {
        Some(base) => base.join(XDG_APP_NAME),
        None => home
            .as_ref()
            .map(|h| h.join(".local").join("share").join(XDG_APP_NAME))
            .ok_or_else(|| StorageError::MissingBaseDirectory {
                reason: "Linux 缺少 XDG_DATA_HOME 与 HOME 环境变量".to_owned(),
            })?,
    };
    let cache_dir = match non_empty("XDG_CACHE_HOME") {
        Some(base) => base.join(XDG_APP_NAME),
        None => home
            .as_ref()
            .map(|h| h.join(".cache").join(XDG_APP_NAME))
            .ok_or_else(|| StorageError::MissingBaseDirectory {
                reason: "Linux 缺少 XDG_CACHE_HOME 与 HOME 环境变量".to_owned(),
            })?,
    };
    Ok((config_dir, data_dir, cache_dir))
}
