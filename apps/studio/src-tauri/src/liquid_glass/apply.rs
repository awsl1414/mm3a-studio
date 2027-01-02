//! 原生玻璃窗口应用、同步/异步主线程调度与重放入口。

#[cfg(desktop)]
use mm3a_core::AppearanceMode;
use tauri::AppHandle;
#[cfg(desktop)]
use tauri::Manager;

#[cfg(desktop)]
use super::detect_system_color_scheme;
#[cfg(any(target_os = "macos", test))]
use super::params::{MAIN_WINDOW_LABEL_STR, POPOVER_WINDOW_LABEL_STR};
use super::{
    LiquidGlassApplyRequest, LiquidGlassCapabilitiesDto, LiquidGlassRuntimeState,
    normalize_apply_request,
};
#[cfg(target_os = "macos")]
use super::{ResolvedGlassStyle, is_glass_eligible_window};
#[cfg(any(target_os = "macos", test))]
use super::{ResolvedWindowGlassParams, resolve_window_glass_params_with_system_scheme};
use crate::error::CommandError;

/// 查询当前宿主平台的原生液态玻璃能力。
pub fn get_capabilities(
    app: &AppHandle,
    runtime_state: &LiquidGlassRuntimeState,
) -> LiquidGlassCapabilitiesDto {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        let backend = if mm3a_macos_glass::is_ns_glass_supported() {
            super::BACKEND_MACOS_NS_GLASS
        } else {
            super::BACKEND_MACOS_VISUAL_EFFECT_FALLBACK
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
struct PreparedWindowApply {
    window: tauri::WebviewWindow,
    target: &'static str,
    theme: Option<tauri::Theme>,
    native_cfg: mm3a_macos_glass::NativeGlassConfig,
}

#[cfg(target_os = "macos")]
fn prepare_macos_window_apply(
    app: &AppHandle,
    label: &str,
    params: &ResolvedWindowGlassParams,
) -> Option<PreparedWindowApply> {
    if !params.eligible || !is_glass_eligible_window(label) {
        return None;
    }
    let window = app.get_webview_window(label)?;
    let target = if params.is_popover {
        "托盘浮窗"
    } else {
        "主窗口"
    };
    Some(PreparedWindowApply {
        window,
        target,
        theme: params.window_theme,
        native_cfg: to_native_config(params),
    })
}

/// 在主线程同步更新窗口外观与原生玻璃视图（`follow_system == true` 时传 `None` 解除强钉）。
#[cfg(target_os = "macos")]
fn apply_native_on_window(
    win: &tauri::WebviewWindow,
    theme: Option<tauri::Theme>,
    cfg: &mm3a_macos_glass::NativeGlassConfig,
) -> Result<(), String> {
    win.set_theme(theme)
        .map_err(|err| format!("同步系统外观失败：{err}"))?;
    let ns_win = win
        .ns_window()
        .map_err(|err| format!("获取 NSWindow 句柄失败：{err}"))?;
    mm3a_macos_glass::apply_window_glass(ns_win, cfg).map(|_| ())
}

#[cfg(target_os = "macos")]
fn map_apply_result(target: &str, result: Result<(), String>) -> Result<bool, CommandError> {
    result
        .map(|()| true)
        .map_err(|err| CommandError::internal(format!("设置{target}原生玻璃材质失败：{err}")))
}

#[cfg(target_os = "macos")]
fn apply_effect_to_macos_window(
    app: &AppHandle,
    label: &str,
    params: &ResolvedWindowGlassParams,
) -> Result<bool, CommandError> {
    let Some(prepared) = prepare_macos_window_apply(app, label, params) else {
        return Ok(false);
    };
    let result = if mm3a_macos_glass::is_main_thread() {
        apply_native_on_window(&prepared.window, prepared.theme, &prepared.native_cfg)
    } else {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let win = prepared.window.clone();
        let theme = prepared.theme;
        let cfg = prepared.native_cfg;
        prepared
            .window
            .run_on_main_thread(move || {
                let _ = tx.send(apply_native_on_window(&win, theme, &cfg));
            })
            .map_err(|err| {
                CommandError::internal(format!("调度{}主线程玻璃更新失败：{err}", prepared.target))
            })?;
        rx.recv().map_err(|_| {
            CommandError::internal(format!("等待{}主线程玻璃更新结果中断", prepared.target))
        })?
    };
    map_apply_result(prepared.target, result)
}

/// 异步非阻塞版本：使用 `tokio::sync::oneshot` 等待主线程完成，严禁阻塞 Tokio worker。
#[cfg(target_os = "macos")]
async fn apply_effect_to_macos_window_async(
    app: &AppHandle,
    label: &str,
    params: &ResolvedWindowGlassParams,
) -> Result<bool, CommandError> {
    let Some(prepared) = prepare_macos_window_apply(app, label, params) else {
        return Ok(false);
    };
    let result = if mm3a_macos_glass::is_main_thread() {
        apply_native_on_window(&prepared.window, prepared.theme, &prepared.native_cfg)
    } else {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let win = prepared.window.clone();
        let theme = prepared.theme;
        let cfg = prepared.native_cfg;
        prepared
            .window
            .run_on_main_thread(move || {
                let _ = tx.send(apply_native_on_window(&win, theme, &cfg));
            })
            .map_err(|err| {
                CommandError::internal(format!("调度{}主线程玻璃更新失败：{err}", prepared.target))
            })?;
        rx.await.map_err(|_| {
            CommandError::internal(format!("等待{}主线程玻璃更新结果中断", prepared.target))
        })?
    };
    map_apply_result(prepared.target, result)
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

/// 异步同步主控台与托盘浮窗的原生液态玻璃材质状态（macOS 使用 `oneshot` 等待主线程，绝不阻塞同步 IPC 派发线程）。
pub async fn apply_window_glass_async(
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
            apply_effect_to_macos_window_async(app, crate::tray::MAIN_WINDOW_LABEL, &main_params)
                .await?;
        let applied_popover = apply_effect_to_macos_window_async(
            app,
            crate::tray::POPOVER_WINDOW_LABEL,
            &popover_params,
        )
        .await?;
        let _ = runtime_state.record_request(&normalized_req)?;
        runtime_state.set_active(main_params.enabled && (applied_main || applied_popover));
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

/// 同步主控台与托盘浮窗的原生液态玻璃材质状态；非 macOS 平台返回平滑降级态。
#[allow(dead_code)]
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
        let _ = runtime_state.record_request(&normalized_req)?;
        runtime_state.set_active(main_params.enabled && (applied_main || applied_popover));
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

#[cfg(target_os = "macos")]
fn prepare_reapply<'a>(
    app: &'a AppHandle,
    label: &str,
    runtime_state: Option<&'a tauri::State<'a, LiquidGlassRuntimeState>>,
) -> Result<(&'a LiquidGlassRuntimeState, ResolvedWindowGlassParams), CommandError> {
    let effective = runtime_state.map_or_else(LiquidGlassApplyRequest::default_native, |s| {
        s.effective_request()
    });
    let system_scheme = detect_system_color_scheme(app);
    let params = resolve_window_glass_params_with_system_scheme(label, &effective, system_scheme)?;
    let state = runtime_state
        .map(std::ops::Deref::deref)
        .ok_or_else(|| CommandError::internal("原生液态玻璃运行时状态尚未注册"))?;
    Ok((state, params))
}

/// 按当前运行时记忆的液态玻璃配置，为指定窗口标签重放原生材质（供启动初始化与主窗口关闭重建后调用）。
#[cfg(desktop)]
#[cfg_attr(not(target_os = "macos"), allow(clippy::unnecessary_wraps))]
pub fn reapply_window_liquid_glass_for_label(
    app: &AppHandle,
    label: &str,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    let runtime_state = app.try_state::<LiquidGlassRuntimeState>();
    #[cfg(target_os = "macos")]
    {
        let (state, params) = prepare_reapply(app, label, runtime_state.as_ref())?;
        let _applying = state.enter_applying();
        if apply_effect_to_macos_window(app, label.trim(), &params)? {
            state.set_active(params.enabled);
        }
        Ok(get_capabilities(app, state))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = label;
        if let Some(state) = runtime_state.as_deref() {
            state.set_active(false);
        }
        Ok(LiquidGlassCapabilitiesDto::non_macos())
    }
}

/// 异步重放单窗口原生玻璃材质（供 `async` Tauri 命令在 Tokio worker 上无阻塞调用）。
#[cfg(desktop)]
#[cfg_attr(not(target_os = "macos"), allow(clippy::unnecessary_wraps))]
pub async fn reapply_window_liquid_glass_for_label_async(
    app: &AppHandle,
    label: &str,
) -> Result<LiquidGlassCapabilitiesDto, CommandError> {
    let runtime_state = app.try_state::<LiquidGlassRuntimeState>();
    #[cfg(target_os = "macos")]
    {
        let (state, params) = prepare_reapply(app, label, runtime_state.as_ref())?;
        let _applying = state.enter_applying();
        if apply_effect_to_macos_window_async(app, label.trim(), &params).await? {
            state.set_active(params.enabled);
        }
        Ok(get_capabilities(app, state))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = label;
        tokio::task::yield_now().await;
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
