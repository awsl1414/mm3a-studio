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

use mm3a_core::{StudioPreferences, StudioTheme, ThemeBaseScheme, is_valid_hex_color};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Manager};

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
const DEFAULT_COLOR_SCHEME: &str = "dark";

const MAX_CORNER_RADIUS_PX: f64 = 64.0;
pub const DEFAULT_POPOVER_CORNER_RADIUS_PX: f64 = 20.0;
const MAIN_WINDOW_LABEL_STR: &str = "main";
const POPOVER_WINDOW_LABEL_STR: &str = "popover";
const ALLOWED_GLASS_WINDOWS: [&str; 2] = [MAIN_WINDOW_LABEL_STR, POPOVER_WINDOW_LABEL_STR];

const DEFAULT_DARK_MAIN_RGB: (f64, f64, f64) = (11.0 / 255.0, 14.0 / 255.0, 23.0 / 255.0);
const DEFAULT_DARK_POPOVER_RGB: (f64, f64, f64) = (14.0 / 255.0, 19.0 / 255.0, 32.0 / 255.0);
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
}

impl LiquidGlassApplyRequest {
    /// 返回启动初始化时采用的默认原生液态玻璃配置。
    pub fn default_native() -> Self {
        Self {
            enabled: true,
            mode: "liquid".to_owned(),
            intensity: Some(DEFAULT_INTENSITY.to_owned()),
            color_scheme: Some(DEFAULT_COLOR_SCHEME.to_owned()),
            tint_hex: None,
            corner_radius: Some(DEFAULT_POPOVER_CORNER_RADIUS_PX),
        }
    }

    /// 结合持久化视觉偏好构造冷启动默认原生玻璃请求，避免暗/亮外观首帧错配。
    pub fn from_persisted_preferences(prefs: &StudioPreferences) -> Self {
        let mut req = Self::default_native();
        let active_custom = prefs
            .active_theme_id
            .as_deref()
            .and_then(|id| prefs.custom_themes.iter().find(|t| t.id == id));

        if let Some(custom) = active_custom {
            req.color_scheme = Some(
                match custom.base_scheme {
                    ThemeBaseScheme::Dark => "dark",
                    ThemeBaseScheme::Light => "light",
                }
                .to_owned(),
            );
            if is_valid_hex_color(&custom.tokens.bg) {
                req.tint_hex = Some(custom.tokens.bg.to_ascii_lowercase());
            }
        } else {
            req.color_scheme = Some(
                match prefs.theme {
                    StudioTheme::SakuraSky => "light",
                    StudioTheme::StarlightMonitor | StudioTheme::VdsfOverdrive => "dark",
                }
                .to_owned(),
            );
        }
        req
    }
}

/// 原生玻璃官方公开风格（与 `NSGlassEffectViewStyle` 1:1 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedGlassStyle {
    Regular,
    Clear,
}

/// 归一化 sRGB 着色值（每通道 `0.0..=1.0`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedGlassTint {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

/// 面向单窗口解析后的原生液态玻璃参数（便于跨平台单测校验梯度映射与白名单逻辑）。
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedWindowGlassParams {
    pub enabled: bool,
    pub mode: String,
    pub intensity: String,
    pub color_scheme: String,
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
    current_request: Mutex<Option<LiquidGlassApplyRequest>>,
}

impl LiquidGlassRuntimeState {
    #[cfg(any(target_os = "macos", test))]
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Relaxed);
    }

    /// 返回最近一次通过校验并应用的原始请求；若尚未由前端下发则返回 `None`。
    pub fn current_request(&self) -> Option<LiquidGlassApplyRequest> {
        self.current_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 返回当前生效配置；在首次显式下发前回退至默认原生液态玻璃配置。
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
pub fn is_glass_eligible_window(label: &str) -> bool {
    ALLOWED_GLASS_WINDOWS.contains(&label.trim())
}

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
/// 保证「柔和 (subtle) / 均衡 (balanced) / 通透 (vivid)」在原生层呈现肉眼立即可辨的阶梯差异：
/// - `subtle`：`Regular` 风格 + 较高着色不透明度（沉稳护眼、低背景干扰）
/// - `balanced`：`main=Clear` / `popover=Regular` + 中等着色（Apple 官方均衡液态玻璃）
/// - `vivid`：双窗 `Clear` + 极轻着色（极高通透水晶态）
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
                    if is_popover { 0.50 } else { 0.45 }
                } else if is_popover {
                    0.50
                } else {
                    0.42
                };
                (ResolvedGlassStyle::Regular, alpha)
            }
            "vivid" => {
                let alpha = if is_light {
                    if is_popover { 0.14 } else { 0.10 }
                } else if is_popover {
                    0.16
                } else {
                    0.10
                };
                (ResolvedGlassStyle::Clear, alpha)
            }
            // "balanced"
            _ => {
                let style = if is_popover {
                    ResolvedGlassStyle::Regular
                } else {
                    ResolvedGlassStyle::Clear
                };
                let alpha = if is_light {
                    if is_popover { 0.30 } else { 0.24 }
                } else if is_popover {
                    0.30
                } else {
                    0.22
                };
                (style, alpha)
            }
        },
        "frosted" => {
            let alpha = match intensity {
                "subtle" => {
                    if is_popover {
                        0.70
                    } else {
                        0.66
                    }
                }
                "vivid" => {
                    if is_popover {
                        0.52
                    } else {
                        0.48
                    }
                }
                _ => {
                    if is_popover {
                        0.62
                    } else {
                        0.58
                    }
                }
            };
            (ResolvedGlassStyle::Regular, alpha)
        }
        _ => (ResolvedGlassStyle::Regular, 0.0),
    }
}

/// 按窗口标签与当前生效配置校验并解析单窗口原生玻璃重放参数。
pub fn resolve_window_glass_params(
    label: &str,
    req: &LiquidGlassApplyRequest,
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
    let color_scheme = normalized
        .color_scheme
        .as_deref()
        .unwrap_or(DEFAULT_COLOR_SCHEME)
        .to_owned();

    let (base_r, base_g, base_b) = normalized
        .tint_hex
        .as_deref()
        .and_then(parse_hex_rgb)
        .unwrap_or_else(|| {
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
        style,
        tint,
        opaque_fallback_bg,
        interactive,
        corner_radius,
        is_popover,
        eligible,
    })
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
        ResolvedGlassStyle::Clear => mm3a_macos_glass::NativeGlassStyle::Clear,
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

    // 强同步 NSWindow 明暗外观（DarkAqua / Aqua），根绝暗色主题下原生玻璃发白灰雾。
    let tauri_theme = if params.color_scheme == "light" {
        tauri::Theme::Light
    } else {
        tauri::Theme::Dark
    };
    window
        .set_theme(Some(tauri_theme))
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

/// 同步主控台与托盘浮窗的原生液态玻璃材质状态；非 macOS 平台返回平滑降级态。
pub fn apply_window_glass(
    app: &AppHandle,
    runtime_state: &LiquidGlassRuntimeState,
    req: &LiquidGlassApplyRequest,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    let normalized_req = normalize_apply_request(req)?;

    #[cfg(target_os = "macos")]
    {
        let main_params =
            resolve_window_glass_params(crate::tray::MAIN_WINDOW_LABEL, &normalized_req)?;
        let popover_params =
            resolve_window_glass_params(crate::tray::POPOVER_WINDOW_LABEL, &normalized_req)?;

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
pub fn reapply_window_liquid_glass_for_label(
    app: &AppHandle,
    label: &str,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    let runtime_state = app.try_state::<LiquidGlassRuntimeState>();
    let effective = runtime_state.as_deref().map_or_else(
        LiquidGlassApplyRequest::default_native,
        LiquidGlassRuntimeState::effective_request,
    );
    let params = resolve_window_glass_params(label, &effective)?;

    #[cfg(target_os = "macos")]
    {
        let applied = apply_effect_to_macos_window(app, label.trim(), &params)?;
        let Some(state) = runtime_state.as_deref() else {
            return Err(CommandError::internal("原生液态玻璃运行时状态尚未注册"));
        };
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

        // 新版全字段请求反序列化
        let full_json = json!({
            "enabled": true,
            "mode": "liquid",
            "intensity": "vivid",
            "colorScheme": "light",
            "tintHex": "#F5F7FD",
            "cornerRadius": 20.0
        });
        let full_req: LiquidGlassApplyRequest =
            serde_json::from_value(full_json).expect("扩展 apply request 反序列化必须成功");
        assert_eq!(full_req.intensity.as_deref(), Some("vivid"));
        assert_eq!(full_req.color_scheme.as_deref(), Some("light"));
        assert_eq!(full_req.tint_hex.as_deref(), Some("#F5F7FD"));
        assert_eq!(full_req.corner_radius, Some(20.0));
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
                    (a_subtle - a_balanced) >= 0.14 && (a_balanced - a_vivid) >= 0.10,
                    "{scheme}/{label} 相邻档位视觉阶梯应足够明显"
                );

                assert_eq!(subtle.style, ResolvedGlassStyle::Regular);
                assert_eq!(vivid.style, ResolvedGlassStyle::Clear);
                if label == "popover" {
                    assert_eq!(balanced.style, ResolvedGlassStyle::Regular);
                    assert!(balanced.interactive);
                } else {
                    assert_eq!(balanced.style, ResolvedGlassStyle::Clear);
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
        };
        let saved = state
            .record_request(&frosted)
            .expect("合法 frosted 请求必须被记忆");
        assert_eq!(saved.mode, "frosted");
        assert_eq!(saved.intensity.as_deref(), Some("vivid"));
        assert_eq!(saved.color_scheme.as_deref(), Some("light"));
        assert_eq!(saved.tint_hex.as_deref(), Some("#abcdef"));
        assert_eq!(saved.corner_radius, Some(24.0));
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
        assert!((popover_params.corner_radius - 20.0).abs() < f64::EPSILON);
        assert!(popover_params.is_popover);
        assert!(popover_params.interactive);

        // mascot 窗口必须被安全白名单显式排除，禁止挂载原生玻璃。
        let mascot_params = resolve_window_glass_params("mascot", &liquid_req)
            .expect("mascot 窗口解析不应报错而应静默标记为不适用");
        assert!(!mascot_params.eligible);
        assert!(!mascot_params.enabled);
        assert!(mascot_params.tint.is_none());
        assert!(!mascot_params.interactive);

        // 缺省 corner_radius 时 popover 必须回退至默认 20 px。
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
    fn persisted_preferences_seed_initial_color_scheme_for_startup() {
        let mut prefs = StudioPreferences::default();
        let dark_req = LiquidGlassApplyRequest::from_persisted_preferences(&prefs);
        assert_eq!(dark_req.color_scheme.as_deref(), Some("dark"));

        prefs.theme = StudioTheme::SakuraSky;
        let light_req = LiquidGlassApplyRequest::from_persisted_preferences(&prefs);
        assert_eq!(light_req.color_scheme.as_deref(), Some("light"));
    }

    #[test]
    fn macos_config_override_enables_private_api_transparent_and_overlay_titlebar() {
        let raw = include_str!("../tauri.macos.conf.json");
        let parsed: serde_json::Value =
            serde_json::from_str(raw).expect("tauri.macos.conf.json 必须是合法 JSON");
        assert_eq!(parsed["app"]["macOSPrivateApi"], true);
        let windows = parsed["app"]["windows"]
            .as_array()
            .expect("tauri.macos.conf.json 必须包含 app.windows 数组");
        let main = windows
            .iter()
            .find(|w| w["label"] == "main")
            .expect("tauri.macos.conf.json 必须声明 main 窗口");
        assert_eq!(main["transparent"], true);
        assert_eq!(main["titleBarStyle"], "Overlay");
        assert_eq!(main["hiddenTitle"], true);
        // 防止 RFC 7396 数组整替丢失主窗口尺寸与入口页配置。
        assert_eq!(main["url"], "index.html");
        assert_eq!(main["width"], 1220);
        assert_eq!(main["height"], 780);
    }
}
