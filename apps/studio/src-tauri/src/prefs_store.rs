//! 基于 `app_config_dir()` 的文件型应用偏好持久化存储（实现 `mm3a_core::PreferenceStore`）。
//!
//! 采用“写同目录临时文件 → `sync_all` → 原子重命名”策略落盘 `preferences.json`，
//! 避免应用异常退出或断电留下半截 JSON；生产路径严格禁止任何 panic 或非安全代码。

use std::fs::{self, File};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use mm3a_core::{PreferenceError, PreferenceStore, StudioPreferences};

/// L1 冷启偏好文件体积硬上限（3 KiB，防止可增长列表膨胀拖慢首帧读取）。
pub const MAX_PREFERENCES_JSON_BYTES: usize = 3 * 1024;

static PREFS_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 将 `StudioPreferences` 持久化至本地 JSON 文件的线程安全存储实现。
#[derive(Debug)]
pub struct FilePreferenceStore {
    path: PathBuf,
    io_lock: Mutex<()>,
}

impl FilePreferenceStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            io_lock: Mutex::new(()),
        }
    }

    fn temp_path(&self) -> PathBuf {
        let seq = PREFS_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut tmp_name = self
            .path
            .file_name()
            .map_or_else(|| "preferences.json".into(), ToOwned::to_owned);
        tmp_name.push(format!(".tmp.{}.{seq}", std::process::id()));
        self.path.with_file_name(tmp_name)
    }
}

impl PreferenceStore for FilePreferenceStore {
    fn load(&self) -> Result<StudioPreferences, PreferenceError> {
        let _guard = self
            .io_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        match fs::read_to_string(&self.path) {
            Ok(raw) => {
                serde_json::from_str::<StudioPreferences>(&raw).map_err(|err| PreferenceError::Io {
                    message: format!("解析偏好文件 `{}` 失败：{err}", self.path.display()),
                })
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                Ok(StudioPreferences::default())
            }
            Err(err) => Err(PreferenceError::Io {
                message: format!("读取偏好文件 `{}` 失败：{err}", self.path.display()),
            }),
        }
    }

    fn save(&self, prefs: &StudioPreferences) -> Result<(), PreferenceError> {
        let _guard = self
            .io_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| PreferenceError::Io {
                message: format!("创建偏好配置目录 `{}` 失败：{err}", parent.display()),
            })?;
        }

        let mut payload =
            serde_json::to_string_pretty(prefs).map_err(|err| PreferenceError::Io {
                message: format!("序列化应用偏好失败：{err}"),
            })?;
        if payload.len() > MAX_PREFERENCES_JSON_BYTES {
            payload = serde_json::to_string(prefs).map_err(|err| PreferenceError::Io {
                message: format!("紧凑序列化应用偏好失败：{err}"),
            })?;
        }
        if payload.len() > MAX_PREFERENCES_JSON_BYTES {
            let mut trimmed = prefs.clone();
            if let Some(active_id) = trimmed.active_theme_id.as_deref() {
                trimmed.custom_themes.retain(|item| item.id == active_id);
            } else {
                trimmed.custom_themes.clear();
            }
            payload = serde_json::to_string(&trimmed).map_err(|err| PreferenceError::Io {
                message: format!("裁剪序列化应用偏好失败：{err}"),
            })?;
        }
        if payload.len() > MAX_PREFERENCES_JSON_BYTES {
            return Err(PreferenceError::Io {
                message: format!(
                    "L1 偏好文件体积超限：{} B > {MAX_PREFERENCES_JSON_BYTES} B",
                    payload.len()
                ),
            });
        }

        let tmp_path = self.temp_path();
        let write_tmp = (|| -> Result<(), PreferenceError> {
            let mut file = File::create(&tmp_path).map_err(|err| PreferenceError::Io {
                message: format!("创建临时偏好文件 `{}` 失败：{err}", tmp_path.display()),
            })?;
            file.write_all(payload.as_bytes())
                .map_err(|err| PreferenceError::Io {
                    message: format!("写入临时偏好文件 `{}` 失败：{err}", tmp_path.display()),
                })?;
            file.sync_all().map_err(|err| PreferenceError::Io {
                message: format!("刷盘临时偏好文件 `{}` 失败：{err}", tmp_path.display()),
            })
        })();
        if let Err(err) = write_tmp {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        if let Err(rename_err) = fs::rename(&tmp_path, &self.path) {
            // Windows 目标文件已存在时 rename 可能返回 AlreadyExists/PermissionDenied，退回覆盖写入并刷盘，同时清理临时文件。
            let fallback_res = (|| -> Result<(), std::io::Error> {
                let mut dst = File::create(&self.path)?;
                dst.write_all(payload.as_bytes())?;
                dst.sync_all()
            })();
            let _ = fs::remove_file(&tmp_path);
            fallback_res.map_err(|write_err| PreferenceError::Io {
                message: format!(
                    "替换偏好文件 `{}` 失败（rename: {rename_err}；fallback write: {write_err}）",
                    self.path.display()
                ),
            })?;
        }

        Ok(())
    }
}
