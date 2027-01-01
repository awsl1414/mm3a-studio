//! 应用安装来源检测与包管理器升级命令解析模块。
//!
//! 设计约束：
//! - 100% 只读与签名安全：绝不向 `.app` 或系统目录写入任何探测文件；
//! - 所有分支均通过纯函数 `detect_install_source_from_probes` 驱动，支持离线全覆盖单测；
//! - 包管理器托管安装（Homebrew Cask / Pacman / DEB / RPM）与非 `AppImage` 的桌面 Linux
//!   强制关闭应用内覆写安装（Fail-Closed），交由对应包管理器接管升级。

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::CommandError;

#[cfg(target_os = "macos")]
const HOMEBREW_CASKROOM_DIRS: [&str; 2] = [
    "/opt/homebrew/Caskroom/mm3a-studio",
    "/usr/local/Caskroom/mm3a-studio",
];

#[cfg(target_os = "linux")]
const LINUX_INSTALL_SOURCE_MARKER_PATH: &str = "/usr/share/mm3a-studio/install-source.txt";
#[cfg(target_os = "linux")]
const PACMAN_LOCAL_DB_DIR: &str = "/var/lib/pacman/local";
#[cfg(target_os = "linux")]
const DPKG_INFO_DIR: &str = "/var/lib/dpkg/info";
#[cfg(target_os = "linux")]
const RPM_DB_DIRS: [&str; 2] = ["/var/lib/rpm", "/usr/lib/sysimage/rpm"];

/// 应用安装分发渠道（与前端 `AppUpdateInstallSource` 保持 1:1 单源契约）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AppUpdateInstallSource {
    /// 独立安装（macOS DMG、Windows NSIS、Linux `AppImage`），允许按能力执行应用内验签自升级。
    Direct,
    /// macOS Homebrew Cask 托管安装。
    HomebrewCask,
    /// Arch Linux / Manjaro / Arch ARM（Pacman / AUR）托管安装。
    Pacman,
    /// Debian / Ubuntu `.deb` 托管安装。
    Deb,
    /// Fedora / openSUSE / RHEL `.rpm` 托管安装。
    Rpm,
    /// Android / iOS 移动端安装。
    Mobile,
}

impl AppUpdateInstallSource {
    pub const fn is_package_manager(self) -> bool {
        matches!(
            self,
            Self::HomebrewCask | Self::Pacman | Self::Deb | Self::Rpm
        )
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::HomebrewCask => "homebrew_cask",
            Self::Pacman => "pacman",
            Self::Deb => "deb",
            Self::Rpm => "rpm",
            Self::Mobile => "mobile",
        }
    }
}

/// Arch Pacman / AUR 细粒度包形态，决定推荐升级命令。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacmanPackageKind {
    /// AUR 预览通道包 `mm3a-studio-pre-bin`。
    AurPreBin,
    /// AUR 正式通道包 `mm3a-studio-bin`。
    AurBin,
    /// 标准 `mm3a-studio` 或离线 `.pkg.tar.zst` 包。
    LocalPkg,
}

/// 参与来源判定的目标操作系统类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Macos,
    Linux,
    Windows,
    Android,
    Ios,
    Other,
}

impl TargetOs {
    pub fn from_env_os(os: &str) -> Self {
        match os {
            "macos" => Self::Macos,
            "linux" => Self::Linux,
            "windows" => Self::Windows,
            "android" => Self::Android,
            "ios" => Self::Ios,
            _ => Self::Other,
        }
    }

    pub fn current() -> Self {
        Self::from_env_os(std::env::consts::OS)
    }
}

/// 只读环境探针快照（供纯函数 `detect_install_source_from_probes` 离线测试）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallSourceProbe {
    pub target_os: TargetOs,
    pub target_arch: String,
    pub exe_path: Option<String>,
    pub appimage_env: Option<String>,
    pub homebrew_caskroom_exists: bool,
    pub linux_install_source_marker: Option<String>,
    pub pacman_local_entries: Vec<String>,
    pub dpkg_info_entries: Vec<String>,
    pub rpm_db_present: bool,
}

impl InstallSourceProbe {
    /// 仅包含当前平台默认元信息的空探针，用作阻塞任务异常时的保守回退。
    pub fn fallback_current_os() -> Self {
        Self {
            target_os: TargetOs::current(),
            target_arch: std::env::consts::ARCH.to_owned(),
            exe_path: None,
            appimage_env: None,
            homebrew_caskroom_exists: false,
            linux_install_source_marker: None,
            pacman_local_entries: Vec::new(),
            dpkg_info_entries: Vec::new(),
            rpm_db_present: false,
        }
    }
}

/// 安装来源判定结果与升级能力结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedInstallSource {
    pub source: AppUpdateInstallSource,
    /// 是否允许通过 Tauri 原生更新器执行应用内下载与原地安装。
    pub allows_auto_install: bool,
    pub pacman_package: Option<PacmanPackageKind>,
    pub arch: String,
}

impl DetectedInstallSource {
    /// 按安装来源与目标 Release tag 生成包管理器升级命令；独立安装与移动端返回 `None`。
    pub fn package_manager_command(&self, tag_name: Option<&str>) -> Option<String> {
        let normalized_tag = tag_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("<tag>");

        match self.source {
            AppUpdateInstallSource::HomebrewCask => {
                Some("brew upgrade --cask mm3a-studio".to_owned())
            }
            AppUpdateInstallSource::Pacman => match self.pacman_package {
                Some(PacmanPackageKind::AurPreBin) => {
                    Some("yay -Syu mm3a-studio-pre-bin".to_owned())
                }
                Some(PacmanPackageKind::AurBin) => Some("yay -Syu mm3a-studio-bin".to_owned()),
                Some(PacmanPackageKind::LocalPkg) | None => Some(format!(
                    "sudo pacman -U ./MM3A-Studio-{normalized_tag}-{}.pkg.tar.zst",
                    self.arch
                )),
            },
            AppUpdateInstallSource::Deb => {
                let arch = deb_arch_for(&self.arch);
                Some(format!(
                    "sudo apt install ./MM3A-Studio-{normalized_tag}-{arch}.deb"
                ))
            }
            AppUpdateInstallSource::Rpm => Some(format!(
                "sudo dnf upgrade ./MM3A-Studio-{normalized_tag}-{}.rpm",
                self.arch
            )),
            AppUpdateInstallSource::Direct | AppUpdateInstallSource::Mobile => None,
        }
    }
}

fn deb_arch_for(rust_arch: &str) -> &str {
    match rust_arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    }
}

fn is_in_homebrew_caskroom(path: &str) -> bool {
    const PREFIXES: [&str; 2] = [
        "/opt/homebrew/Caskroom/mm3a-studio",
        "/usr/local/Caskroom/mm3a-studio",
    ];
    PREFIXES
        .iter()
        .any(|prefix| path == *prefix || path.starts_with(&format!("{prefix}/")))
}

fn is_in_applications_bundle(path: &str) -> bool {
    const APP_BUNDLE: &str = "/Applications/MM3A Studio.app";
    path == APP_BUNDLE || path.starts_with(&format!("{APP_BUNDLE}/"))
}

fn is_system_linux_bin_path(path: &str) -> bool {
    path.starts_with("/usr/bin/")
        || path.starts_with("/usr/lib/")
        || path.starts_with("/usr/libexec/")
}

fn detect_pacman_package_kind(entries: &[String]) -> Option<PacmanPackageKind> {
    if entries
        .iter()
        .any(|e| e.starts_with("mm3a-studio-pre-bin-"))
    {
        return Some(PacmanPackageKind::AurPreBin);
    }
    if entries.iter().any(|e| e.starts_with("mm3a-studio-bin-")) {
        return Some(PacmanPackageKind::AurBin);
    }
    if entries.iter().any(|e| e.starts_with("mm3a-studio-")) {
        return Some(PacmanPackageKind::LocalPkg);
    }
    None
}

fn has_dpkg_mm3a_entry(entries: &[String]) -> bool {
    entries.iter().any(|e| {
        e.starts_with("mm3a-studio")
            && std::path::Path::new(e)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("list"))
    })
}

/// 纯函数：根据只读系统探针确定性判定应用安装来源与自升级许可。
pub fn detect_install_source_from_probes(probe: &InstallSourceProbe) -> DetectedInstallSource {
    let arch = probe.target_arch.clone();
    match probe.target_os {
        TargetOs::Macos => {
            let is_cask = probe.exe_path.as_deref().is_some_and(|exe| {
                is_in_homebrew_caskroom(exe)
                    || (is_in_applications_bundle(exe) && probe.homebrew_caskroom_exists)
            });
            if is_cask {
                DetectedInstallSource {
                    source: AppUpdateInstallSource::HomebrewCask,
                    allows_auto_install: false,
                    pacman_package: None,
                    arch,
                }
            } else {
                DetectedInstallSource {
                    source: AppUpdateInstallSource::Direct,
                    allows_auto_install: true,
                    pacman_package: None,
                    arch,
                }
            }
        }
        TargetOs::Linux => detect_linux_install_source(probe, arch),
        TargetOs::Windows => DetectedInstallSource {
            source: AppUpdateInstallSource::Direct,
            allows_auto_install: true,
            pacman_package: None,
            arch,
        },
        TargetOs::Android | TargetOs::Ios => DetectedInstallSource {
            source: AppUpdateInstallSource::Mobile,
            allows_auto_install: false,
            pacman_package: None,
            arch,
        },
        TargetOs::Other => DetectedInstallSource {
            source: AppUpdateInstallSource::Direct,
            allows_auto_install: false,
            pacman_package: None,
            arch,
        },
    }
}

fn detect_linux_install_source(probe: &InstallSourceProbe, arch: String) -> DetectedInstallSource {
    if probe
        .appimage_env
        .as_deref()
        .is_some_and(|val| !val.trim().is_empty())
    {
        return DetectedInstallSource {
            source: AppUpdateInstallSource::Direct,
            allows_auto_install: true,
            pacman_package: None,
            arch,
        };
    }

    if let Some(marker) = probe
        .linux_install_source_marker
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
    {
        match marker.as_str() {
            "pacman" => {
                let kind = detect_pacman_package_kind(&probe.pacman_local_entries)
                    .unwrap_or(PacmanPackageKind::LocalPkg);
                return DetectedInstallSource {
                    source: AppUpdateInstallSource::Pacman,
                    allows_auto_install: false,
                    pacman_package: Some(kind),
                    arch,
                };
            }
            "deb" => {
                return DetectedInstallSource {
                    source: AppUpdateInstallSource::Deb,
                    allows_auto_install: false,
                    pacman_package: None,
                    arch,
                };
            }
            "rpm" => {
                return DetectedInstallSource {
                    source: AppUpdateInstallSource::Rpm,
                    allows_auto_install: false,
                    pacman_package: None,
                    arch,
                };
            }
            _ => {}
        }
    }

    if let Some(kind) = detect_pacman_package_kind(&probe.pacman_local_entries) {
        return DetectedInstallSource {
            source: AppUpdateInstallSource::Pacman,
            allows_auto_install: false,
            pacman_package: Some(kind),
            arch,
        };
    }

    if has_dpkg_mm3a_entry(&probe.dpkg_info_entries) {
        return DetectedInstallSource {
            source: AppUpdateInstallSource::Deb,
            allows_auto_install: false,
            pacman_package: None,
            arch,
        };
    }

    if probe.rpm_db_present
        && probe
            .exe_path
            .as_deref()
            .is_some_and(is_system_linux_bin_path)
    {
        return DetectedInstallSource {
            source: AppUpdateInstallSource::Rpm,
            allows_auto_install: false,
            pacman_package: None,
            arch,
        };
    }

    // Tauri Linux 原生更新器仅支持 AppImage；其余未命中包管理器的 Linux 形态同样关闭自动覆写。
    DetectedInstallSource {
        source: AppUpdateInstallSource::Direct,
        allows_auto_install: false,
        pacman_package: None,
        arch,
    }
}

/// Fail-Closed 硬拦截：包管理器托管、移动端及非 `AppImage` 桌面 Linux 严禁执行应用内覆写安装。
pub fn ensure_in_app_install_allowed(
    detected: &DetectedInstallSource,
    tag_name: Option<&str>,
) -> Result<(), CommandError> {
    if detected.source == AppUpdateInstallSource::Mobile {
        return Err(CommandError::unsupported_platform_capability(
            "app_self_update_install",
            "mobile_auto_install_unsupported",
            "移动端不支持应用内原地覆写安装，请通过官方 Release 页面或 APK 链接完成更新",
        ));
    }

    if detected.source.is_package_manager() {
        let command = detected.package_manager_command(tag_name);
        return Err(CommandError::managed_by_package_manager(
            detected.source.as_str(),
            command.as_deref(),
        ));
    }

    if !detected.allows_auto_install {
        return Err(CommandError::invalid_args(
            "当前运行形态不支持应用内自动更新，请前往官方发布页下载安装包",
            Some(json!({
                "reason": "app_update_unavailable",
                "installSource": detected.source.as_str(),
            })),
        ));
    }

    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn current_exe_string() -> Option<String> {
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(target_os = "linux")]
fn read_matching_dir_entries(dir: &str, prefix: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(prefix))
        .collect()
}

fn collect_current_install_probe() -> InstallSourceProbe {
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    let mut probe = InstallSourceProbe::fallback_current_os();
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    let probe = InstallSourceProbe::fallback_current_os();

    #[cfg(target_os = "macos")]
    {
        probe.exe_path = current_exe_string();
        probe.homebrew_caskroom_exists = HOMEBREW_CASKROOM_DIRS
            .iter()
            .any(|dir| std::path::Path::new(dir).is_dir());
    }

    #[cfg(target_os = "linux")]
    {
        probe.exe_path = current_exe_string();
        probe.appimage_env = std::env::var("APPIMAGE").ok();
        probe.linux_install_source_marker =
            std::fs::read_to_string(LINUX_INSTALL_SOURCE_MARKER_PATH).ok();
        probe.pacman_local_entries = read_matching_dir_entries(PACMAN_LOCAL_DB_DIR, "mm3a-studio");
        probe.dpkg_info_entries = read_matching_dir_entries(DPKG_INFO_DIR, "mm3a-studio");
        probe.rpm_db_present = RPM_DB_DIRS
            .iter()
            .any(|dir| std::path::Path::new(dir).is_dir());
    }

    #[cfg(target_os = "windows")]
    {
        probe.exe_path = current_exe_string();
    }

    probe
}

/// 同步只读检测当前进程的安装来源（仅在阻塞线程池或离线测试中调用）。
pub fn detect_current_install_source() -> DetectedInstallSource {
    let probe = collect_current_install_probe();
    detect_install_source_from_probes(&probe)
}

/// 在阻塞线程池中执行只读安装来源探测，保持异步运行时零阻塞。
pub async fn detect_current_install_source_async() -> DetectedInstallSource {
    tokio::task::spawn_blocking(detect_current_install_source)
        .await
        .unwrap_or_else(|_| {
            detect_install_source_from_probes(&InstallSourceProbe::fallback_current_os())
        })
}
