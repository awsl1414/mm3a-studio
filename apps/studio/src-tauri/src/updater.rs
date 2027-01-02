//! 基于 GitHub Releases 的跨平台应用自升级引擎（Desktop Ed25519 Minisign 验签自更新 + Mobile 检新引导）。
//!
//! 核心安全与工程边界：
//! - 严格限定 HTTPS + GitHub 官方域名白名单（含重定向逐跳校验），零任意 URL SSRF 风险；
//! - `v0.x` Pre-release 与 `v1.0+` Stable 双轨 `SemVer` 比较，自动解析目标 Release 的 `latest.json` 资产直链；
//! - ADR-005 硬件防变砖硬门禁：BLE `FF15` OTA 活动期间（握手/流式传输/≥5 s 保连期）严禁下载安装或重启应用，
//!   立即返回稳定错误码 `OTA_IN_PROGRESS_BLOCKED`。

#[cfg(desktop)]
use std::sync::Arc;
#[cfg(desktop)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::redirect::Policy as RedirectPolicy;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::AppHandle;
#[cfg(desktop)]
use tauri::Emitter;
#[cfg(desktop)]
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::Mutex;
use url::Url;

use crate::dto::PlatformCapabilities;
use crate::error::CommandError;
use crate::state::StudioState;
use crate::updater_source::{
    AppUpdateInstallSource, detect_current_install_source_async, ensure_in_app_install_allowed,
};

/// 目标 GitHub Releases 仓库标识。
pub const GITHUB_REPO: &str = "awsl1414/mm3a-studio";
/// GitHub Releases 列表查询端点（含 Pre-release，最新 50 条，防止连续 RC 挤出最新稳定版）。
pub const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/awsl1414/mm3a-studio/releases?per_page=50";
/// GitHub Releases 网页兜底入口。
pub const GITHUB_RELEASES_PAGE_URL: &str = "https://github.com/awsl1414/mm3a-studio/releases";
/// 桌面端流式下载与安装进度事件名。
#[cfg(desktop)]
pub const APP_UPDATE_PROGRESS_EVENT: &str = "app-update-progress";

const UPDATER_USER_AGENT: &str = concat!("mm3a-studio/", env!("CARGO_PKG_VERSION"));
const UPDATER_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const UPDATER_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_REDIRECT_HOPS: usize = 5;
const MAX_RELEASE_NOTES_CHARS: usize = 4_000;
const LATEST_MANIFEST_ASSET_NAME: &str = "latest.json";

/// 允许访问与跳转的 GitHub 官方主机白名单（防 Blind SSRF 与开放重定向）。
const ALLOWED_UPDATE_HOSTS: [&str; 4] = [
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// GitHub Releases API 资产模型（最小必要字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
}

/// GitHub Releases API 发行条目模型（最小必要字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubReleaseRecord {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub published_at: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<GitHubReleaseAsset>,
}

/// `check_app_update` 强类型响应 DTO（桌面端与移动端共用单源契约）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub tag_name: Option<String>,
    pub update_available: bool,
    pub is_prerelease: bool,
    pub can_auto_install: bool,
    pub install_source: AppUpdateInstallSource,
    pub package_manager_command: Option<String>,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub release_url: String,
    pub manifest_url: Option<String>,
    pub android_apk_url: Option<String>,
    pub checked_at_ms: u64,
    pub platform: String,
}

/// `app-update-progress` 阶段字面量契约（与运行时发送值严格 1:1 对齐）。
#[cfg(feature = "dto-schema")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AppUpdateProgressStage {
    Downloading,
    Verifying,
    Installing,
    ReadyToRestart,
}

/// `app-update-progress` 实时进度事件载荷。
#[cfg(any(desktop, feature = "dto-schema"))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateProgressEvent {
    #[cfg_attr(feature = "dto-schema", schemars(with = "AppUpdateProgressStage"))]
    pub stage: String,
    pub version: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
}

/// `install_app_update` 安装结果 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInstallResult {
    pub installed_version: String,
    pub ready_to_restart: bool,
    pub restarted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectedRelease {
    pub version: Version,
    pub tag_name: String,
    pub is_prerelease: bool,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub release_url: String,
    pub manifest_url: Option<String>,
    pub android_apk_url: Option<String>,
}

#[derive(Debug, Default)]
struct UpdaterRuntimeInner {
    last_check: Option<AppUpdateCheckResult>,
    pending_manifest_url: Option<String>,
    pending_version: Option<String>,
    ready_to_restart: bool,
}

/// 应用自升级运行时状态（使用 `tokio::sync::Mutex`，严禁持有 `std::sync::Mutex` 跨越网络或磁盘 I/O）。
#[derive(Debug, Default)]
pub struct AppUpdaterRuntimeState {
    inner: Mutex<UpdaterRuntimeInner>,
    #[cfg(desktop)]
    installing: Arc<AtomicBool>,
}

#[cfg(desktop)]
struct InstallingGuard(Arc<AtomicBool>);

#[cfg(desktop)]
impl Drop for InstallingGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[cfg(desktop)]
impl AppUpdaterRuntimeState {
    fn try_acquire_installing_guard(&self) -> Option<InstallingGuard> {
        self.installing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| InstallingGuard(Arc::clone(&self.installing)))
    }
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|dur| u64::try_from(dur.as_millis()).ok())
        .unwrap_or(0)
}

/// ADR-005 硬件防变砖硬门禁：BLE `FF15` OTA 期间严禁安装更新或重启应用。
pub fn ensure_not_in_ota(state: &StudioState, action: &'static str) -> Result<(), CommandError> {
    if state.is_ota_in_progress() {
        return Err(CommandError::ota_in_progress_blocked(action));
    }
    Ok(())
}

fn contains_shell_or_control_chars(raw: &str, reject_query_amp_and_percent: bool) -> bool {
    raw.chars().any(|ch| {
        ch.is_control()
            || ch.is_whitespace()
            || matches!(
                ch,
                '|' | '^' | '!' | '<' | '>' | '(' | ')' | '"' | '\'' | '`' | ';' | '$' | '\\'
            )
            || (reject_query_amp_and_percent && matches!(ch, '&' | '%' | ','))
    })
}

fn validate_github_repo_path_and_chars(host_lower: &str, parsed: &Url) -> Result<(), CommandError> {
    let path = parsed.path();
    let expected_repo_prefix = format!("/{GITHUB_REPO}");
    let expected_api_prefix = format!("/repos/{GITHUB_REPO}/");
    if host_lower == "github.com" {
        if path != expected_repo_prefix && !path.starts_with(&format!("{expected_repo_prefix}/")) {
            return Err(CommandError::invalid_args(
                "GitHub 更新链接必须指向官方 awsl1414/mm3a-studio 仓库",
                Some(json!({ "reason": "app_update_url_rejected", "host": host_lower })),
            ));
        }
        if contains_shell_or_control_chars(parsed.as_str(), true) {
            return Err(CommandError::invalid_args(
                "GitHub 页面链接包含不允许的特殊元字符",
                Some(json!({
                    "reason": "app_update_url_rejected",
                    "detail": "forbidden_url_characters",
                })),
            ));
        }
    }
    if host_lower == "api.github.com" {
        if !path.starts_with(&expected_api_prefix) {
            return Err(CommandError::invalid_args(
                "GitHub API 更新链接必须指向官方 awsl1414/mm3a-studio 仓库",
                Some(json!({ "reason": "app_update_url_rejected", "host": host_lower })),
            ));
        }
        if contains_shell_or_control_chars(parsed.as_str(), true) {
            return Err(CommandError::invalid_args(
                "GitHub API 更新链接包含不允许的特殊元字符",
                Some(json!({
                    "reason": "app_update_url_rejected",
                    "detail": "forbidden_url_characters",
                })),
            ));
        }
    }
    Ok(())
}

/// 严格校验更新请求或跳转 URL：仅允许默认端口 HTTPS 且主机位于官方 GitHub 白名单内。
pub fn validate_allowed_update_url(raw: &str) -> Result<Url, CommandError> {
    let trimmed = raw.trim();
    if contains_shell_or_control_chars(trimmed, false) {
        return Err(CommandError::invalid_args(
            "更新链接包含非法控制字符或命令注入元字符",
            Some(json!({
                "reason": "app_update_url_rejected",
                "detail": "forbidden_url_characters",
            })),
        ));
    }
    let parsed = Url::parse(trimmed).map_err(|err| {
        CommandError::invalid_args(
            format!("更新链接格式无效：{err}"),
            Some(json!({ "reason": "app_update_url_rejected", "detail": "malformed_url" })),
        )
    })?;
    if contains_shell_or_control_chars(parsed.as_str(), false) {
        return Err(CommandError::invalid_args(
            "规范化后的更新链接包含非法字符",
            Some(json!({
                "reason": "app_update_url_rejected",
                "detail": "forbidden_url_characters",
            })),
        ));
    }
    if parsed.scheme() != "https" {
        return Err(CommandError::invalid_args(
            "更新链接仅允许使用 HTTPS 协议",
            Some(json!({ "reason": "app_update_url_rejected", "detail": "non_https_scheme" })),
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CommandError::invalid_args(
            "更新链接不允许携带内嵌凭据",
            Some(json!({
                "reason": "app_update_url_rejected",
                "detail": "embedded_credentials",
            })),
        ));
    }
    if parsed.port().is_some() {
        return Err(CommandError::invalid_args(
            "更新链接不允许指定非标准端口",
            Some(json!({ "reason": "app_update_url_rejected", "detail": "non_default_port" })),
        ));
    }
    let Some(host) = parsed.host_str() else {
        return Err(CommandError::invalid_args(
            "更新链接缺少有效主机名",
            Some(json!({ "reason": "app_update_url_rejected", "detail": "missing_host" })),
        ));
    };
    let host_lower = host.to_ascii_lowercase();
    if !ALLOWED_UPDATE_HOSTS.contains(&host_lower.as_str()) {
        return Err(CommandError::invalid_args(
            format!("更新链接主机 `{host_lower}` 不在官方 GitHub 白名单内"),
            Some(json!({ "reason": "app_update_url_rejected", "host": host_lower })),
        ));
    }
    validate_github_repo_path_and_chars(&host_lower, &parsed)?;
    Ok(parsed)
}

/// 面向系统浏览器打开的额外严格校验：拒绝任意命令分隔/环境变量展开字符，且仅允许官方仓库发布页或下载直链。
pub fn validate_browser_open_update_url(raw: &str) -> Result<Url, CommandError> {
    let parsed = validate_allowed_update_url(raw)?;
    if contains_shell_or_control_chars(parsed.as_str(), true) {
        return Err(CommandError::invalid_args(
            "待打开的更新链接包含非法命令分隔符或展开字符",
            Some(json!({
                "reason": "app_update_url_rejected",
                "detail": "forbidden_url_characters",
            })),
        ));
    }
    if parsed.host_str().is_some_and(|h| {
        h.eq_ignore_ascii_case("objects.githubusercontent.com")
            || h.eq_ignore_ascii_case("release-assets.githubusercontent.com")
    }) && !parsed
        .path()
        .starts_with("/github-production-release-asset-")
    {
        return Err(CommandError::invalid_args(
            "GitHub 资产下载链接路径不符合官方 Release 资产规范",
            Some(json!({
                "reason": "app_update_url_rejected",
                "detail": "invalid_asset_path",
            })),
        ));
    }
    Ok(parsed)
}

/// 解析 Release tag（支持 `v0.2.0` / `0.2.0` / `v0.2.0-rc.1`）为严格 `semver::Version`。
pub fn parse_semver_tag(tag: &str) -> Result<Version, CommandError> {
    let cleaned = tag.trim().trim_start_matches(['v', 'V']);
    Version::parse(cleaned).map_err(|err| {
        CommandError::invalid_args(
            format!("无法解析版本号 `{tag}`：{err}"),
            Some(json!({
                "reason": "app_update_invalid_version",
                "rawTag": tag,
            })),
        )
    })
}

fn sanitize_release_notes(raw: Option<&str>) -> Option<String> {
    let text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    let char_count = text.chars().count();
    if char_count <= MAX_RELEASE_NOTES_CHARS {
        return Some(text.to_owned());
    }
    let truncated: String = text.chars().take(MAX_RELEASE_NOTES_CHARS).collect();
    Some(format!("{truncated}\n…"))
}

fn pick_android_apk_url(assets: &[GitHubReleaseAsset]) -> Option<String> {
    let mut fallback: Option<String> = None;
    for asset in assets {
        if !std::path::Path::new(&asset.name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("apk"))
        {
            continue;
        }
        let lower = asset.name.to_ascii_lowercase();
        let Ok(validated) = validate_allowed_update_url(&asset.browser_download_url) else {
            continue;
        };
        if lower.contains("arm64") || lower.contains("aarch64") {
            return Some(validated.into());
        }
        if fallback.is_none() {
            fallback = Some(validated.into());
        }
    }
    fallback
}

fn pick_manifest_url(assets: &[GitHubReleaseAsset]) -> Option<String> {
    assets.iter().find_map(|asset| {
        if asset.name == LATEST_MANIFEST_ASSET_NAME {
            validate_allowed_update_url(&asset.browser_download_url)
                .ok()
                .map(String::from)
        } else {
            None
        }
    })
}

/// 从 GitHub Releases 列表中按用户 Pre-release 偏好筛选高于 `current_ver` 的最新有效版本。
pub(crate) fn select_latest_release(
    releases: &[GitHubReleaseRecord],
    current_ver: &Version,
    include_prereleases: bool,
) -> Option<SelectedRelease> {
    let mut best: Option<SelectedRelease> = None;

    for release in releases {
        if release.draft {
            continue;
        }
        let Ok(remote_ver) = parse_semver_tag(&release.tag_name) else {
            continue;
        };
        let is_prerelease = release.prerelease || !remote_ver.pre.is_empty();
        if is_prerelease && !include_prereleases {
            continue;
        }
        if remote_ver <= *current_ver {
            continue;
        }

        let is_newer_than_best = best
            .as_ref()
            .is_none_or(|current_best| remote_ver > current_best.version);
        if !is_newer_than_best {
            continue;
        }

        let release_url = validate_allowed_update_url(&release.html_url).map_or_else(
            |_| format!("{GITHUB_RELEASES_PAGE_URL}/tag/{}", release.tag_name.trim()),
            String::from,
        );
        let manifest_url = pick_manifest_url(&release.assets);
        let android_apk_url = pick_android_apk_url(&release.assets);

        best = Some(SelectedRelease {
            version: remote_ver,
            tag_name: release.tag_name.trim().to_owned(),
            is_prerelease,
            release_notes: sanitize_release_notes(release.body.as_deref()),
            published_at: release
                .published_at
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            release_url,
            manifest_url,
            android_apk_url,
        });
    }

    best
}

fn build_updater_http_client() -> Result<reqwest::Client, CommandError> {
    let redirect_policy = RedirectPolicy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECT_HOPS {
            return attempt.error("too many redirects");
        }
        if validate_allowed_update_url(attempt.url().as_str()).is_err() {
            return attempt.error("redirect target rejected by GitHub host allowlist");
        }
        attempt.follow()
    });

    reqwest::Client::builder()
        .connect_timeout(UPDATER_CONNECT_TIMEOUT)
        .timeout(UPDATER_REQUEST_TIMEOUT)
        .user_agent(UPDATER_USER_AGENT)
        .redirect(redirect_policy)
        .build()
        .map_err(|err| {
            CommandError::transport_io(
                format!("初始化应用更新网络客户端失败：{err}"),
                Some(json!({
                    "reason": "app_update_network_failed",
                })),
            )
        })
}

async fn fetch_github_releases(api_url: &str) -> Result<Vec<GitHubReleaseRecord>, CommandError> {
    let validated_url = validate_allowed_update_url(api_url)?;
    let client = build_updater_http_client()?;
    let resp = client
        .get(validated_url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|err| {
            CommandError::transport_io(
                format!("请求 GitHub Releases 列表失败：{err}"),
                Some(json!({
                    "reason": "app_update_network_failed",
                })),
            )
        })?;

    let status = resp.status();
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        return Err(CommandError::transport_io(
            format!(
                "GitHub Releases API 访问频率受限（HTTP {}）",
                status.as_u16()
            ),
            Some(json!({
                "reason": "app_update_rate_limited",
                "status": status.as_u16(),
            })),
        ));
    }
    if !status.is_success() {
        return Err(CommandError::transport_io(
            format!(
                "GitHub Releases API 返回异常状态（HTTP {}）",
                status.as_u16()
            ),
            Some(json!({
                "reason": "app_update_network_failed",
                "status": status.as_u16(),
            })),
        ));
    }

    resp.json::<Vec<GitHubReleaseRecord>>()
        .await
        .map_err(|err| {
            CommandError::protocol_error(
                format!("解析 GitHub Releases 元数据失败：{err}"),
                Some(json!({
                    "reason": "app_update_decode_failed",
                })),
            )
        })
}

#[cfg(desktop)]
async fn probe_desktop_auto_install(
    app: &AppHandle,
    manifest_url: &str,
) -> Result<bool, CommandError> {
    let parsed_endpoint = validate_allowed_update_url(manifest_url)?;
    let updater = app
        .updater_builder()
        .endpoints(vec![parsed_endpoint])
        .map_err(|err| CommandError::internal(format!("配置桌面端更新清单地址失败：{err}")))?
        .timeout(UPDATER_REQUEST_TIMEOUT)
        .build()
        .map_err(|err| CommandError::internal(format!("初始化桌面端更新器失败：{err}")))?;

    match updater.check().await {
        Ok(Some(_)) => Ok(true),
        Ok(None) => Ok(false),
        Err(err) => {
            eprintln!("探测桌面端 updater latest.json 失败，降级为手动发布页引导：{err}");
            Ok(false)
        }
    }
}

/// 跨平台检查 GitHub Releases 新版本：
/// - 独立安装桌面端（DMG / NSIS / `AppImage`）在目标 Release 存在 `latest.json` 时探测原生 Minisign 验签自动更新能力；
/// - 包管理器托管安装（Homebrew Cask / Pacman / DEB / RPM）与非 `AppImage` 桌面 Linux 强制置 `can_auto_install = false`
///   并跳过 `latest.json` 探测，同时返回对应包管理器升级命令与新版发布元信息；
/// - 移动端返回版本元数据与下载/发布页链接（`installSource: "mobile"`, `canAutoInstall: false`）。
pub async fn check_app_update(
    app: &AppHandle,
    state: &StudioState,
    updater_state: &AppUpdaterRuntimeState,
    include_prereleases: Option<bool>,
) -> Result<AppUpdateCheckResult, CommandError> {
    let current_version_str = app.package_info().version.to_string();
    let current_ver = parse_semver_tag(&current_version_str)?;
    let effective_include_pre =
        include_prereleases.unwrap_or_else(|| state.app_update_preferences().include_prereleases);
    let platform = PlatformCapabilities::current().os;
    let detected_source = detect_current_install_source_async().await;

    let releases = fetch_github_releases(GITHUB_RELEASES_API_URL).await?;
    let selected = select_latest_release(&releases, &current_ver, effective_include_pre);

    let result = match selected {
        Some(rel) => {
            let package_manager_command =
                detected_source.package_manager_command(Some(&rel.tag_name));
            #[cfg(desktop)]
            let can_auto_install = detected_source.allows_auto_install
                && match rel.manifest_url.as_deref() {
                    Some(manifest_url) => probe_desktop_auto_install(app, manifest_url)
                        .await
                        .unwrap_or(false),
                    None => false,
                };
            #[cfg(not(desktop))]
            let can_auto_install = false;

            AppUpdateCheckResult {
                current_version: current_version_str,
                latest_version: Some(rel.version.to_string()),
                tag_name: Some(rel.tag_name),
                update_available: true,
                is_prerelease: rel.is_prerelease,
                can_auto_install,
                install_source: detected_source.source,
                package_manager_command,
                release_notes: rel.release_notes,
                published_at: rel.published_at,
                release_url: rel.release_url,
                manifest_url: rel.manifest_url,
                android_apk_url: rel.android_apk_url,
                checked_at_ms: now_unix_ms(),
                platform,
            }
        }
        None => AppUpdateCheckResult {
            current_version: current_version_str,
            latest_version: None,
            tag_name: None,
            update_available: false,
            is_prerelease: false,
            can_auto_install: false,
            install_source: detected_source.source,
            package_manager_command: detected_source.package_manager_command(None),
            release_notes: None,
            published_at: None,
            release_url: GITHUB_RELEASES_PAGE_URL.to_owned(),
            manifest_url: None,
            android_apk_url: None,
            checked_at_ms: now_unix_ms(),
            platform,
        },
    };

    {
        let mut inner = updater_state.inner.lock().await;
        inner.last_check = Some(result.clone());
        if result.update_available && result.can_auto_install {
            inner.pending_manifest_url.clone_from(&result.manifest_url);
            inner.pending_version.clone_from(&result.latest_version);
        } else {
            inner.pending_manifest_url = None;
            inner.pending_version = None;
            inner.ready_to_restart = false;
        }
    }

    Ok(result)
}

#[cfg(desktop)]
fn compute_percent(downloaded: u64, total: Option<u64>) -> Option<u8> {
    let total_bytes = total.filter(|&n| n > 0)?;
    let scaled = u128::from(downloaded.min(total_bytes))
        .saturating_mul(100)
        .checked_div(u128::from(total_bytes))?;
    u8::try_from(scaled.min(100)).ok()
}

/// 桌面端流式下载、Ed25519 Minisign 验签并安装应用更新；
/// 入口强制执行 ADR-005 BLE `FF15` OTA 阻断与包管理器 Fail-Closed 硬拦截，
/// 严禁原地覆写包管理器托管文件，并在下载前、安装前及重启前再次校验 OTA 状态。
pub async fn download_and_install_app_update(
    app: &AppHandle,
    state: &StudioState,
    updater_state: &AppUpdaterRuntimeState,
    auto_restart: bool,
) -> Result<AppUpdateInstallResult, CommandError> {
    ensure_not_in_ota(state, "install_app_update")?;

    let detected_source = detect_current_install_source_async().await;
    let last_tag = {
        let inner = updater_state.inner.lock().await;
        inner
            .last_check
            .as_ref()
            .and_then(|res| res.tag_name.clone())
    };
    ensure_in_app_install_allowed(&detected_source, last_tag.as_deref())?;

    #[cfg(not(desktop))]
    {
        let _ = (app, updater_state, auto_restart);
        Err(CommandError::unsupported_platform_capability(
            "app_self_update_install",
            "mobile_auto_install_unsupported",
            "移动端不支持应用内原地覆写安装，请通过官方 Release 页面或 APK 链接完成更新",
        ))
    }

    #[cfg(desktop)]
    {
        let Some(_installing_guard) = updater_state.try_acquire_installing_guard() else {
            return Err(CommandError::invalid_args(
                "已有应用更新下载安装任务正在进行中",
                Some(json!({
                    "reason": "app_update_in_progress",
                })),
            ));
        };
        let manifest_url = {
            let inner = updater_state.inner.lock().await;
            let Some(url) = inner.pending_manifest_url.clone() else {
                return Err(CommandError::invalid_args(
                    "当前版本暂未提供自动更新包，请先检查更新或前往发布页下载",
                    Some(json!({
                        "reason": "app_update_unavailable",
                    })),
                ));
            };
            url
        };

        let install_res = execute_desktop_download_and_install(app, state, &manifest_url).await;

        let mut inner = updater_state.inner.lock().await;
        match install_res {
            Ok(installed_version) => {
                inner.ready_to_restart = true;
                inner.pending_version = Some(installed_version.clone());
                drop(inner);

                let _ = app.emit(
                    APP_UPDATE_PROGRESS_EVENT,
                    &AppUpdateProgressEvent {
                        stage: "ready_to_restart".to_owned(),
                        version: installed_version.clone(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: Some(100),
                    },
                );

                if auto_restart {
                    ensure_not_in_ota(state, "restart_to_apply_update")?;
                    app.restart();
                }

                Ok(AppUpdateInstallResult {
                    installed_version,
                    ready_to_restart: true,
                    restarted: false,
                })
            }
            Err(err) => Err(err),
        }
    }
}

#[cfg(desktop)]
fn emit_update_progress(
    app: &AppHandle,
    stage: &str,
    version: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    percent: Option<u8>,
) {
    let _ = app.emit(
        APP_UPDATE_PROGRESS_EVENT,
        &AppUpdateProgressEvent {
            stage: stage.to_owned(),
            version: version.to_owned(),
            downloaded_bytes,
            total_bytes,
            percent,
        },
    );
}

#[cfg(desktop)]
fn map_download_error(err: &tauri_plugin_updater::Error) -> CommandError {
    let reason = if matches!(
        err,
        tauri_plugin_updater::Error::Minisign(_)
            | tauri_plugin_updater::Error::Base64(_)
            | tauri_plugin_updater::Error::SignatureUtf8(_)
    ) {
        "app_update_signature_failed"
    } else {
        "app_update_network_failed"
    };
    CommandError::transport_io(
        format!("下载或校验应用更新包失败：{err}"),
        Some(json!({
            "reason": reason,
        })),
    )
}

#[cfg(desktop)]
async fn execute_desktop_download_and_install(
    app: &AppHandle,
    state: &StudioState,
    manifest_url: &str,
) -> Result<String, CommandError> {
    let parsed_endpoint = validate_allowed_update_url(manifest_url)?;
    let updater = app
        .updater_builder()
        .endpoints(vec![parsed_endpoint])
        .map_err(|err| CommandError::internal(format!("配置桌面端更新清单地址失败：{err}")))?
        .build()
        .map_err(|err| CommandError::internal(format!("初始化桌面端更新器失败：{err}")))?;

    let update = updater
        .check()
        .await
        .map_err(|err| {
            CommandError::transport_io(
                format!("拉取更新清单失败：{err}"),
                Some(json!({ "reason": "app_update_network_failed" })),
            )
        })?
        .ok_or_else(|| {
            CommandError::invalid_args(
                "未发现适用于当前系统的可安装更新包",
                Some(json!({ "reason": "app_update_unavailable" })),
            )
        })?;

    ensure_not_in_ota(state, "install_app_update")?;
    let _ = validate_allowed_update_url(update.download_url.as_str())?;

    let target_version = update.version.clone();
    let app_for_progress = app.clone();
    let ver_for_progress = target_version.clone();
    let app_for_finish = app.clone();
    let ver_for_finish = target_version.clone();
    let downloaded_acc = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let downloaded_for_cb = std::sync::Arc::clone(&downloaded_acc);
    let downloaded_for_finish = std::sync::Arc::clone(&downloaded_acc);

    let bytes = update
        .download(
            move |chunk_len, content_len| {
                let added = u64::try_from(chunk_len).unwrap_or(0);
                let total_dl = downloaded_for_cb
                    .fetch_add(added, std::sync::atomic::Ordering::Relaxed)
                    .saturating_add(added);
                emit_update_progress(
                    &app_for_progress,
                    "downloading",
                    &ver_for_progress,
                    total_dl,
                    content_len,
                    compute_percent(total_dl, content_len),
                );
            },
            move || {
                let total_dl = downloaded_for_finish.load(std::sync::atomic::Ordering::Relaxed);
                emit_update_progress(
                    &app_for_finish,
                    "verifying",
                    &ver_for_finish,
                    total_dl,
                    Some(total_dl),
                    Some(100),
                );
            },
        )
        .await
        .map_err(|err| map_download_error(&err))?;

    // 下载与 Minisign 验签完成后、覆写安装前再次强制校验 OTA 状态（防下载期间启动了蓝牙刷机）。
    ensure_not_in_ota(state, "install_app_update")?;

    let byte_len = u64::try_from(bytes.len()).unwrap_or(0);
    emit_update_progress(
        app,
        "installing",
        &target_version,
        byte_len,
        Some(byte_len),
        Some(100),
    );

    tokio::task::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(|err| CommandError::internal(format!("异步安装应用更新包任务异常：{err}")))?
        .map_err(|err| CommandError::internal(format!("安装已验签应用更新包失败：{err}")))?;

    Ok(target_version)
}

/// 验证非 OTA 活动期后重启应用以生效新版本。
pub async fn restart_to_apply_update(
    app: &AppHandle,
    state: &StudioState,
    updater_state: &AppUpdaterRuntimeState,
) -> Result<(), CommandError> {
    ensure_not_in_ota(state, "restart_to_apply_update")?;

    #[cfg(not(desktop))]
    {
        let _ = (app, updater_state);
        Err(CommandError::unsupported_platform_capability(
            "app_self_update_restart",
            "mobile_auto_install_unsupported",
            "移动端不支持应用内自动重启升级",
        ))
    }

    #[cfg(desktop)]
    {
        let is_ready = updater_state.inner.lock().await.ready_to_restart;
        if !is_ready {
            return Err(CommandError::invalid_args(
                "尚未完成新版本安装，无法重启应用更新",
                Some(json!({
                    "reason": "app_update_not_ready",
                })),
            ));
        }
        // 重启前再次确认未处于 BLE OTA 刷机态
        ensure_not_in_ota(state, "restart_to_apply_update")?;
        app.restart();
    }
}

/// 在桌面端直接调用系统原生打开器（Windows 经 `ShellExecuteW` 零 `cmd.exe` 壳解析，彻底杜绝命令注入）。
#[cfg(desktop)]
pub(crate) fn open_url_with_os_browser(url_str: &str) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        use std::process::{Command, Stdio};
        Command::new("xdg-open")
            .arg(url_str)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};
        Command::new("open")
            .arg(url_str)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use std::ptr;

        #[link(name = "shell32")]
        #[allow(unsafe_code)]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }

        const SW_SHOWNORMAL: i32 = 1;
        let verb: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let target: Vec<u16> = OsStr::new(url_str)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `verb` and `target` are NUL-terminated UTF-16 slices live across the FFI call;
        // null optional pointers follow Win32 `ShellExecuteW` contract and never spawn `cmd.exe`.
        #[allow(unsafe_code)]
        let status = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if status <= 32 {
            return Err(std::io::Error::other(format!(
                "ShellExecuteW failed with status code {status}"
            )));
        }
        Ok(())
    }
}

/// 通过操作系统默认浏览器安全打开经白名单校验的 GitHub Release / APK 下载链接。
pub fn open_app_update_url_blocking(raw_url: &str) -> Result<String, CommandError> {
    let validated = validate_browser_open_update_url(raw_url)?;
    let url_str = validated.as_str();

    #[cfg(desktop)]
    open_url_with_os_browser(url_str).map_err(|err| {
        CommandError::transport_io(
            format!("无法调用系统浏览器打开更新页面 `{url_str}`：{err}"),
            Some(json!({
                "reason": "app_update_open_url_failed",
                "url": url_str,
            })),
        )
    })?;

    Ok(url_str.to_owned())
}
