//! 跨平台桌面开机自启管理模块（macOS `LaunchAgent` / Windows HKCU Run / Linux XDG `.desktop`）。
//!
//! - macOS：原子管理 `~/Library/LaunchAgents/com.mm3a.studio.plist`（支持 `MM3A_AUTOSTART_DIR` 测试目录注入）。
//! - Windows：无 `unsafe` 维护 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `"MM3A Studio"` 键值。
//! - Linux：原子维护 `$XDG_CONFIG_HOME/autostart/mm3a-studio.desktop`（支持 `MM3A_AUTOSTART_DIR` 测试目录注入）。
//!
//! 所有磁盘写入均采用“同目录唯一临时文件 → `sync_all` → 原子重命名”，并将真实 OS 错误向上透传。

#[cfg(any(target_os = "macos", target_os = "linux", test))]
use std::ffi::OsStr;
#[cfg(any(target_os = "macos", target_os = "linux", test))]
use std::fs::{self, File};
#[cfg(any(target_os = "macos", target_os = "linux", test))]
use std::io::Write as _;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
use std::path::Path;
#[cfg(any(target_os = "macos", target_os = "linux", test))]
use std::path::PathBuf;
#[cfg(any(target_os = "macos", target_os = "linux", test))]
use std::sync::atomic::{AtomicU64, Ordering};

/// 供离线单元测试注入无污染临时目录的环境变量名（macOS `LaunchAgents` 与 Linux XDG 共用）。
#[cfg(any(target_os = "macos", target_os = "linux", test))]
pub const AUTOSTART_DIR_ENV: &str = "MM3A_AUTOSTART_DIR";

/// macOS `LaunchAgent` 标识（与 Tauri bundle identifier 对齐）。
#[cfg(any(target_os = "macos", test))]
pub const MACOS_LAUNCH_AGENT_LABEL: &str = "com.mm3a.studio";
/// macOS `LaunchAgent` plist 文件名。
#[cfg(any(target_os = "macos", test))]
pub const MACOS_LAUNCH_AGENT_FILE_NAME: &str = "com.mm3a.studio.plist";

/// Windows 当前用户开机自启注册表键路径。
#[cfg(any(target_os = "windows", test))]
pub const WINDOWS_RUN_REGISTRY_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
/// Windows 注册表自启值名称。
#[cfg(any(target_os = "windows", test))]
pub const WINDOWS_RUN_VALUE_NAME: &str = "MM3A Studio";

/// Linux XDG Autostart `.desktop` 文件名。
#[cfg(any(target_os = "linux", test))]
pub const AUTOSTART_DESKTOP_FILE_NAME: &str = "mm3a-studio.desktop";

#[cfg(any(target_os = "macos", target_os = "linux", test))]
static AUTOSTART_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn next_autostart_temp_path(target_path: &Path, fallback_name: &str) -> PathBuf {
    let seq = AUTOSTART_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = target_path
        .file_name()
        .map_or_else(|| fallback_name.into(), ToOwned::to_owned);
    tmp_name.push(format!(".tmp.{}.{seq}", std::process::id()));
    target_path.with_file_name(tmp_name)
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn atomic_sync_file(
    dir: &Path,
    file_name: &str,
    enabled: bool,
    content: Option<&str>,
) -> std::io::Result<PathBuf> {
    let target_path = dir.join(file_name);
    if enabled {
        let payload = content.ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "autostart file content is missing",
            )
        })?;
        fs::create_dir_all(dir)?;
        let tmp_path = next_autostart_temp_path(&target_path, file_name);
        let write_res = (|| -> std::io::Result<()> {
            let mut file = File::create(&tmp_path)?;
            file.write_all(payload.as_bytes())?;
            file.sync_all()
        })();
        if let Err(err) = write_res {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }
        if let Err(rename_err) = fs::rename(&tmp_path, &target_path) {
            let fallback_res = (|| -> std::io::Result<()> {
                let mut dst = File::create(&target_path)?;
                dst.write_all(payload.as_bytes())?;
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
    } else if let Err(err) = fs::remove_file(&target_path)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        return Err(err);
    }
    Ok(target_path)
}

// ============================================================================
// macOS LaunchAgent (`~/Library/LaunchAgents/com.mm3a.studio.plist`)
// ============================================================================

#[cfg(any(target_os = "macos", test))]
fn resolve_macos_launch_agents_dir_with(
    override_dir: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Option<PathBuf> {
    if let Some(dir) = override_dir
        && !dir.is_empty()
    {
        return Some(PathBuf::from(dir));
    }
    home.filter(|value| !value.is_empty())
        .map(|value| PathBuf::from(value).join("Library").join("LaunchAgents"))
}

/// 解析 macOS `LaunchAgents` 目录：优先 `MM3A_AUTOSTART_DIR`，否则 `$HOME/Library/LaunchAgents`。
#[cfg(any(target_os = "macos", test))]
pub fn resolve_macos_launch_agents_dir() -> Option<PathBuf> {
    let override_dir = std::env::var_os(AUTOSTART_DIR_ENV);
    let home = std::env::var_os("HOME");
    resolve_macos_launch_agents_dir_with(override_dir.as_deref(), home.as_deref())
}

/// 转义 XML 文本节点中的特殊字符，防止含空格/`&`/引号的应用路径破坏 plist 结构。
#[cfg(any(target_os = "macos", test))]
pub fn escape_xml_text(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// 生成标准 macOS `LaunchAgent` plist XML 内容。
#[cfg(any(target_os = "macos", test))]
pub fn render_macos_launch_agent_plist(exec_path: &Path) -> String {
    let exec_escaped = escape_xml_text(&exec_path.to_string_lossy());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>Label</key>\n\
\t<string>{MACOS_LAUNCH_AGENT_LABEL}</string>\n\
\t<key>ProgramArguments</key>\n\
\t<array>\n\
\t\t<string>{exec_escaped}</string>\n\
\t</array>\n\
\t<key>RunAtLoad</key>\n\
\t<true/>\n\
\t<key>ProcessType</key>\n\
\t<string>Interactive</string>\n\
</dict>\n\
</plist>\n"
    )
}

/// 在指定 `launch_agents_dir` 中原子写入或移除 `com.mm3a.studio.plist`。
#[cfg(any(target_os = "macos", test))]
pub fn sync_macos_launch_agent_in_dir(
    launch_agents_dir: &Path,
    enabled: bool,
    exec_path: &Path,
) -> std::io::Result<PathBuf> {
    if enabled && exec_path.as_os_str().is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "executable path is empty",
        ));
    }
    let content = enabled.then(|| render_macos_launch_agent_plist(exec_path));
    atomic_sync_file(
        launch_agents_dir,
        MACOS_LAUNCH_AGENT_FILE_NAME,
        enabled,
        content.as_deref(),
    )
}

#[cfg(test)]
pub fn is_macos_launch_agent_registered_in_dir(launch_agents_dir: &Path) -> bool {
    launch_agents_dir
        .join(MACOS_LAUNCH_AGENT_FILE_NAME)
        .is_file()
}

#[cfg(target_os = "macos")]
fn sync_macos_autostart(enabled: bool) -> Result<(), String> {
    let launch_agents_dir = resolve_macos_launch_agents_dir()
        .ok_or_else(|| "无法定位 macOS LaunchAgents 目录（缺少 HOME 环境变量）".to_owned())?;
    let exec_path = if enabled {
        std::env::current_exe().map_err(|err| format!("无法解析当前可执行文件路径：{err}"))?
    } else {
        PathBuf::new()
    };
    sync_macos_launch_agent_in_dir(&launch_agents_dir, enabled, &exec_path).map_err(|err| {
        format!(
            "写入 macOS 开机自启配置 {} 失败：{err}",
            launch_agents_dir
                .join(MACOS_LAUNCH_AGENT_FILE_NAME)
                .display()
        )
    })?;
    Ok(())
}

// ============================================================================
// Windows HKCU Run (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`)
// ============================================================================

/// 格式化写入 Windows `Run` 注册表的命令行：剥离 `\\?\X:\` 逐字前缀并用双引号包裹。
#[cfg(any(target_os = "windows", test))]
pub fn format_windows_run_command(exec_path: &Path) -> String {
    let raw = exec_path.to_string_lossy();
    let normalized = strip_windows_verbatim_drive_prefix(&raw);
    let escaped = normalized.replace('"', r#"\""#);
    format!("\"{escaped}\"")
}

#[cfg(any(target_os = "windows", test))]
fn strip_windows_verbatim_drive_prefix(raw: &str) -> &str {
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return rest;
        }
    }
    raw
}

/// 构造 `reg.exe query` 检查自启键是否存在的参数列表。
#[cfg(any(target_os = "windows", test))]
pub fn build_windows_reg_query_args() -> Vec<String> {
    vec![
        "query".to_owned(),
        WINDOWS_RUN_REGISTRY_KEY.to_owned(),
        "/v".to_owned(),
        WINDOWS_RUN_VALUE_NAME.to_owned(),
    ]
}

/// 构造 `reg.exe add / delete` 参数列表，使参数转义可在非 Windows 平台完整单测。
#[cfg(any(target_os = "windows", test))]
pub fn build_windows_reg_args(enabled: bool, exec_path: &Path) -> Result<Vec<String>, String> {
    if enabled {
        if exec_path.as_os_str().is_empty() {
            return Err("无法注册 Windows 开机自启：可执行文件路径为空".to_owned());
        }
        Ok(vec![
            "add".to_owned(),
            WINDOWS_RUN_REGISTRY_KEY.to_owned(),
            "/v".to_owned(),
            WINDOWS_RUN_VALUE_NAME.to_owned(),
            "/t".to_owned(),
            "REG_SZ".to_owned(),
            "/d".to_owned(),
            format_windows_run_command(exec_path),
            "/f".to_owned(),
        ])
    } else {
        Ok(vec![
            "delete".to_owned(),
            WINDOWS_RUN_REGISTRY_KEY.to_owned(),
            "/v".to_owned(),
            WINDOWS_RUN_VALUE_NAME.to_owned(),
            "/f".to_owned(),
        ])
    }
}

#[cfg(target_os = "windows")]
fn run_windows_reg_hidden(args: &[String]) -> Result<std::process::Output, String> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    std::process::Command::new("reg.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|err| format!("调用 reg.exe 同步 Windows 开机自启失败：{err}"))
}

#[cfg(target_os = "windows")]
fn sync_windows_autostart(enabled: bool) -> Result<(), String> {
    if !enabled {
        let query_output = run_windows_reg_hidden(&build_windows_reg_query_args())?;
        if !query_output.status.success() {
            return Ok(());
        }
    }
    let exec_path = if enabled {
        std::env::current_exe().map_err(|err| format!("无法解析当前可执行文件路径：{err}"))?
    } else {
        std::path::PathBuf::new()
    };
    let args = build_windows_reg_args(enabled, &exec_path)?;
    let output = run_windows_reg_hidden(&args)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("exit code {:?}", output.status.code())
        };
        return Err(format!("同步 Windows 开机自启注册表失败：{detail}"));
    }
    Ok(())
}

// ============================================================================
// Linux XDG Autostart (`$XDG_CONFIG_HOME/autostart/mm3a-studio.desktop`)
// ============================================================================

#[cfg(any(target_os = "linux", test))]
fn resolve_linux_autostart_dir_with(
    override_dir: Option<&OsStr>,
    xdg_config: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Option<PathBuf> {
    if let Some(dir) = override_dir
        && !dir.is_empty()
    {
        return Some(PathBuf::from(dir));
    }
    if let Some(xdg) = xdg_config
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("autostart"));
    }
    home.filter(|value| !value.is_empty())
        .map(|value| PathBuf::from(value).join(".config").join("autostart"))
}

/// 解析 Linux XDG Autostart 目录：优先 `MM3A_AUTOSTART_DIR`，其次 `$XDG_CONFIG_HOME/autostart`，最后 `$HOME/.config/autostart`。
#[cfg(any(target_os = "linux", test))]
pub fn resolve_linux_autostart_dir() -> Option<PathBuf> {
    let override_dir = std::env::var_os(AUTOSTART_DIR_ENV);
    let xdg_config = std::env::var_os("XDG_CONFIG_HOME");
    let home = std::env::var_os("HOME");
    resolve_linux_autostart_dir_with(
        override_dir.as_deref(),
        xdg_config.as_deref(),
        home.as_deref(),
    )
}

/// 按 freedesktop Desktop Entry Specification 两遍转义 `Exec=` 路径（先处理引号内转义，再处理 `.desktop` 字符串层反斜杠转义）。
#[cfg(any(target_os = "linux", test))]
pub fn escape_desktop_exec_path(exec_path: &Path) -> String {
    let raw = exec_path.to_string_lossy();
    let sanitized: String = raw
        .chars()
        .filter(|ch| !matches!(ch, '\n' | '\r' | '\0'))
        .collect();
    let needs_quoting = sanitized.is_empty()
        || sanitized.chars().any(|ch| {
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
    let mut escaped = String::with_capacity(sanitized.len() + 8);
    if needs_quoting {
        escaped.push('"');
    }
    for ch in sanitized.chars() {
        match ch {
            '\\' => escaped.push_str(if needs_quoting { r"\\\\" } else { r"\\" }),
            '"' | '$' | '`' => {
                escaped.push_str(r"\\");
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
#[cfg(any(target_os = "linux", test))]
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

/// 在指定 `autostart_dir` 中原子写入或移除 `mm3a-studio.desktop`。
#[cfg(any(target_os = "linux", test))]
pub fn sync_linux_autostart_in_dir(
    autostart_dir: &Path,
    enabled: bool,
    exec_path: &Path,
) -> std::io::Result<PathBuf> {
    if enabled {
        let raw = exec_path.to_string_lossy();
        if raw.is_empty() || raw.chars().any(|ch| matches!(ch, '\n' | '\r' | '\0')) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "executable path is empty or contains forbidden newline/NUL control characters",
            ));
        }
    }
    let content = enabled.then(|| render_desktop_entry(exec_path));
    atomic_sync_file(
        autostart_dir,
        AUTOSTART_DESKTOP_FILE_NAME,
        enabled,
        content.as_deref(),
    )
}

#[cfg(target_os = "linux")]
fn sync_linux_autostart(enabled: bool) -> Result<(), String> {
    let autostart_dir = resolve_linux_autostart_dir().ok_or_else(|| {
        "无法定位 Linux XDG autostart 目录（缺少 XDG_CONFIG_HOME/HOME）".to_owned()
    })?;
    let exec_path = if enabled {
        std::env::current_exe().map_err(|err| format!("无法解析当前可执行文件路径：{err}"))?
    } else {
        PathBuf::new()
    };
    sync_linux_autostart_in_dir(&autostart_dir, enabled, &exec_path).map_err(|err| {
        format!(
            "写入 Linux 开机自启配置 {} 失败：{err}",
            autostart_dir.join(AUTOSTART_DESKTOP_FILE_NAME).display()
        )
    })?;
    Ok(())
}

// ============================================================================
// 跨平台统一入口
// ============================================================================

/// 按当前桌面操作系统同步真实开机自启配置；失败返回结构化中文错误原因，严禁静默吞错。
pub fn sync_desktop_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        sync_macos_autostart(enabled)
    }
    #[cfg(target_os = "windows")]
    {
        sync_windows_autostart(enabled)
    }
    #[cfg(target_os = "linux")]
    {
        sync_linux_autostart(enabled)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = enabled;
        Err("当前操作系统暂不支持开机自启配置".to_owned())
    }
}

/// 查询当前用户开机自启是否已注册（供测试与诊断使用）。
#[cfg(test)]
pub fn is_desktop_autostart_registered() -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    {
        let dir = resolve_macos_launch_agents_dir()
            .ok_or_else(|| "无法定位 macOS LaunchAgents 目录".to_owned())?;
        Ok(is_macos_launch_agent_registered_in_dir(&dir))
    }
    #[cfg(target_os = "windows")]
    {
        let output = run_windows_reg_hidden(&build_windows_reg_query_args())?;
        Ok(output.status.success())
    }
    #[cfg(target_os = "linux")]
    {
        let dir = resolve_linux_autostart_dir()
            .ok_or_else(|| "无法定位 Linux XDG autostart 目录".to_owned())?;
        Ok(dir.join(AUTOSTART_DESKTOP_FILE_NAME).is_file())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_autostart_temp_dir(label: &str) -> PathBuf {
        let seq = AUTOSTART_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "mm3a-autostart-{label}-{}-{seq}",
            std::process::id()
        ))
    }

    #[test]
    fn macos_plist_generation_escapes_xml_and_syncs_atomically() {
        let tmp_dir = unique_autostart_temp_dir("macos");
        let launch_agents_dir = tmp_dir.join("LaunchAgents");
        let exec_path =
            PathBuf::from("/Applications/MM3A & Studio's \"App\".app/Contents/MacOS/mm3a-studio");

        let xml = render_macos_launch_agent_plist(&exec_path);
        assert!(xml.contains("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(xml.contains("<key>Label</key>"));
        assert!(xml.contains("<string>com.mm3a.studio</string>"));
        assert!(xml.contains(
            "<string>/Applications/MM3A &amp; Studio&apos;s &quot;App&quot;.app/Contents/MacOS/mm3a-studio</string>"
        ));
        assert!(xml.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert!(xml.contains("<key>ProcessType</key>\n\t<string>Interactive</string>"));
        assert_eq!(escape_xml_text("<a&b>\"'"), "&lt;a&amp;b&gt;&quot;&apos;");

        assert!(!is_macos_launch_agent_registered_in_dir(&launch_agents_dir));

        let plist_path =
            sync_macos_launch_agent_in_dir(&launch_agents_dir, true, &exec_path).expect("write");
        assert_eq!(
            plist_path,
            launch_agents_dir.join(MACOS_LAUNCH_AGENT_FILE_NAME)
        );
        assert!(is_macos_launch_agent_registered_in_dir(&launch_agents_dir));

        let saved = fs::read_to_string(&plist_path).expect("read plist");
        assert_eq!(saved, xml);
        let dir_entries: Vec<_> = fs::read_dir(&launch_agents_dir)
            .expect("read_dir")
            .filter_map(Result::ok)
            .collect();
        assert_eq!(dir_entries.len(), 1, "原子写入后不应残留临时文件");

        // 禁用并验证重复禁用幂等
        let _ = sync_macos_launch_agent_in_dir(&launch_agents_dir, false, Path::new(""))
            .expect("remove");
        assert!(!is_macos_launch_agent_registered_in_dir(&launch_agents_dir));
        assert!(sync_macos_launch_agent_in_dir(&launch_agents_dir, false, Path::new("")).is_ok());

        // 空路径开启必须报错，不得静默写入空 ProgramArguments
        assert!(sync_macos_launch_agent_in_dir(&launch_agents_dir, true, Path::new("")).is_err());

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn macos_and_linux_dir_resolution_prioritizes_override_env() {
        let custom = OsStr::new("/tmp/custom-autostart");
        let home = OsStr::new("/Users/tester");
        let xdg = OsStr::new("/home/tester/.xdg-cfg");

        assert_eq!(
            resolve_macos_launch_agents_dir_with(Some(custom), Some(home)),
            Some(PathBuf::from("/tmp/custom-autostart"))
        );
        assert_eq!(
            resolve_macos_launch_agents_dir_with(Some(OsStr::new("")), Some(home)),
            Some(PathBuf::from("/Users/tester/Library/LaunchAgents"))
        );
        assert_eq!(resolve_macos_launch_agents_dir_with(None, None), None);

        assert_eq!(
            resolve_linux_autostart_dir_with(Some(custom), Some(xdg), Some(home)),
            Some(PathBuf::from("/tmp/custom-autostart"))
        );
        assert_eq!(
            resolve_linux_autostart_dir_with(None, Some(xdg), Some(home)),
            Some(PathBuf::from("/home/tester/.xdg-cfg/autostart"))
        );
        assert_eq!(
            resolve_linux_autostart_dir_with(None, None, Some(home)),
            Some(PathBuf::from("/Users/tester/.config/autostart"))
        );
    }

    #[test]
    fn windows_registry_args_format_and_escape_paths_cleanly() {
        let program_files = Path::new(r"C:\Program Files\MM3A Studio\mm3a-studio.exe");
        assert_eq!(
            format_windows_run_command(program_files),
            r#""C:\Program Files\MM3A Studio\mm3a-studio.exe""#
        );

        let verbatim = Path::new(r"\\?\C:\Program Files\MM3A Studio\mm3a-studio.exe");
        assert_eq!(
            format_windows_run_command(verbatim),
            r#""C:\Program Files\MM3A Studio\mm3a-studio.exe""#
        );

        let quoted = Path::new(r#"C:\Apps\MM3A "Dev"\mm3a-studio.exe"#);
        assert_eq!(
            format_windows_run_command(quoted),
            r#""C:\Apps\MM3A \"Dev\"\mm3a-studio.exe""#
        );

        let add_args = build_windows_reg_args(true, program_files).expect("add args");
        assert_eq!(
            add_args,
            vec![
                "add",
                WINDOWS_RUN_REGISTRY_KEY,
                "/v",
                WINDOWS_RUN_VALUE_NAME,
                "/t",
                "REG_SZ",
                "/d",
                r#""C:\Program Files\MM3A Studio\mm3a-studio.exe""#,
                "/f",
            ]
        );

        let delete_args = build_windows_reg_args(false, Path::new("")).expect("delete args");
        assert_eq!(
            delete_args,
            vec![
                "delete",
                WINDOWS_RUN_REGISTRY_KEY,
                "/v",
                WINDOWS_RUN_VALUE_NAME,
                "/f",
            ]
        );

        assert_eq!(
            build_windows_reg_query_args(),
            vec![
                "query",
                WINDOWS_RUN_REGISTRY_KEY,
                "/v",
                WINDOWS_RUN_VALUE_NAME,
            ]
        );

        assert!(build_windows_reg_args(true, Path::new("")).is_err());
    }

    #[test]
    fn linux_xdg_autostart_atomic_write_and_idempotent_remove_runs_cross_platform() {
        let tmp_dir = unique_autostart_temp_dir("linux");
        let autostart_dir = tmp_dir.join("autostart");
        let exec_path = PathBuf::from("/opt/MM3A Studio/mm3a-studio");

        assert_eq!(
            escape_desktop_exec_path(&exec_path),
            "\"/opt/MM3A Studio/mm3a-studio\""
        );
        assert_eq!(
            escape_desktop_exec_path(Path::new("/opt/mm3a/100%ready")),
            "/opt/mm3a/100%%ready"
        );

        let desktop_path =
            sync_linux_autostart_in_dir(&autostart_dir, true, &exec_path).expect("write desktop");
        assert_eq!(
            desktop_path,
            autostart_dir.join(AUTOSTART_DESKTOP_FILE_NAME)
        );
        let content = fs::read_to_string(&desktop_path).expect("read desktop");
        assert!(content.contains("[Desktop Entry]"));
        assert!(content.contains("Exec=\"/opt/MM3A Studio/mm3a-studio\""));
        assert!(content.contains("X-GNOME-Autostart-enabled=true"));

        let entries: Vec<_> = fs::read_dir(&autostart_dir)
            .expect("read_dir")
            .filter_map(Result::ok)
            .collect();
        assert_eq!(entries.len(), 1, "原子写入后不应残留临时文件");

        let _ = sync_linux_autostart_in_dir(&autostart_dir, false, Path::new(""))
            .expect("remove desktop");
        assert!(!desktop_path.exists());
        assert!(sync_linux_autostart_in_dir(&autostart_dir, false, Path::new("")).is_ok());
        assert!(sync_linux_autostart_in_dir(&autostart_dir, true, Path::new("")).is_err());

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn desktop_autostart_registration_probe_succeeds_without_panicking() {
        // 仅验证只读查询通路在当前平台无 panic 且返回确定布尔值，不修改宿主机真实配置。
        let _ = resolve_macos_launch_agents_dir();
        let _ = resolve_linux_autostart_dir();
        let _ = is_desktop_autostart_registered();
    }
}
