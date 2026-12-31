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

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(any(desktop, test))]
use mm3a_core::AppearanceMode;
use mm3a_core::{GlassSurfaceMode, StudioPreferences, is_valid_hex_color};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::AppHandle;
#[cfg(desktop)]
use tauri::Manager;

use crate::error::CommandError;

#[cfg(any(target_os = "macos", test))]
pub const BACKEND_MACOS_NS_GLASS: &str = "macos-ns-glass-effect";
#[cfg(any(target_os = "macos", test))]
pub const BACKEND_MACOS_VISUAL_EFFECT_FALLBACK: &str = "macos-visual-effect-fallback";
#[cfg(any(not(target_os = "macos"), test))]
pub const BACKEND_WEB_LIQUID_GLASS: &str = "web-liquid-glass";

const VALID_GLASS_MODES: [&str; 3] = ["off", "frosted", "liquid"];
const VALID_GLASS_INTENSITIES: [&str; 3] = ["subtle", "balanced", "vivid"];
const VALID_COLOR_SCHEMES: [&str; 2] = ["dark", "light"];
const DEFAULT_INTENSITY: &str = "balanced";
const DEFAULT_COLOR_SCHEME: &str = "light";

const MAX_CORNER_RADIUS_PX: f64 = 64.0;
pub const DEFAULT_POPOVER_CORNER_RADIUS_PX: f64 = 26.0;
#[cfg(any(desktop, test))]
const MAIN_WINDOW_LABEL_STR: &str = "main";
#[cfg(any(desktop, test))]
const POPOVER_WINDOW_LABEL_STR: &str = "popover";
#[cfg(any(desktop, test))]
const ALLOWED_GLASS_WINDOWS: [&str; 2] = [MAIN_WINDOW_LABEL_STR, POPOVER_WINDOW_LABEL_STR];

#[cfg(any(target_os = "macos", test))]
const DEFAULT_DARK_MAIN_RGB: (f64, f64, f64) = (11.0 / 255.0, 14.0 / 255.0, 23.0 / 255.0);
#[cfg(any(target_os = "macos", test))]
const DEFAULT_DARK_POPOVER_RGB: (f64, f64, f64) = (14.0 / 255.0, 19.0 / 255.0, 32.0 / 255.0);
#[cfg(any(target_os = "macos", test))]
const DEFAULT_LIGHT_RGB: (f64, f64, f64) = (245.0 / 255.0, 247.0 / 255.0, 253.0 / 255.0);

/// 前端查询原生液态玻璃能力与当前激活状态的强类型 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiquidGlassCapabilitiesDto {
    pub native_supported: bool,
    pub active: bool,
    pub backend: String,
    pub platform: String,
}

/// 应用窗口液态玻璃材质的请求参数（供 `main` 与 `popover` 双窗统一调用，全扩展字段向后兼容）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiquidGlassApplyRequest {
    pub enabled: bool,
    pub mode: String,
    #[serde(default)]
    pub intensity: Option<String>,
    #[serde(default)]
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
        DEFAULT_COLOR_SCHEME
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
        DEFAULT_COLOR_SCHEME
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        DEFAULT_COLOR_SCHEME
    }
}

/// 根据 `follow_system` 与目标明暗方案计算应传给 `WebviewWindow::set_theme` 的值。
///
/// - `follow_system == true`：返回 `None` 解除 `NSWindow.appearance` 强钉，恢复继承 OS 真实外观；
/// - `follow_system == false`：返回 `Some(Light | Dark)` 使窗口玻璃与标题栏匹配手动锁定主题。
#[cfg(any(target_os = "macos", test))]
pub fn resolve_window_tauri_theme(follow_system: bool, color_scheme: &str) -> Option<tauri::Theme> {
    if follow_system {
        None
    } else if color_scheme == "dark" {
        Some(tauri::Theme::Dark)
    } else {
        Some(tauri::Theme::Light)
    }
}

impl LiquidGlassApplyRequest {
    /// 返回启动初始化时采用的默认原生液态玻璃配置（默认跟随系统真实外观，绝不强钉暗色）。
    pub fn default_native() -> Self {
        Self {
            enabled: true,
            mode: "liquid".to_owned(),
            intensity: Some(DEFAULT_INTENSITY.to_owned()),
            color_scheme: Some(system_color_scheme_str().to_owned()),
            tint_hex: None,
            corner_radius: Some(DEFAULT_POPOVER_CORNER_RADIUS_PX),
            follow_system: true,
        }
    }

    /// 结合持久化视觉偏好构造冷启动默认原生玻璃请求，避免暗/亮外观首帧错配与暗色锁死。
    pub fn from_persisted_preferences(prefs: &StudioPreferences) -> Self {
        Self::from_persisted_preferences_with_system_scheme(prefs, system_color_scheme_str())
    }

    /// 可注入系统明暗外观的持久化偏好构造入口（便于跨平台确定性单测）。
    pub fn from_persisted_preferences_with_system_scheme(
        prefs: &StudioPreferences,
        system_scheme: &str,
    ) -> Self {
        let mut req = Self::default_native();
        req.enabled = prefs.glass_mode != GlassSurfaceMode::Off;
        prefs.glass_mode.as_str().clone_into(&mut req.mode);
        req.intensity = Some(prefs.glass_intensity.as_str().to_owned());

        let follow_system = prefs.appearance_mode.is_system();
        let resolved_scheme = prefs.appearance_mode.resolve_scheme(system_scheme);
        req.follow_system = follow_system;
        req.color_scheme = Some(resolved_scheme.to_owned());

        let active_custom = prefs
            .active_theme_id
            .as_deref()
            .and_then(|id| prefs.custom_themes.iter().find(|t| t.id == id));

        if let Some(custom) = active_custom
            && !follow_system
        {
            let variant_tokens = if resolved_scheme == "dark" {
                &custom.variants.dark
            } else {
                &custom.variants.light
            };
            req.tint_hex = is_valid_hex_color(&variant_tokens.bg)
                .then(|| variant_tokens.bg.to_ascii_lowercase());
        } else {
            req.tint_hex = None;
        }
        req
    }
}

/// 原生玻璃官方公开风格（整窗强制采用 `NSGlassEffectViewStyleRegular` 防止清晰背景文字直透）。
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedGlassStyle {
    Regular,
}

/// 归一化 sRGB 着色值（每通道 `0.0..=1.0`）。
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedGlassTint {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

/// 面向单窗口解析后的原生液态玻璃参数（便于跨平台单测校验梯度映射与白名单逻辑）。
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedWindowGlassParams {
    pub enabled: bool,
    pub mode: String,
    pub intensity: String,
    pub color_scheme: String,
    pub follow_system: bool,
    pub window_theme: Option<tauri::Theme>,
    pub style: ResolvedGlassStyle,
    pub tint: Option<ResolvedGlassTint>,
    pub opaque_fallback_bg: ResolvedGlassTint,
    pub interactive: bool,
    pub corner_radius: f64,
    pub is_popover: bool,
    pub eligible: bool,
}

/// 进程内原生液态玻璃运行时激活态与当前生效配置追踪器。
#[derive(Debug, Default)]
pub struct LiquidGlassRuntimeState {
    active: AtomicBool,
    #[cfg(desktop)]
    applying: AtomicBool,
    current_request: Mutex<Option<LiquidGlassApplyRequest>>,
}

#[cfg(target_os = "macos")]
struct ApplyingGuard<'a>(&'a AtomicBool);

#[cfg(target_os = "macos")]
impl Drop for ApplyingGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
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
        self.applying.load(Ordering::Acquire)
    }

    #[cfg(target_os = "macos")]
    fn enter_applying(&self) -> ApplyingGuard<'_> {
        self.applying.store(true, Ordering::Release);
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

/// 窗口安全白名单：仅允许 `main` 与 `popover` 应用原生玻璃，显式排除 `mascot` 等悬浮窗口。
#[cfg(any(target_os = "macos", test))]
pub fn is_glass_eligible_window(label: &str) -> bool {
    ALLOWED_GLASS_WINDOWS.contains(&label.trim())
}

#[cfg(any(target_os = "macos", test))]
fn parse_hex_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    if !is_valid_hex_color(hex) {
        return None;
    }
    let r = u8::from_str_radix(&hex[1..3], 16).ok()?;
    let g = u8::from_str_radix(&hex[3..5], 16).ok()?;
    let b = u8::from_str_radix(&hex[5..7], 16).ok()?;
    Some((
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
    ))
}

/// 校验并归一化前端传入的材质模式、光感强度、明暗方案、着色十六进制与圆角范围。
pub fn normalize_apply_request(
    req: &LiquidGlassApplyRequest,
) -> Result<LiquidGlassApplyRequest, CommandError> {
    let mode = req.mode.trim();
    if !VALID_GLASS_MODES.contains(&mode) {
        return Err(CommandError::invalid_args(
            format!("不支持的玻璃材质模式：{mode}（仅允许 off / frosted / liquid）"),
            Some(json!({
                "reason": "invalid_glass_mode",
                "mode": mode,
            })),
        ));
    }

    let intensity = match req.intensity.as_deref().map(str::trim) {
        None | Some("") => DEFAULT_INTENSITY,
        Some(value) if VALID_GLASS_INTENSITIES.contains(&value) => value,
        Some(invalid) => {
            return Err(CommandError::invalid_args(
                format!("不支持的玻璃光感强度：{invalid}（仅允许 subtle / balanced / vivid）"),
                Some(json!({
                    "reason": "invalid_glass_intensity",
                    "intensity": invalid,
                })),
            ));
        }
    };

    let color_scheme = match req.color_scheme.as_deref().map(str::trim) {
        None | Some("") => DEFAULT_COLOR_SCHEME,
        Some(value) if VALID_COLOR_SCHEMES.contains(&value) => value,
        Some(invalid) => {
            return Err(CommandError::invalid_args(
                format!("不支持的窗口明暗外观：{invalid}（仅允许 dark / light）"),
                Some(json!({
                    "reason": "invalid_glass_color_scheme",
                    "colorScheme": invalid,
                })),
            ));
        }
    };

    let tint_hex = match req.tint_hex.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) if is_valid_hex_color(raw) => Some(raw.to_ascii_lowercase()),
        Some(invalid) => {
            return Err(CommandError::invalid_args(
                format!("非法玻璃着色十六进制颜色：{invalid}（期望 #RRGGBB）"),
                Some(json!({
                    "reason": "invalid_glass_tint_hex",
                    "tintHex": invalid,
                })),
            ));
        }
    };

    if let Some(radius) = req.corner_radius
        && (!radius.is_finite() || !(0.0..=MAX_CORNER_RADIUS_PX).contains(&radius))
    {
        return Err(CommandError::invalid_args(
            format!("玻璃圆角半径越界：期望 0..={MAX_CORNER_RADIUS_PX} px，实际 {radius}"),
            Some(json!({
                "reason": "invalid_glass_corner_radius",
                "cornerRadius": radius,
                "maxPx": MAX_CORNER_RADIUS_PX,
            })),
        ));
    }

    Ok(LiquidGlassApplyRequest {
        enabled: req.enabled,
        mode: mode.to_owned(),
        intensity: Some(intensity.to_owned()),
        color_scheme: Some(color_scheme.to_owned()),
        tint_hex,
        corner_radius: req.corner_radius,
        follow_system: req.follow_system,
    })
}

/// 校验前端传入请求并返回归一化后的材质模式名称（保留既有单测校验契约）。
#[cfg(test)]
pub fn validate_apply_request(req: &LiquidGlassApplyRequest) -> Result<&str, CommandError> {
    let _ = normalize_apply_request(req)?;
    Ok(req.mode.trim())
}

/// 主题明暗 × 材质模式 × 三档强度的原生风格与透明度梯度映射表。
///
/// 防廉价透字铁律：
/// - `main` 与 `popover` 全档位一律使用 `Regular` + 底层 `NSVisualEffectView` 双层柔化基底，
///   彻底禁用整窗 `Clear`（避免背后终端文字锐利直透干扰阅读）；
/// - 保持肉眼清晰的三档阶梯：`subtle` (~0.78) > `balanced` (~0.58) > `vivid` (~0.40)。
#[cfg(any(target_os = "macos", test))]
fn resolve_native_optics(
    mode: &str,
    intensity: &str,
    color_scheme: &str,
    is_popover: bool,
) -> (ResolvedGlassStyle, f64) {
    let is_light = color_scheme == "light";
    match mode {
        "liquid" => match intensity {
            "subtle" => {
                let alpha = if is_light {
                    if is_popover { 0.82 } else { 0.80 }
                } else if is_popover {
                    0.80
                } else {
                    0.78
                };
                (ResolvedGlassStyle::Regular, alpha)
            }
            "vivid" => {
                let alpha = if is_light {
                    if is_popover { 0.46 } else { 0.42 }
                } else if is_popover {
                    0.44
                } else {
                    0.40
                };
                (ResolvedGlassStyle::Regular, alpha)
            }
            // "balanced"
            _ => {
                let alpha = if is_light {
                    if is_popover { 0.64 } else { 0.60 }
                } else if is_popover {
                    0.62
                } else {
                    0.58
                };
                (ResolvedGlassStyle::Regular, alpha)
            }
        },
        "frosted" => {
            let alpha = match intensity {
                "subtle" => {
                    if is_popover {
                        0.88
                    } else {
                        0.86
                    }
                }
                "vivid" => {
                    if is_popover {
                        0.68
                    } else {
                        0.64
                    }
                }
                _ => {
                    if is_popover {
                        0.78
                    } else {
                        0.76
                    }
                }
            };
            (ResolvedGlassStyle::Regular, alpha)
        }
        _ => (ResolvedGlassStyle::Regular, 0.0),
    }
}

/// 按窗口标签、当前生效配置与真实系统明暗外观校验并解析单窗口原生玻璃重放参数。
///
/// 当 `follow_system == true` 时：
/// - 忽略可能被旧 `NSWindow.appearance` 污染的请求 `color_scheme` / `tint_hex`，强制以真实 OS 外观着色；
/// - `window_theme` 解析为 `None`，解除 `NSWindow.appearance` 强钉以恢复继承系统外观。
#[cfg(any(target_os = "macos", test))]
pub fn resolve_window_glass_params_with_system_scheme(
    label: &str,
    req: &LiquidGlassApplyRequest,
    system_scheme: &str,
) -> Result<ResolvedWindowGlassParams, CommandError> {
    let normalized = normalize_apply_request(req)?;
    let trimmed_label = label.trim();
    if trimmed_label.is_empty() {
        return Err(CommandError::invalid_args(
            "窗口标签不能为空",
            Some(json!({
                "reason": "invalid_window_label",
            })),
        ));
    }

    let eligible = is_glass_eligible_window(trimmed_label);
    let is_popover = trimmed_label == POPOVER_WINDOW_LABEL_STR;
    let enabled = eligible && normalized.enabled && normalized.mode != "off";
    let intensity = normalized
        .intensity
        .as_deref()
        .unwrap_or(DEFAULT_INTENSITY)
        .to_owned();
    let follow_system = normalized.follow_system;
    let color_scheme = if follow_system {
        if system_scheme == "dark" {
            "dark".to_owned()
        } else {
            "light".to_owned()
        }
    } else {
        normalized
            .color_scheme
            .as_deref()
            .unwrap_or(DEFAULT_COLOR_SCHEME)
            .to_owned()
    };
    let window_theme = resolve_window_tauri_theme(follow_system, &color_scheme);

    let custom_tint_rgb = if follow_system {
        None
    } else {
        normalized.tint_hex.as_deref().and_then(parse_hex_rgb)
    };
    let (base_r, base_g, base_b) = custom_tint_rgb.unwrap_or_else(|| {
        if color_scheme == "light" {
            DEFAULT_LIGHT_RGB
        } else if is_popover {
            DEFAULT_DARK_POPOVER_RGB
        } else {
            DEFAULT_DARK_MAIN_RGB
        }
    });

    let (style, alpha) =
        resolve_native_optics(&normalized.mode, &intensity, &color_scheme, is_popover);
    let tint = enabled.then_some(ResolvedGlassTint {
        r: base_r,
        g: base_g,
        b: base_b,
        a: alpha,
    });
    let opaque_fallback_bg = ResolvedGlassTint {
        r: base_r,
        g: base_g,
        b: base_b,
        a: 1.0,
    };
    let corner_radius = if is_popover {
        normalized
            .corner_radius
            .unwrap_or(DEFAULT_POPOVER_CORNER_RADIUS_PX)
    } else {
        0.0
    };
    let interactive = enabled && is_popover && normalized.mode == "liquid";

    Ok(ResolvedWindowGlassParams {
        enabled,
        mode: normalized.mode,
        intensity,
        color_scheme,
        follow_system,
        window_theme,
        style,
        tint,
        opaque_fallback_bg,
        interactive,
        corner_radius,
        is_popover,
        eligible,
    })
}

/// 按窗口标签与当前生效配置校验并解析单窗口原生玻璃重放参数。
#[cfg(test)]
pub fn resolve_window_glass_params(
    label: &str,
    req: &LiquidGlassApplyRequest,
) -> Result<ResolvedWindowGlassParams, CommandError> {
    resolve_window_glass_params_with_system_scheme(label, req, system_color_scheme_str())
}

/// 查询当前宿主平台的原生液态玻璃能力。
pub fn get_capabilities(
    app: &AppHandle,
    runtime_state: &LiquidGlassRuntimeState,
) -> LiquidGlassCapabilitiesDto {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        let ns_glass_available = mm3a_macos_glass::is_ns_glass_supported();
        let backend = if ns_glass_available {
            BACKEND_MACOS_NS_GLASS
        } else {
            BACKEND_MACOS_VISUAL_EFFECT_FALLBACK
        };
        LiquidGlassCapabilitiesDto {
            native_supported: true,
            active: runtime_state.is_active(),
            backend: backend.to_owned(),
            platform: "macos".to_owned(),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, runtime_state);
        LiquidGlassCapabilitiesDto::non_macos()
    }
}

#[cfg(target_os = "macos")]
fn to_native_config(params: &ResolvedWindowGlassParams) -> mm3a_macos_glass::NativeGlassConfig {
    let style = match params.style {
        ResolvedGlassStyle::Regular => mm3a_macos_glass::NativeGlassStyle::Regular,
    };
    let tint = params.tint.map(|t| mm3a_macos_glass::RgbaTint {
        r: t.r,
        g: t.g,
        b: t.b,
        a: t.a,
    });
    let opaque_fallback_bg = Some(mm3a_macos_glass::RgbaTint {
        r: params.opaque_fallback_bg.r,
        g: params.opaque_fallback_bg.g,
        b: params.opaque_fallback_bg.b,
        a: 1.0,
    });
    mm3a_macos_glass::NativeGlassConfig {
        enabled: params.enabled,
        style,
        corner_radius: params.corner_radius,
        tint,
        interactive: params.interactive,
        is_popover: params.is_popover,
        opaque_fallback_bg,
    }
}

#[cfg(target_os = "macos")]
fn apply_effect_to_macos_window(
    app: &AppHandle,
    label: &str,
    params: &ResolvedWindowGlassParams,
) -> Result<bool, CommandError> {
    if !params.eligible || !is_glass_eligible_window(label) {
        return Ok(false);
    }

    let Some(window) = app.get_webview_window(label) else {
        return Ok(false);
    };

    let target = if params.is_popover {
        "托盘浮窗"
    } else {
        "主窗口"
    };

    // follow_system == true 时传入 None 解除 NSWindow.appearance 强钉，恢复继承 OS 真实外观；
    // 手动锁定主题时传入 Some(Dark/Light) 强同步 DarkAqua / Aqua，根绝暗色主题下原生玻璃发白灰雾。
    window
        .set_theme(params.window_theme)
        .map_err(|err| CommandError::internal(format!("同步{target}系统外观失败：{err}")))?;

    let native_cfg = to_native_config(params);
    let apply_on_window = |win: &tauri::WebviewWindow,
                           cfg: &mm3a_macos_glass::NativeGlassConfig|
     -> Result<(), String> {
        let ns_win = win
            .ns_window()
            .map_err(|err| format!("获取 NSWindow 句柄失败：{err}"))?;
        mm3a_macos_glass::apply_window_glass(ns_win, cfg).map(|_| ())
    };

    let apply_result = if mm3a_macos_glass::is_main_thread() {
        apply_on_window(&window, &native_cfg)
    } else {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let win_clone = window.clone();
        window
            .run_on_main_thread(move || {
                let res = apply_on_window(&win_clone, &native_cfg);
                let _ = tx.send(res);
            })
            .map_err(|err| {
                CommandError::internal(format!("调度{target}主线程玻璃更新失败：{err}"))
            })?;
        rx.recv()
            .map_err(|_| CommandError::internal(format!("等待{target}主线程玻璃更新结果中断")))?
    };

    apply_result
        .map_err(|err| CommandError::internal(format!("设置{target}原生玻璃材质失败：{err}")))?;
    Ok(true)
}

/// 异步非阻塞版本：在异步上下文调用 macOS 主线程原生玻璃更新时使用 `tokio::sync::oneshot` 等待，
/// 严禁在 Tokio worker 线程上阻塞调用 `mpsc::Receiver::recv()`。
#[cfg(target_os = "macos")]
async fn apply_effect_to_macos_window_async(
    app: &AppHandle,
    label: &str,
    params: &ResolvedWindowGlassParams,
) -> Result<bool, CommandError> {
    if !params.eligible || !is_glass_eligible_window(label) {
        return Ok(false);
    }

    let Some(window) = app.get_webview_window(label) else {
        return Ok(false);
    };

    let target = if params.is_popover {
        "托盘浮窗"
    } else {
        "主窗口"
    };

    let native_cfg = to_native_config(params);
    let window_theme = params.window_theme;
    let apply_on_window = |win: &tauri::WebviewWindow,
                           theme: Option<tauri::Theme>,
                           cfg: &mm3a_macos_glass::NativeGlassConfig|
     -> Result<(), String> {
        win.set_theme(theme)
            .map_err(|err| format!("同步系统外观失败：{err}"))?;
        let ns_win = win
            .ns_window()
            .map_err(|err| format!("获取 NSWindow 句柄失败：{err}"))?;
        mm3a_macos_glass::apply_window_glass(ns_win, cfg).map(|_| ())
    };

    let apply_result = if mm3a_macos_glass::is_main_thread() {
        apply_on_window(&window, window_theme, &native_cfg)
    } else {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let win_clone = window.clone();
        window
            .run_on_main_thread(move || {
                let res = apply_on_window(&win_clone, window_theme, &native_cfg);
                let _ = tx.send(res);
            })
            .map_err(|err| {
                CommandError::internal(format!("调度{target}主线程玻璃更新失败：{err}"))
            })?;
        rx.await
            .map_err(|_| CommandError::internal(format!("等待{target}主线程玻璃更新结果中断")))?
    };

    apply_result
        .map_err(|err| CommandError::internal(format!("设置{target}原生玻璃材质失败：{err}")))?;
    Ok(true)
}

/// 判断本次解析出的主窗/浮窗原生玻璃参数是否与运行时已激活配置完全一致，
/// 避免冷启动前端水合完成后对 `NSGlassEffectView` / `NSWindow.appearance` 触发冗余二次重绘。
#[cfg(any(target_os = "macos", test))]
pub(crate) fn should_skip_redundant_native_apply(
    runtime_state: &LiquidGlassRuntimeState,
    next_main: &ResolvedWindowGlassParams,
    next_popover: &ResolvedWindowGlassParams,
    system_scheme: &str,
) -> bool {
    let Some(prev_req) = runtime_state.current_request() else {
        return false;
    };
    if runtime_state.is_active() != next_main.enabled {
        return false;
    }
    let Ok(prev_main) = resolve_window_glass_params_with_system_scheme(
        MAIN_WINDOW_LABEL_STR,
        &prev_req,
        system_scheme,
    ) else {
        return false;
    };
    let Ok(prev_popover) = resolve_window_glass_params_with_system_scheme(
        POPOVER_WINDOW_LABEL_STR,
        &prev_req,
        system_scheme,
    ) else {
        return false;
    };
    prev_main == *next_main && prev_popover == *next_popover
}

/// 同步主控台与托盘浮窗的原生液态玻璃材质状态；非 macOS 平台返回平滑降级态。
pub fn apply_window_glass(
    app: &AppHandle,
    runtime_state: &LiquidGlassRuntimeState,
    req: &LiquidGlassApplyRequest,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    let normalized_req = normalize_apply_request(req)?;

    #[cfg(target_os = "macos")]
    {
        let system_scheme = detect_system_color_scheme(app);
        let main_params = resolve_window_glass_params_with_system_scheme(
            crate::tray::MAIN_WINDOW_LABEL,
            &normalized_req,
            system_scheme,
        )?;
        let popover_params = resolve_window_glass_params_with_system_scheme(
            crate::tray::POPOVER_WINDOW_LABEL,
            &normalized_req,
            system_scheme,
        )?;

        if should_skip_redundant_native_apply(
            runtime_state,
            &main_params,
            &popover_params,
            system_scheme,
        ) {
            let _ = runtime_state.record_request(&normalized_req)?;
            return Ok(get_capabilities(app, runtime_state));
        }

        let _applying = runtime_state.enter_applying();
        let applied_main =
            apply_effect_to_macos_window(app, crate::tray::MAIN_WINDOW_LABEL, &main_params)?;
        let applied_popover =
            apply_effect_to_macos_window(app, crate::tray::POPOVER_WINDOW_LABEL, &popover_params)?;
        let applied_any = applied_main || applied_popover;

        let _ = runtime_state.record_request(&normalized_req)?;
        runtime_state.set_active(main_params.enabled && applied_any);
        Ok(get_capabilities(app, runtime_state))
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        let _ = runtime_state.record_request(&normalized_req)?;
        runtime_state.set_active(false);
        Ok(LiquidGlassCapabilitiesDto::non_macos())
    }
}

/// 按当前运行时记忆的液态玻璃配置，为指定窗口标签重放原生材质（供启动初始化与主窗口关闭重建后调用）。
#[cfg(desktop)]
pub fn reapply_window_liquid_glass_for_label(
    app: &AppHandle,
    label: &str,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    let runtime_state = app.try_state::<LiquidGlassRuntimeState>();
    let effective = runtime_state.as_deref().map_or_else(
        LiquidGlassApplyRequest::default_native,
        LiquidGlassRuntimeState::effective_request,
    );
    let system_scheme = detect_system_color_scheme(app);
    let params = resolve_window_glass_params_with_system_scheme(label, &effective, system_scheme)?;

    #[cfg(target_os = "macos")]
    {
        let Some(state) = runtime_state.as_deref() else {
            return Err(CommandError::internal("原生液态玻璃运行时状态尚未注册"));
        };
        let _applying = state.enter_applying();
        let applied = apply_effect_to_macos_window(app, label.trim(), &params)?;
        if applied {
            state.set_active(params.enabled);
        }
        Ok(get_capabilities(app, state))
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (
            params.enabled,
            params.mode.as_str(),
            params.corner_radius,
            params.is_popover,
            params.eligible,
        );
        if let Some(state) = runtime_state.as_deref() {
            state.set_active(false);
        }
        Ok(LiquidGlassCapabilitiesDto::non_macos())
    }
}

/// 异步重放单窗口原生玻璃材质（供 `async` Tauri 命令在 Tokio worker 上无阻塞调用）。
#[cfg(desktop)]
pub async fn reapply_window_liquid_glass_for_label_async(
    app: &AppHandle,
    label: &str,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    let runtime_state = app.try_state::<LiquidGlassRuntimeState>();
    let effective = runtime_state.as_deref().map_or_else(
        LiquidGlassApplyRequest::default_native,
        LiquidGlassRuntimeState::effective_request,
    );
    let system_scheme = detect_system_color_scheme(app);
    let params = resolve_window_glass_params_with_system_scheme(label, &effective, system_scheme)?;

    #[cfg(target_os = "macos")]
    {
        let Some(state) = runtime_state.as_deref() else {
            return Err(CommandError::internal("原生液态玻璃运行时状态尚未注册"));
        };
        let _applying = state.enter_applying();
        let applied = apply_effect_to_macos_window_async(app, label.trim(), &params).await?;
        if applied {
            state.set_active(params.enabled);
        }
        Ok(get_capabilities(app, state))
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (
            params.enabled,
            params.mode.as_str(),
            params.corner_radius,
            params.is_popover,
            params.eligible,
        );
        if let Some(state) = runtime_state.as_deref() {
            state.set_active(false);
        }
        Ok(LiquidGlassCapabilitiesDto::non_macos())
    }
}

/// 当持久化视觉偏好变更 `appearance_mode` 时异步同步更新运行时记忆，并在跟随系统时立即解除窗口外观强钉。
#[cfg(desktop)]
pub async fn sync_appearance_preference_async(app: &AppHandle, appearance_mode: AppearanceMode) {
    let system_scheme = detect_system_color_scheme(app);
    if let Some(state) = app.try_state::<LiquidGlassRuntimeState>() {
        state.set_appearance_mode(appearance_mode, system_scheme);
    }
    for label in [
        crate::tray::MAIN_WINDOW_LABEL,
        crate::tray::POPOVER_WINDOW_LABEL,
    ] {
        let _ = reapply_window_liquid_glass_for_label_async(app, label).await;
    }
}

/// 响应操作系统实时明暗切换（`WindowEvent::ThemeChanged`）：若当前处于跟随系统模式，立即刷新原生双层玻璃着色。
#[cfg(desktop)]
pub fn handle_system_theme_changed(app: &AppHandle, label: &str) {
    let Some(state) = app.try_state::<LiquidGlassRuntimeState>() else {
        return;
    };
    if state.is_applying() || !state.effective_request().follow_system {
        return;
    }
    let _ = reapply_window_liquid_glass_for_label(app, label);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;

    fn sample_req(mode: &str) -> LiquidGlassApplyRequest {
        LiquidGlassApplyRequest {
            enabled: mode != "off",
            mode: mode.to_owned(),
            intensity: None,
            color_scheme: None,
            tint_hex: None,
            corner_radius: Some(DEFAULT_POPOVER_CORNER_RADIUS_PX),
            follow_system: false,
        }
    }

    #[test]
    fn liquid_glass_dtos_serialize_with_camel_case_contract_and_backward_compat() {
        let caps = LiquidGlassCapabilitiesDto {
            native_supported: true,
            active: true,
            backend: BACKEND_MACOS_NS_GLASS.to_owned(),
            platform: "macos".to_owned(),
        };
        let encoded = serde_json::to_value(&caps).expect("capabilities DTO 序列化必须成功");
        assert_eq!(encoded["nativeSupported"], true);
        assert_eq!(encoded["active"], true);
        assert_eq!(encoded["backend"], BACKEND_MACOS_NS_GLASS);
        assert_eq!(encoded["platform"], "macos");

        let decoded: LiquidGlassCapabilitiesDto =
            serde_json::from_value(encoded).expect("capabilities DTO 反序列化必须成功");
        assert_eq!(decoded, caps);

        // 旧版 3 字段请求向后兼容
        let legacy_json = json!({
            "enabled": true,
            "mode": "liquid",
            "cornerRadius": 16.0
        });
        let legacy_req: LiquidGlassApplyRequest =
            serde_json::from_value(legacy_json).expect("旧版 apply request 必须向后兼容");
        assert!(legacy_req.enabled);
        assert_eq!(legacy_req.mode, "liquid");
        assert_eq!(legacy_req.intensity, None);
        assert_eq!(legacy_req.color_scheme, None);
        assert_eq!(legacy_req.tint_hex, None);
        assert_eq!(legacy_req.corner_radius, Some(16.0));
        assert!(!legacy_req.follow_system);

        // 新版全字段请求反序列化
        let full_json = json!({
            "enabled": true,
            "mode": "liquid",
            "intensity": "vivid",
            "colorScheme": "light",
            "tintHex": "#F5F7FD",
            "cornerRadius": 26.0,
            "followSystem": true
        });
        let full_req: LiquidGlassApplyRequest =
            serde_json::from_value(full_json).expect("扩展 apply request 反序列化必须成功");
        assert_eq!(full_req.intensity.as_deref(), Some("vivid"));
        assert_eq!(full_req.color_scheme.as_deref(), Some("light"));
        assert_eq!(full_req.tint_hex.as_deref(), Some("#F5F7FD"));
        assert_eq!(full_req.corner_radius, Some(26.0));
        assert!(full_req.follow_system);
    }

    #[test]
    fn runtime_state_tracks_active_flag_and_macos_backend_constants() {
        let state = LiquidGlassRuntimeState::default();
        assert!(!state.is_active());
        state.set_active(true);
        assert!(state.is_active());
        state.set_active(false);
        assert!(!state.is_active());

        let fallback = LiquidGlassCapabilitiesDto {
            native_supported: true,
            active: true,
            backend: BACKEND_MACOS_VISUAL_EFFECT_FALLBACK.to_owned(),
            platform: "macos".to_owned(),
        };
        assert_eq!(fallback.backend, "macos-visual-effect-fallback");
    }

    #[test]
    fn non_macos_fallback_reports_web_liquid_glass_backend() {
        let linux_caps = LiquidGlassCapabilitiesDto::non_macos_for_platform("linux");
        assert!(!linux_caps.native_supported);
        assert!(!linux_caps.active);
        assert_eq!(linux_caps.backend, BACKEND_WEB_LIQUID_GLASS);
        assert_eq!(linux_caps.platform, "linux");

        let win_caps = LiquidGlassCapabilitiesDto::non_macos_for_platform("windows");
        assert!(!win_caps.native_supported);
        assert_eq!(win_caps.backend, BACKEND_WEB_LIQUID_GLASS);
        assert_eq!(win_caps.platform, "windows");

        #[cfg(not(target_os = "macos"))]
        {
            let current = LiquidGlassCapabilitiesDto::non_macos();
            assert!(!current.native_supported);
            assert!(!current.active);
            assert_eq!(current.backend, BACKEND_WEB_LIQUID_GLASS);
        }
    }

    #[test]
    fn validate_apply_request_accepts_known_inputs_and_rejects_invalid_fields() {
        for mode in ["off", "frosted", "liquid"] {
            let req = sample_req(mode);
            assert_eq!(
                validate_apply_request(&req).expect("合法模式必须放行"),
                mode
            );
        }

        let bad_mode = LiquidGlassApplyRequest {
            mode: "acrylic".to_owned(),
            ..sample_req("liquid")
        };
        assert_eq!(
            validate_apply_request(&bad_mode)
                .expect_err("未知材质模式必须拒绝")
                .code,
            ErrorCode::InvalidArgs
        );

        let bad_intensity = LiquidGlassApplyRequest {
            intensity: Some("ultra".to_owned()),
            ..sample_req("liquid")
        };
        assert_eq!(
            validate_apply_request(&bad_intensity)
                .expect_err("未知光感强度必须拒绝")
                .code,
            ErrorCode::InvalidArgs
        );

        let bad_scheme = LiquidGlassApplyRequest {
            color_scheme: Some("sepia".to_owned()),
            ..sample_req("liquid")
        };
        assert_eq!(
            validate_apply_request(&bad_scheme)
                .expect_err("未知明暗外观必须拒绝")
                .code,
            ErrorCode::InvalidArgs
        );

        let bad_hex = LiquidGlassApplyRequest {
            tint_hex: Some("not-a-color".to_owned()),
            ..sample_req("liquid")
        };
        assert_eq!(
            validate_apply_request(&bad_hex)
                .expect_err("非法十六进制着色必须拒绝")
                .code,
            ErrorCode::InvalidArgs
        );

        let bad_radius = LiquidGlassApplyRequest {
            corner_radius: Some(120.0),
            ..sample_req("liquid")
        };
        assert_eq!(
            validate_apply_request(&bad_radius)
                .expect_err("越界圆角必须拒绝")
                .code,
            ErrorCode::InvalidArgs
        );

        let nan_radius = LiquidGlassApplyRequest {
            corner_radius: Some(f64::NAN),
            ..sample_req("liquid")
        };
        assert_eq!(
            validate_apply_request(&nan_radius)
                .expect_err("NaN 圆角必须拒绝")
                .code,
            ErrorCode::InvalidArgs
        );
    }

    #[test]
    fn intensity_gradient_produces_strictly_decreasing_tint_alpha_and_expected_styles() {
        for scheme in ["dark", "light"] {
            for label in ["main", "popover"] {
                let subtle = resolve_window_glass_params(
                    label,
                    &LiquidGlassApplyRequest {
                        intensity: Some("subtle".to_owned()),
                        color_scheme: Some(scheme.to_owned()),
                        ..sample_req("liquid")
                    },
                )
                .expect("subtle 解析必须成功");
                let balanced = resolve_window_glass_params(
                    label,
                    &LiquidGlassApplyRequest {
                        intensity: Some("balanced".to_owned()),
                        color_scheme: Some(scheme.to_owned()),
                        ..sample_req("liquid")
                    },
                )
                .expect("balanced 解析必须成功");
                let vivid = resolve_window_glass_params(
                    label,
                    &LiquidGlassApplyRequest {
                        intensity: Some("vivid".to_owned()),
                        color_scheme: Some(scheme.to_owned()),
                        ..sample_req("liquid")
                    },
                )
                .expect("vivid 解析必须成功");

                let a_subtle = subtle.tint.expect("liquid 必须带 tint").a;
                let a_balanced = balanced.tint.expect("liquid 必须带 tint").a;
                let a_vivid = vivid.tint.expect("liquid 必须带 tint").a;
                assert!(
                    a_subtle > a_balanced && a_balanced > a_vivid,
                    "{scheme}/{label} 透明度阶梯必须严格递减：{a_subtle} > {a_balanced} > {a_vivid}"
                );
                assert!(
                    (a_subtle - a_balanced) >= 0.14 && (a_balanced - a_vivid) >= 0.14,
                    "{scheme}/{label} 相邻档位视觉阶梯应足够明显"
                );
                assert!(
                    a_subtle >= 0.75 && a_vivid >= 0.38,
                    "{scheme}/{label} 必须保持防直透着色下限，防止廉价透明透字"
                );

                // 全档位一律采用 Regular，彻底禁用整窗 Clear 透字风格。
                assert_eq!(subtle.style, ResolvedGlassStyle::Regular);
                assert_eq!(balanced.style, ResolvedGlassStyle::Regular);
                assert_eq!(vivid.style, ResolvedGlassStyle::Regular);
                if label == "popover" {
                    assert!(balanced.interactive);
                } else {
                    assert!(!balanced.interactive);
                }
            }
        }
    }

    #[test]
    fn runtime_state_remembers_last_valid_request_and_ignores_invalid_updates() {
        let state = LiquidGlassRuntimeState::default();
        assert_eq!(state.current_request(), None);
        assert_eq!(
            state.effective_request(),
            LiquidGlassApplyRequest::default_native()
        );

        let frosted = LiquidGlassApplyRequest {
            enabled: true,
            mode: "  frosted ".to_owned(),
            intensity: Some(" vivid ".to_owned()),
            color_scheme: Some(" light ".to_owned()),
            tint_hex: Some(" #ABCDEF ".to_owned()),
            corner_radius: Some(24.0),
            follow_system: false,
        };
        let saved = state
            .record_request(&frosted)
            .expect("合法 frosted 请求必须被记忆");
        assert_eq!(saved.mode, "frosted");
        assert_eq!(saved.intensity.as_deref(), Some("vivid"));
        assert_eq!(saved.color_scheme.as_deref(), Some("light"));
        assert_eq!(saved.tint_hex.as_deref(), Some("#abcdef"));
        assert_eq!(saved.corner_radius, Some(24.0));
        assert!(!saved.follow_system);
        assert_eq!(state.current_request(), Some(saved.clone()));
        assert_eq!(state.effective_request(), saved);

        // 非法更新不得污染之前记忆的合法配置。
        let invalid = LiquidGlassApplyRequest {
            enabled: true,
            mode: "mica".to_owned(),
            intensity: None,
            color_scheme: None,
            tint_hex: None,
            corner_radius: Some(12.0),
            follow_system: true,
        };
        let err = state
            .record_request(&invalid)
            .expect_err("非法模式更新必须被拒绝");
        assert_eq!(err.code, ErrorCode::InvalidArgs);
        assert_eq!(state.effective_request(), saved);

        // 显式关闭（off）必须被记住，避免主窗口关闭重建后错误地恢复默认 liquid。
        let off = LiquidGlassApplyRequest {
            enabled: false,
            mode: "off".to_owned(),
            intensity: Some("balanced".to_owned()),
            color_scheme: Some("dark".to_owned()),
            tint_hex: None,
            corner_radius: None,
            follow_system: false,
        };
        state.record_request(&off).expect("off 请求必须被记忆");
        assert_eq!(state.effective_request(), off);
    }

    #[test]
    fn resolve_window_glass_params_enforces_allowlist_and_excludes_mascot_window() {
        #[cfg(desktop)]
        {
            assert_eq!(MAIN_WINDOW_LABEL_STR, crate::tray::MAIN_WINDOW_LABEL);
            assert_eq!(POPOVER_WINDOW_LABEL_STR, crate::tray::POPOVER_WINDOW_LABEL);
        }

        let liquid_req = sample_req("liquid");

        let main_params =
            resolve_window_glass_params("main", &liquid_req).expect("主窗口重放参数解析必须成功");
        assert!(main_params.eligible);
        assert!(main_params.enabled);
        assert_eq!(main_params.mode, "liquid");
        assert!((main_params.corner_radius - 0.0).abs() < f64::EPSILON);
        assert!(!main_params.is_popover);
        assert!(!main_params.interactive);

        let popover_params = resolve_window_glass_params("popover", &liquid_req)
            .expect("托盘浮窗重放参数解析必须成功");
        assert!(popover_params.eligible);
        assert!(popover_params.enabled);
        assert_eq!(popover_params.mode, "liquid");
        assert!((popover_params.corner_radius - 26.0).abs() < f64::EPSILON);
        assert!(popover_params.is_popover);
        assert!(popover_params.interactive);

        // mascot 窗口必须被安全白名单显式排除，禁止挂载原生玻璃。
        let mascot_params = resolve_window_glass_params("mascot", &liquid_req)
            .expect("mascot 窗口解析不应报错而应静默标记为不适用");
        assert!(!mascot_params.eligible);
        assert!(!mascot_params.enabled);
        assert!(mascot_params.tint.is_none());
        assert!(!mascot_params.interactive);

        // 缺省 corner_radius 时 popover 必须回退至默认 26 px。
        let no_radius = LiquidGlassApplyRequest {
            corner_radius: None,
            ..sample_req("frosted")
        };
        let popover_default = resolve_window_glass_params("popover", &no_radius)
            .expect("缺省圆角重放参数解析必须成功");
        assert!(
            (popover_default.corner_radius - DEFAULT_POPOVER_CORNER_RADIUS_PX).abs() < f64::EPSILON
        );

        // mode == "off" 时即便 enabled == true 也必须归一化为禁用态。
        let off_req = LiquidGlassApplyRequest {
            enabled: true,
            mode: "off".to_owned(),
            ..sample_req("off")
        };
        let main_off =
            resolve_window_glass_params("main", &off_req).expect("off 模式重放参数解析必须成功");
        assert!(!main_off.enabled);
        assert!(main_off.tint.is_none());

        // 空窗口标签必须被拒绝。
        let empty_label_err =
            resolve_window_glass_params("   ", &liquid_req).expect_err("空白窗口标签必须拒绝");
        assert_eq!(empty_label_err.code, ErrorCode::InvalidArgs);
    }

    #[test]
    fn follow_system_releases_window_theme_and_uses_real_os_scheme() {
        assert_eq!(resolve_window_tauri_theme(true, "dark"), None);
        assert_eq!(resolve_window_tauri_theme(true, "light"), None);
        assert_eq!(
            resolve_window_tauri_theme(false, "dark"),
            Some(tauri::Theme::Dark)
        );
        assert_eq!(
            resolve_window_tauri_theme(false, "light"),
            Some(tauri::Theme::Light)
        );

        // 模拟前端刚从手动暗色切回「跟随系统主题」，请求中仍带着被旧 NSWindow 污染的 dark + 深色 tintHex：
        // Rust 宿主必须解除 window_theme (None) 并以真实 OS 明亮外观着色，绝不锁死暗色！
        let polluted_req = LiquidGlassApplyRequest {
            enabled: true,
            mode: "liquid".to_owned(),
            intensity: Some("balanced".to_owned()),
            color_scheme: Some("dark".to_owned()),
            tint_hex: Some("#090c13".to_owned()),
            corner_radius: Some(26.0),
            follow_system: true,
        };
        let light_params =
            resolve_window_glass_params_with_system_scheme("main", &polluted_req, "light")
                .expect("跟随系统（明亮 OS）参数解析必须成功");
        assert!(light_params.follow_system);
        assert_eq!(light_params.window_theme, None);
        assert_eq!(light_params.color_scheme, "light");
        let light_tint = light_params.tint.expect("liquid 必须带 tint");
        assert!((light_tint.r - DEFAULT_LIGHT_RGB.0).abs() < 1e-6);
        assert!((light_tint.g - DEFAULT_LIGHT_RGB.1).abs() < 1e-6);
        assert!((light_tint.b - DEFAULT_LIGHT_RGB.2).abs() < 1e-6);

        // 手动锁定暗色时必须钉死 Some(Dark) 并保留请求着色
        let manual_dark = LiquidGlassApplyRequest {
            follow_system: false,
            ..polluted_req
        };
        let dark_params =
            resolve_window_glass_params_with_system_scheme("main", &manual_dark, "light")
                .expect("手动暗色参数解析必须成功");
        assert!(!dark_params.follow_system);
        assert_eq!(dark_params.window_theme, Some(tauri::Theme::Dark));
        assert_eq!(dark_params.color_scheme, "dark");
    }

    #[test]
    fn persisted_preferences_seed_initial_color_scheme_for_startup() {
        use mm3a_core::StudioTheme;

        // 默认偏好 theme = SakuraSky 且 appearance_mode = System：启动首帧跟随真实 OS 外观，无信号时默认亮色
        let default_prefs = StudioPreferences::default();
        assert_eq!(default_prefs.theme, StudioTheme::SakuraSky);
        assert_eq!(default_prefs.appearance_mode, AppearanceMode::System);
        let follow_light = LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(
            &default_prefs,
            "light",
        );
        assert!(follow_light.follow_system);
        assert_eq!(follow_light.color_scheme.as_deref(), Some("light"));
        let follow_light_params =
            resolve_window_glass_params_with_system_scheme("main", &follow_light, "light")
                .expect("默认启动参数解析必须成功");
        assert_eq!(follow_light_params.window_theme, None);
        assert_eq!(follow_light_params.color_scheme, "light");

        let follow_dark = LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(
            &default_prefs,
            "dark",
        );
        assert!(follow_dark.follow_system);
        assert_eq!(follow_dark.color_scheme.as_deref(), Some("dark"));
        let follow_dark_params =
            resolve_window_glass_params_with_system_scheme("main", &follow_dark, "dark")
                .expect("暗色 OS 跟随启动参数解析必须成功");
        assert_eq!(follow_dark_params.window_theme, None);
        assert_eq!(follow_dark_params.color_scheme, "dark");

        let follow_unknown = LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(
            &default_prefs,
            "",
        );
        assert!(follow_unknown.follow_system);
        assert_eq!(follow_unknown.color_scheme.as_deref(), Some("light"));

        // 正交性校验：任何主题家族均可独立锁定浅色/深色，或继续跟随系统
        let sakura_dark = StudioPreferences {
            appearance_mode: AppearanceMode::Dark,
            theme: StudioTheme::SakuraSky,
            ..StudioPreferences::default()
        };
        let sakura_dark_req =
            LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(
                &sakura_dark,
                "light",
            );
        assert!(!sakura_dark_req.follow_system);
        assert_eq!(sakura_dark_req.color_scheme.as_deref(), Some("dark"));

        let starlight_light = StudioPreferences {
            appearance_mode: AppearanceMode::Light,
            theme: StudioTheme::StarlightMonitor,
            ..StudioPreferences::default()
        };
        let starlight_light_req =
            LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(
                &starlight_light,
                "dark",
            );
        assert!(!starlight_light_req.follow_system);
        assert_eq!(starlight_light_req.color_scheme.as_deref(), Some("light"));

        let overdrive_system = StudioPreferences {
            appearance_mode: AppearanceMode::System,
            theme: StudioTheme::VdsfOverdrive,
            ..StudioPreferences::default()
        };
        let overdrive_light_req =
            LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(
                &overdrive_system,
                "light",
            );
        assert!(overdrive_light_req.follow_system);
        assert_eq!(overdrive_light_req.color_scheme.as_deref(), Some("light"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_system_prefers_dark_matches_os_global_defaults() {
        let output = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .expect("调用 macOS defaults 命令必须成功");
        let expected_dark =
            output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "Dark";
        assert_eq!(
            system_prefers_dark(),
            expected_dark,
            "system_prefers_dark() 必须与 macOS AppleInterfaceStyle 真实系统设置完全一致"
        );
        assert_eq!(
            system_color_scheme_str(),
            if expected_dark { "dark" } else { "light" }
        );
    }

    #[test]
    fn redundant_native_apply_is_skipped_when_resolved_window_params_match() {
        let runtime = LiquidGlassRuntimeState::default();
        let startup_req = LiquidGlassApplyRequest {
            enabled: true,
            mode: "liquid".to_owned(),
            intensity: Some("balanced".to_owned()),
            color_scheme: Some("dark".to_owned()),
            tint_hex: None,
            corner_radius: Some(DEFAULT_POPOVER_CORNER_RADIUS_PX),
            follow_system: true,
        };
        runtime
            .record_request(&startup_req)
            .expect("记录冷启动配置必须成功");
        runtime.set_active(true);

        // 前端水合完成后传入相同语义参数（即使携带 tint_hex，follow_system=true 下解析结果仍完全一致）
        let hydrated_req = LiquidGlassApplyRequest {
            tint_hex: Some("#090c13".to_owned()),
            ..startup_req.clone()
        };
        let main_same =
            resolve_window_glass_params_with_system_scheme("main", &hydrated_req, "dark").unwrap();
        let popover_same =
            resolve_window_glass_params_with_system_scheme("popover", &hydrated_req, "dark")
                .unwrap();
        assert!(should_skip_redundant_native_apply(
            &runtime,
            &main_same,
            &popover_same,
            "dark"
        ));

        // 强度变更后不得跳过
        let vivid_req = LiquidGlassApplyRequest {
            intensity: Some("vivid".to_owned()),
            ..startup_req
        };
        let main_vivid =
            resolve_window_glass_params_with_system_scheme("main", &vivid_req, "dark").unwrap();
        let popover_vivid =
            resolve_window_glass_params_with_system_scheme("popover", &vivid_req, "dark").unwrap();
        assert!(!should_skip_redundant_native_apply(
            &runtime,
            &main_vivid,
            &popover_vivid,
            "dark"
        ));
    }

    #[test]
    fn macos_config_override_enables_private_api_transparent_and_overlay_titlebar() {
        let base_raw = include_str!("../tauri.conf.json");
        let base_parsed: serde_json::Value =
            serde_json::from_str(base_raw).expect("tauri.conf.json 必须是合法 JSON");
        let base_main = base_parsed["app"]["windows"]
            .as_array()
            .expect("tauri.conf.json 必须包含 app.windows 数组")
            .iter()
            .find(|w| w["label"] == "main")
            .expect("tauri.conf.json 必须声明 main 窗口");
        // Ready-to-Show 约束：冷启动主窗口默认隐藏，待前端首帧水合完成或兜底定时器触发后显示。
        assert_eq!(base_main["visible"], false);
        // `macOSPrivateApi` 由基础 `tauri.conf.json` 唯一声明，避免与 `tauri.macos.conf.json` 重复漂移。
        assert_eq!(base_parsed["app"]["macOSPrivateApi"], true);

        let raw = include_str!("../tauri.macos.conf.json");
        let parsed: serde_json::Value =
            serde_json::from_str(raw).expect("tauri.macos.conf.json 必须是合法 JSON");
        assert!(
            parsed["app"].get("macOSPrivateApi").is_none(),
            "tauri.macos.conf.json 不得重复声明基础配置已有的 app.macOSPrivateApi"
        );
        let windows = parsed["app"]["windows"]
            .as_array()
            .expect("tauri.macos.conf.json 必须包含 app.windows 数组");
        let main = windows
            .iter()
            .find(|w| w["label"] == "main")
            .expect("tauri.macos.conf.json 必须声明 main 窗口");
        assert_eq!(main["visible"], false);
        assert_eq!(main["transparent"], true);
        assert_eq!(main["titleBarStyle"], "Overlay");
        assert_eq!(main["hiddenTitle"], true);
        // 防止 RFC 7396 数组整替丢失主窗口尺寸与入口页配置。
        assert_eq!(main["url"], "index.html");
        assert_eq!(main["width"], 1220);
        assert_eq!(main["height"], 780);

        let macos_bundle = &parsed["bundle"]["macOS"];
        assert_eq!(
            macos_bundle["entitlements"],
            "../../../packaging/macos/Entitlements.plist"
        );
        assert_eq!(macos_bundle["infoPlist"], "Info.macos.plist");
        assert_eq!(macos_bundle["minimumSystemVersion"], "14.0");

        let macos_plist = include_str!("../Info.macos.plist");
        assert!(macos_plist.contains("<key>NSBluetoothAlwaysUsageDescription</key>"));
        assert!(macos_plist.contains("<key>NSMicrophoneUsageDescription</key>"));
        assert!(!macos_plist.contains("UIBackgroundModes"));
        assert!(!macos_plist.contains("UISupportedExternalAccessoryProtocols"));
    }
}
