//! 原生液态玻璃参数校验、归一化、光学梯度映射与窗口白名单解析。

use mm3a_core::{GlassSurfaceMode, StudioPreferences, is_valid_hex_color};
use serde_json::json;

use super::{LiquidGlassApplyRequest, system_color_scheme_str};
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
pub(super) const DEFAULT_COLOR_SCHEME: &str = "light";

const MAX_CORNER_RADIUS_PX: f64 = 64.0;
pub const DEFAULT_POPOVER_CORNER_RADIUS_PX: f64 = 26.0;
#[cfg(any(desktop, test))]
pub(super) const MAIN_WINDOW_LABEL_STR: &str = "main";
#[cfg(any(desktop, test))]
pub(super) const POPOVER_WINDOW_LABEL_STR: &str = "popover";

#[cfg(any(target_os = "macos", test))]
pub(super) const DEFAULT_DARK_MAIN_RGB: (f64, f64, f64) =
    (11.0 / 255.0, 14.0 / 255.0, 23.0 / 255.0);
#[cfg(any(target_os = "macos", test))]
pub(super) const DEFAULT_DARK_POPOVER_RGB: (f64, f64, f64) =
    (14.0 / 255.0, 19.0 / 255.0, 32.0 / 255.0);
#[cfg(any(target_os = "macos", test))]
pub(super) const DEFAULT_LIGHT_RGB: (f64, f64, f64) = (245.0 / 255.0, 247.0 / 255.0, 253.0 / 255.0);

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

        req.tint_hex = active_custom.filter(|_| !follow_system).and_then(|custom| {
            let tokens = if resolved_scheme == "dark" {
                &custom.variants.dark
            } else {
                &custom.variants.light
            };
            is_valid_hex_color(&tokens.bg).then(|| tokens.bg.to_ascii_lowercase())
        });
        req
    }
}

/// 窗口安全白名单：仅允许 `main` 与 `popover` 应用原生玻璃，显式排除 `mascot` 等悬浮窗口。
#[cfg(any(target_os = "macos", test))]
pub fn is_glass_eligible_window(label: &str) -> bool {
    super::ALLOWED_GLASS_WINDOWS.contains(&label.trim())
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

fn validate_enum_field<'a>(
    raw: Option<&'a str>,
    default: &'a str,
    allowed: &[&str],
    reason: &str,
    field: &str,
    label: &str,
) -> Result<&'a str, CommandError> {
    match raw.map(str::trim) {
        None | Some("") => Ok(default),
        Some(value) if allowed.contains(&value) => Ok(value),
        Some(invalid) => Err(CommandError::invalid_args(
            format!(
                "不支持的{label}：{invalid}（仅允许 {}）",
                allowed.join(" / ")
            ),
            Some(json!({ "reason": reason, field: invalid })),
        )),
    }
}

/// 校验并归一化前端传入的材质模式、光感强度、明暗方案、着色十六进制与圆角范围。
pub fn normalize_apply_request(
    req: &LiquidGlassApplyRequest,
) -> Result<LiquidGlassApplyRequest, CommandError> {
    let mode = req.mode.trim();
    if !VALID_GLASS_MODES.contains(&mode) {
        return Err(CommandError::invalid_args(
            format!("不支持的玻璃材质模式：{mode}（仅允许 off / frosted / liquid）"),
            Some(json!({ "reason": "invalid_glass_mode", "mode": mode })),
        ));
    }

    let intensity = validate_enum_field(
        req.intensity.as_deref(),
        DEFAULT_INTENSITY,
        &VALID_GLASS_INTENSITIES,
        "invalid_glass_intensity",
        "intensity",
        "玻璃光感强度",
    )?;
    let color_scheme = validate_enum_field(
        req.color_scheme.as_deref(),
        DEFAULT_COLOR_SCHEME,
        &VALID_COLOR_SCHEMES,
        "invalid_glass_color_scheme",
        "colorScheme",
        "窗口明暗外观",
    )?;

    let tint_hex = match req.tint_hex.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) if is_valid_hex_color(raw) => Some(raw.to_ascii_lowercase()),
        Some(invalid) => {
            return Err(CommandError::invalid_args(
                format!("非法玻璃着色十六进制颜色：{invalid}（期望 #RRGGBB）"),
                Some(json!({ "reason": "invalid_glass_tint_hex", "tintHex": invalid })),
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

/// 主题明暗 × 材质模式 × 三档强度的原生风格与透明度梯度查表。
///
/// 防廉价透字铁律：全档位一律使用 `Regular` + 底层 `NSVisualEffectView` 双层柔化基底，
/// 彻底禁用整窗 `Clear`；保持 `subtle` (~0.78) > `balanced` (~0.58) > `vivid` (~0.40) 阶梯。
#[cfg(any(target_os = "macos", test))]
fn resolve_native_optics(
    mode: &str,
    intensity: &str,
    color_scheme: &str,
    is_popover: bool,
) -> (ResolvedGlassStyle, f64) {
    // 列顺序：[dark_main, dark_popover, light_main, light_popover]
    let alphas = match (mode, intensity) {
        ("liquid", "subtle") => [0.78, 0.80, 0.80, 0.82],
        ("liquid", "vivid") => [0.40, 0.44, 0.42, 0.46],
        ("liquid", _) => [0.58, 0.62, 0.60, 0.64],
        ("frosted", "subtle") => [0.86, 0.88, 0.86, 0.88],
        ("frosted", "vivid") => [0.64, 0.68, 0.64, 0.68],
        ("frosted", _) => [0.76, 0.78, 0.76, 0.78],
        _ => return (ResolvedGlassStyle::Regular, 0.0),
    };
    let idx = usize::from(color_scheme == "light") * 2 + usize::from(is_popover);
    (ResolvedGlassStyle::Regular, alphas[idx])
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
            Some(json!({ "reason": "invalid_window_label" })),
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
            "dark"
        } else {
            "light"
        }
    } else {
        normalized
            .color_scheme
            .as_deref()
            .unwrap_or(DEFAULT_COLOR_SCHEME)
    }
    .to_owned();
    let window_theme = resolve_window_tauri_theme(follow_system, &color_scheme);

    let custom_rgb = (!follow_system)
        .then(|| normalized.tint_hex.as_deref().and_then(parse_hex_rgb))
        .flatten();
    let (r, g, b) = custom_rgb.unwrap_or(match (color_scheme == "light", is_popover) {
        (true, _) => DEFAULT_LIGHT_RGB,
        (false, true) => DEFAULT_DARK_POPOVER_RGB,
        (false, false) => DEFAULT_DARK_MAIN_RGB,
    });

    let (style, alpha) =
        resolve_native_optics(&normalized.mode, &intensity, &color_scheme, is_popover);
    let corner_radius = if is_popover {
        normalized
            .corner_radius
            .unwrap_or(DEFAULT_POPOVER_CORNER_RADIUS_PX)
    } else {
        0.0
    };

    Ok(ResolvedWindowGlassParams {
        enabled,
        interactive: enabled && is_popover && normalized.mode == "liquid",
        mode: normalized.mode,
        intensity,
        color_scheme,
        follow_system,
        window_theme,
        style,
        tint: enabled.then_some(ResolvedGlassTint { r, g, b, a: alpha }),
        opaque_fallback_bg: ResolvedGlassTint { r, g, b, a: 1.0 },
        corner_radius,
        is_popover,
        eligible,
    })
}
