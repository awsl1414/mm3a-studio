//! Linux XDG 开机自启（`$XDG_CONFIG_HOME/autostart/mm3a-studio.desktop`）管理模块。
//!
//! 仅在 `target_os = "linux"` 编译；所有磁盘写入均采用“同目录唯一临时文件 → `sync_all` → 原子重命名”，
//! 失败仅输出结构化警告，严禁 panic 或中断主偏好保存。

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// XDG Autostart `.desktop` 文件名。
pub const AUTOSTART_DESKTOP_FILE_NAME: &str = "mm3a-studio.desktop";
/// 供离线单元测试注入无污染临时目录的环境变量名。
pub const AUTOSTART_DIR_ENV: &str = "MM3A_AUTOSTART_DIR";

static AUTOSTART_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 解析 Linux XDG Autostart 目录：优先 `MM3A_AUTOSTART_DIR`，其次 `$XDG_CONFIG_HOME/autostart`，最后 `$HOME/.config/autostart`。
pub fn resolve_linux_autostart_dir() -> Option<PathBuf> {
    if let Some(override_dir) = std::env::var_os(AUTOSTART_DIR_ENV)
        && !override_dir.is_empty()
    {
        return Some(PathBuf::from(override_dir));
    }
    if let Some(xdg_config) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg_config.is_empty()
    {
        return Some(PathBuf::from(xdg_config).join("autostart"));
    }
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".config").join("autostart"))
}

/// 按 freedesktop Desktop Entry Specification 转义 `Exec=` 路径。
pub fn escape_desktop_exec_path(exec_path: &Path) -> String {
    let raw = exec_path.to_string_lossy();
    let needs_quoting = raw.is_empty()
        || raw.chars().any(|ch| {
            ch.is_whitespace()
                || matches!(
                    ch,
                    '"' | '\''
                        | '\\'
                        | '$'
                        | '`'
                        | '>'
                        | '<'
                        | '~'
                        | '|'
                        | '&'
                        | ';'
                        | '*'
                        | '?'
                        | '#'
                        | '('
                        | ')'
                        | '='
                )
        });
    let mut escaped = String::with_capacity(raw.len() + 8);
    if needs_quoting {
        escaped.push('"');
    }
    for ch in raw.chars() {
        match ch {
            '\\' | '"' | '$' | '`' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            '%' => escaped.push_str("%%"),
            other => escaped.push(other),
        }
    }
    if needs_quoting {
        escaped.push('"');
    }
    escaped
}

/// 生成标准 XDG Autostart `.desktop` 文件内容。
pub fn render_desktop_entry(exec_path: &Path) -> String {
    let exec_escaped = escape_desktop_exec_path(exec_path);
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Version=1.5\n\
Name=MM3A Studio\n\
GenericName=MOONDROP MM3A Control Center\n\
Comment=Control center for MOONDROP MM3A active desktop monitors\n\
Exec={exec_escaped}\n\
Icon=mm3a-studio\n\
Terminal=false\n\
Categories=AudioVideo;Audio;Settings;\n\
StartupNotify=false\n\
X-GNOME-Autostart-enabled=true\n"
    )
}

fn next_autostart_temp_path(desktop_path: &Path) -> PathBuf {
    let seq = AUTOSTART_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = desktop_path
        .file_name()
        .map_or_else(|| AUTOSTART_DESKTOP_FILE_NAME.into(), ToOwned::to_owned);
    tmp_name.push(format!(".tmp.{}.{seq}", std::process::id()));
    desktop_path.with_file_name(tmp_name)
}

/// 在指定 `autostart_dir` 中原子写入或移除 `mm3a-studio.desktop`。
pub fn sync_linux_autostart_in_dir(
    autostart_dir: &Path,
    enabled: bool,
    exec_path: &Path,
) -> std::io::Result<PathBuf> {
    let desktop_path = autostart_dir.join(AUTOSTART_DESKTOP_FILE_NAME);
    if enabled {
        fs::create_dir_all(autostart_dir)?;
        let content = render_desktop_entry(exec_path);
        let tmp_path = next_autostart_temp_path(&desktop_path);
        let write_res = (|| -> std::io::Result<()> {
            let mut file = File::create(&tmp_path)?;
            file.write_all(content.as_bytes())?;
            file.sync_all()
        })();
        if let Err(err) = write_res {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }
        if let Err(rename_err) = fs::rename(&tmp_path, &desktop_path) {
            let fallback_res = (|| -> std::io::Result<()> {
                let mut dst = File::create(&desktop_path)?;
                dst.write_all(content.as_bytes())?;
                dst.sync_all()
            })();
            let _ = fs::remove_file(&tmp_path);
            fallback_res.map_err(|write_err| {
                std::io::Error::new(
                    write_err.kind(),
                    format!("rename failed ({rename_err}); fallback write failed ({write_err})"),
                )
            })?;
        }
    } else if let Err(err) = fs::remove_file(&desktop_path)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        return Err(err);
    }
    Ok(desktop_path)
}

/// 同步当前用户的 Linux XDG 开机自启项；失败仅输出结构化警告，不 panic。
pub fn sync_linux_autostart(enabled: bool) {
    let Some(autostart_dir) = resolve_linux_autostart_dir() else {
        eprintln!(
            "[mm3a-studio][autostart] warn: unable to resolve XDG autostart directory (enabled={enabled})"
        );
        return;
    };
    let exec_path = match std::env::current_exe() {
        Ok(path) => path,
        Err(err) => {
            eprintln!(
                "[mm3a-studio][autostart] warn: unable to resolve current executable path (enabled={enabled}): {err}"
            );
            return;
        }
    };
    if let Err(err) = sync_linux_autostart_in_dir(&autostart_dir, enabled, &exec_path) {
        eprintln!(
            "[mm3a-studio][autostart] warn: failed to sync {} (enabled={enabled}): {err}",
            autostart_dir.join(AUTOSTART_DESKTOP_FILE_NAME).display()
        );
    }
}
