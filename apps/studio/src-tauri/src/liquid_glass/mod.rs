//! macOS 26/27 官方级原生 Liquid Glass (`NSGlassEffectView`) 窗体适配层与跨平台优雅降级。
//!
//! 架构分层：
//! - `#[cfg(target_os = "macos")]`：通过独立隔离的现代 `objc2` 封装 `mm3a-macos-glass`
//!   （主仓保持 `unsafe_code = "forbid"`，零已弃用 `cocoa`/`objc` 依赖）直调官方公开 API
//!   `NSGlassEffectView.{style, cornerRadius, tintColor, effectIsInteractive}`，并在
//!   macOS <26 自动回退至 `NSVisualEffectView`；同时通过 `window.set_theme` 强同步
//!   `NSWindow` 明暗外观（`DarkAqua`/`Aqua`）根绝暗色主题泛白灰雾。
//! - 窗口安全白名单仅作用 `main` 与 `popover`，显式排除 `mascot` 等非玻璃辅助窗口。
//! - `#[cfg(not(target_os = "macos"))]`：零外部依赖，向前端报告 `web-liquid-glass` 光学引擎。

mod apply;
mod params;
#[cfg(test)]
mod tests;

use std::sync::Mutex;
#[cfg(desktop)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(any(desktop, test))]
use mm3a_core::AppearanceMode;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
#[cfg(all(desktop, not(target_os = "macos")))]
use tauri::Manager;

use crate::error::CommandError;

#[cfg(test)]
pub(crate) use apply::should_skip_redundant_native_apply;
pub use apply::{apply_window_glass_async, get_capabilities};
#[cfg(desktop)]
pub use apply::{
    handle_system_theme_changed, reapply_window_liquid_glass_for_label,
    sync_appearance_preference_async,
};
#[cfg(any(not(target_os = "macos"), test))]
pub use params::BACKEND_WEB_LIQUID_GLASS;
#[cfg(target_os = "macos")]
pub use params::is_glass_eligible_window;
pub use params::normalize_apply_request;
#[cfg(any(target_os = "macos", test))]
pub use params::{
    BACKEND_MACOS_NS_GLASS, BACKEND_MACOS_VISUAL_EFFECT_FALLBACK, ResolvedGlassStyle,
    ResolvedWindowGlassParams, resolve_window_glass_params_with_system_scheme,
};
#[cfg(test)]
pub use params::{DEFAULT_POPOVER_CORNER_RADIUS_PX, resolve_window_tauri_theme};

#[cfg(any(desktop, test))]
pub(crate) const ALLOWED_GLASS_WINDOWS: [&str; 2] = [
    params::MAIN_WINDOW_LABEL_STR,
    params::POPOVER_WINDOW_LABEL_STR,
];

/// 前端查询原生液态玻璃能力与当前激活状态的强类型 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiquidGlassCapabilitiesDto {
    pub native_supported: bool,
    pub active: bool,
    pub backend: String,
    pub platform: String,
}

impl LiquidGlassCapabilitiesDto {
    /// 非 macOS 平台统一返回跨平台 Web 光学引擎能力投影。
    #[cfg(any(not(target_os = "macos"), test))]
    pub fn non_macos_for_platform(platform: &str) -> Self {
        Self {
            native_supported: false,
            active: false,
            backend: BACKEND_WEB_LIQUID_GLASS.to_owned(),
            platform: platform.to_owned(),
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn non_macos() -> Self {
        Self::non_macos_for_platform(std::env::consts::OS)
    }
}

/// 应用窗口液态玻璃材质的请求参数（供 `main` 与 `popover` 双窗统一调用，全扩展字段向后兼容）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiquidGlassApplyRequest {
    pub enabled: bool,
    #[cfg_attr(feature = "dto-schema", schemars(with = "mm3a_core::GlassSurfaceMode"))]
    pub mode: String,
    #[serde(default)]
    #[cfg_attr(
        feature = "dto-schema",
        schemars(with = "Option<mm3a_core::GlassIntensity>")
    )]
    pub intensity: Option<String>,
    #[serde(default)]
    #[cfg_attr(
        feature = "dto-schema",
        schemars(with = "Option<mm3a_core::ThemeBaseScheme>")
    )]
    pub color_scheme: Option<String>,
    #[serde(default)]
    pub tint_hex: Option<String>,
    #[serde(default)]
    pub corner_radius: Option<f64>,
    #[serde(default)]
    pub follow_system: bool,
}

/// 查询 macOS 操作系统真实外观是否为暗色（不受窗口 `NSWindow.appearance` 覆盖污染）。
#[cfg(target_os = "macos")]
pub fn system_prefers_dark() -> bool {
    mm3a_macos_glass::system_prefers_dark()
}

/// 返回无需 `AppHandle` 时的操作系统真实明暗标识（`"dark"` | `"light"`）。
pub fn system_color_scheme_str() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        if system_prefers_dark() {
            "dark"
        } else {
            "light"
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        params::DEFAULT_COLOR_SCHEME
    }
}

/// 结合 `AppHandle` 查询当前操作系统的真实明暗外观（`"dark"` | `"light"`）。
///
/// - macOS：直接读取 `NSUserDefaults` `AppleInterfaceStyle`，彻底免疫 `NSWindow.appearance` 污染；
/// - 非 macOS：优先读取 `main` / `popover` 窗口的系统主题，不可用时回退默认值。
pub fn detect_system_color_scheme(app: &AppHandle) -> &'static str {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        system_color_scheme_str()
    }
    #[cfg(all(desktop, not(target_os = "macos")))]
    {
        for label in ALLOWED_GLASS_WINDOWS {
            if let Some(window) = app.get_webview_window(label)
                && let Ok(theme) = window.theme()
            {
                return match theme {
                    tauri::Theme::Dark => "dark",
                    _ => "light",
                };
            }
        }
        params::DEFAULT_COLOR_SCHEME
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        params::DEFAULT_COLOR_SCHEME
    }
}

/// 进程内原生液态玻璃运行时激活态与当前生效配置追踪器。
#[derive(Debug, Default)]
pub struct LiquidGlassRuntimeState {
    active: AtomicBool,
    #[cfg(desktop)]
    applying: AtomicUsize,
    current_request: Mutex<Option<LiquidGlassApplyRequest>>,
}

#[cfg(any(target_os = "macos", test))]
pub(super) struct ApplyingGuard<'a>(&'a AtomicUsize);

#[cfg(any(target_os = "macos", test))]
impl Drop for ApplyingGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

impl LiquidGlassRuntimeState {
    #[cfg(any(target_os = "macos", test))]
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Relaxed);
    }

    #[cfg(desktop)]
    pub fn is_applying(&self) -> bool {
        self.applying.load(Ordering::Acquire) > 0
    }

    #[cfg(any(target_os = "macos", test))]
    pub(super) fn enter_applying(&self) -> ApplyingGuard<'_> {
        self.applying.fetch_add(1, Ordering::AcqRel);
        ApplyingGuard(&self.applying)
    }

    /// 更新运行时记忆的外观极性模式（供偏好更新立即同步，避免窗口重建读到旧状态）。
    #[cfg(desktop)]
    pub fn set_appearance_mode(&self, appearance_mode: AppearanceMode, system_scheme: &str) {
        let mut guard = self
            .current_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = guard.get_or_insert_with(LiquidGlassApplyRequest::default_native);
        let follow_system = appearance_mode.is_system();
        entry.follow_system = follow_system;
        entry.color_scheme = Some(appearance_mode.resolve_scheme(system_scheme).to_owned());
        if follow_system {
            entry.tint_hex = None;
        }
    }

    /// 返回最近一次通过校验并应用的原始请求；若尚未由前端下发则返回 `None`。
    #[cfg(any(desktop, test))]
    pub fn current_request(&self) -> Option<LiquidGlassApplyRequest> {
        self.current_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 返回当前生效配置；在首次显式下发前回退至默认原生液态玻璃配置。
    #[cfg(any(desktop, test))]
    pub fn effective_request(&self) -> LiquidGlassApplyRequest {
        self.current_request()
            .unwrap_or_else(LiquidGlassApplyRequest::default_native)
    }

    /// 校验并持久化当前已应用的玻璃配置，确保主窗口关闭重建后能忠实重放。
    pub fn record_request(
        &self,
        req: &LiquidGlassApplyRequest,
    ) -> Result<LiquidGlassApplyRequest, CommandError> {
        let normalized = normalize_apply_request(req)?;
        let mut guard = self
            .current_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(normalized.clone());
        Ok(normalized)
    }
}
