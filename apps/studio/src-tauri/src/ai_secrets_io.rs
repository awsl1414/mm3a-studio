//! AI 回退密钥文件（`0o600` / 目录 `0o700`）原子落盘原语。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::CommandError;

static AI_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub(super) fn write_secrets_bytes_atomic(
    path: &Path,
    default_file_name: &str,
    encoded: &[u8],
) -> Result<(), CommandError> {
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
            .unwrap_or(default_file_name),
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
