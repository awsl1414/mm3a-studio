//! 独立隔离的 macOS 26/27 原生液态玻璃 (`NSGlassEffectView`) 与 `NSVisualEffectView` 回退桥接层。
//!
//! 全部 Objective-C FFI `unsafe` 严格收敛于本 crate，主工作区保持 `unsafe_code = "forbid"`。
//! 仅调用 Apple 官方公开 API：`NSGlassEffectView.{style, cornerRadius, tintColor, effectIsInteractive}`，
//! 不依赖已弃用的 `cocoa`/`objc` 0.2 与任何私有 `_variant` SPI。

#![cfg(target_os = "macos")]

use std::ffi::c_void;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSUserInterfaceItemIdentification, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowOrderingMode,
};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{NSInteger, NSNumber, NSString, NSUserDefaults, ns_string};

const MANAGED_GLASS_VIEW_ID: &str = "mm3a.studio.nativeGlassView";
const MANAGED_GLASS_BACKDROP_ID: &str = "mm3a.studio.nativeGlassBackdrop";

/// macOS 26+ `NSGlassEffectViewStyle` 官方公开枚举值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeGlassStyle {
    /// `NSGlassEffectViewStyleRegular` (0)
    Regular,
    /// `NSGlassEffectViewStyleClear` (1)
    Clear,
}

impl NativeGlassStyle {
    const fn as_raw(self) -> NSInteger {
        match self {
            Self::Regular => 0,
            Self::Clear => 1,
        }
    }
}

/// sRGB 归一化着色参数（各分量 `0.0..=1.0`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RgbaTint {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

/// 单窗口原生液态玻璃配置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeGlassConfig {
    pub enabled: bool,
    pub style: NativeGlassStyle,
    pub corner_radius: f64,
    pub tint: Option<RgbaTint>,
    /// macOS 27+ `effectIsInteractive`（仅对交互式浮窗如 `popover` 开启）。
    pub interactive: bool,
    pub is_popover: bool,
    /// 关闭玻璃材质时恢复的窗口实色背景（sRGB，alpha 固定为 1.0）。
    pub opaque_fallback_bg: Option<RgbaTint>,
}

/// 当前宿主生效的 macOS 原生玻璃渲染后端。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeGlassBackend {
    NsGlassEffect,
    VisualEffectFallback,
}

/// 运行时检测系统是否提供 macOS 26+ 官方 `NSGlassEffectView` 类。
pub fn is_ns_glass_supported() -> bool {
    AnyClass::get(c"NSGlassEffectView").is_some()
}

/// 检测当前线程是否为 macOS `AppKit` 主线程。
pub fn is_main_thread() -> bool {
    MainThreadMarker::new().is_some()
}

/// 直接读取 macOS `NSUserDefaults` 全局域的 `AppleInterfaceStyle`，获取操作系统真实明暗外观。
///
/// 一旦窗口调用过 `NSWindow.setAppearance`（如 `window.set_theme(Some(Dark))`），窗口内嵌的
/// `WKWebView` 计算 `prefers-color-scheme` 会被钉死在窗口自身外观而非系统设置；
/// `NSUserDefaults::standardUserDefaults()` 线程安全且始终反映操作系统实时外观。
pub fn system_prefers_dark() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    defaults
        .stringForKey(ns_string!("AppleInterfaceStyle"))
        .is_some_and(|style| style.isEqualToString(ns_string!("Dark")))
}

fn srgb_color(tint: RgbaTint) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        tint.r.clamp(0.0, 1.0),
        tint.g.clamp(0.0, 1.0),
        tint.b.clamp(0.0, 1.0),
        tint.a.clamp(0.0, 1.0),
    )
}

fn find_managed_subview(content_view: &NSView, identifier: &str) -> Option<Retained<NSView>> {
    let target_id = NSString::from_str(identifier);
    let subviews = content_view.subviews();
    for idx in 0..subviews.count() {
        let subview = subviews.objectAtIndex(idx);
        if let Some(existing_id) = subview.identifier()
            && existing_id.isEqualToString(&target_id)
        {
            return Some(subview);
        }
    }
    None
}

fn find_managed_glass_view(content_view: &NSView) -> Option<Retained<NSView>> {
    find_managed_subview(content_view, MANAGED_GLASS_VIEW_ID)
}

fn remove_managed_backdrop_view(content_view: &NSView) {
    if let Some(existing) = find_managed_subview(content_view, MANAGED_GLASS_BACKDROP_ID) {
        existing.removeFromSuperview();
    }
}

unsafe fn ensure_wkwebview_transparent(view: &NSView) {
    if let Some(wk_cls) = AnyClass::get(c"WKWebView") {
        let is_wk: bool = unsafe { msg_send![view, isKindOfClass: wk_cls] };
        if is_wk {
            let responds_kvc: bool =
                unsafe { msg_send![view, respondsToSelector: sel!(setValue:forKey:)] };
            if responds_kvc {
                let no_val = NSNumber::new_bool(false);
                let key = ns_string!("drawsBackground");
                let _: () = unsafe { msg_send![view, setValue: &*no_val, forKey: key] };
            }
            let responds_under: bool =
                unsafe { msg_send![view, respondsToSelector: sel!(setUnderPageBackgroundColor:)] };
            if responds_under {
                let clear = NSColor::clearColor();
                let _: () = unsafe { msg_send![view, setUnderPageBackgroundColor: &*clear] };
            }
        }
    }

    let subviews = view.subviews();
    for idx in 0..subviews.count() {
        let subview = subviews.objectAtIndex(idx);
        unsafe { ensure_wkwebview_transparent(&subview) };
    }
}

unsafe fn apply_ns_glass_effect(
    mtm: MainThreadMarker,
    content_view: &NSView,
    glass_cls: &AnyClass,
    config: &NativeGlassConfig,
) -> Result<(), String> {
    let bounds = content_view.bounds();
    let existing = find_managed_glass_view(content_view);

    let glass_view: Retained<NSView> = if let Some(view) = existing {
        let is_glass: bool = unsafe { msg_send![&*view, isKindOfClass: glass_cls] };
        if is_glass {
            view
        } else {
            view.removeFromSuperview();
            unsafe { create_ns_glass_view(glass_cls, bounds)? }
        }
    } else {
        unsafe { create_ns_glass_view(glass_cls, bounds)? }
    };

    let view_id = NSString::from_str(MANAGED_GLASS_VIEW_ID);
    glass_view.setIdentifier(Some(&view_id));
    glass_view.setFrame(bounds);
    glass_view.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );

    // 整窗禁用 Clear 透字风格：始终走 Regular (0) 官方公开风格，绝不碰私有 `_variant`。
    let enforced_style = match config.style {
        NativeGlassStyle::Regular | NativeGlassStyle::Clear => NativeGlassStyle::Regular,
    };
    let style_raw: NSInteger = enforced_style.as_raw();
    let _: () = unsafe { msg_send![&*glass_view, setStyle: style_raw] };

    let corner_radius: CGFloat = config.corner_radius.max(0.0);
    let _: () = unsafe { msg_send![&*glass_view, setCornerRadius: corner_radius] };

    let tint_color = config.tint.map(srgb_color);
    let tint_ptr: *const NSColor = tint_color
        .as_deref()
        .map_or(std::ptr::null(), std::ptr::from_ref);
    let _: () = unsafe { msg_send![&*glass_view, setTintColor: tint_ptr] };

    // macOS 27+ 交互态玻璃属性（按运行时 selector 检测启用）。
    let supports_interactive: bool =
        unsafe { msg_send![&*glass_view, respondsToSelector: sel!(setEffectIsInteractive:)] };
    if supports_interactive {
        let _: () = unsafe { msg_send![&*glass_view, setEffectIsInteractive: config.interactive] };
    }

    if unsafe { glass_view.superview() }.is_none() {
        content_view.addSubview_positioned_relativeTo(
            &glass_view,
            NSWindowOrderingMode::Below,
            None,
        );
    }

    // 双层原生防直透光学基底：在 NSGlassEffectView 下方叠加可控 NSVisualEffectView，
    // 确保窗后终端代码/高对比文字被柔化为均匀氛围色晕，绝不允许清晰文字直透。
    apply_backdrop_visual_effect(mtm, content_view, &glass_view, config);
    Ok(())
}

fn apply_backdrop_visual_effect(
    mtm: MainThreadMarker,
    content_view: &NSView,
    glass_view: &NSView,
    config: &NativeGlassConfig,
) {
    let bounds = content_view.bounds();
    remove_managed_backdrop_view(content_view);

    let vev = NSVisualEffectView::initWithFrame(mtm.alloc(), bounds);
    let view_id = NSString::from_str(MANAGED_GLASS_BACKDROP_ID);
    vev.setIdentifier(Some(&view_id));
    vev.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    vev.setState(NSVisualEffectState::Active);
    vev.setMaterial(if config.is_popover {
        NSVisualEffectMaterial::Popover
    } else {
        NSVisualEffectMaterial::Sidebar
    });
    vev.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );

    if config.corner_radius > 0.0 {
        vev.setWantsLayer(true);
        if let Some(layer) = vev.layer() {
            layer.setCornerRadius(config.corner_radius);
            layer.setMasksToBounds(true);
        }
    }

    content_view.addSubview_positioned_relativeTo(
        &vev,
        NSWindowOrderingMode::Below,
        Some(glass_view),
    );
}

unsafe fn create_ns_glass_view(
    glass_cls: &AnyClass,
    bounds: objc2_foundation::NSRect,
) -> Result<Retained<NSView>, String> {
    let raw_alloc: *mut AnyObject = unsafe { msg_send![glass_cls, alloc] };
    if raw_alloc.is_null() {
        return Err("NSGlassEffectView alloc 返回空指针".to_owned());
    }
    let raw_init: *mut NSView = unsafe { msg_send![raw_alloc, initWithFrame: bounds] };
    unsafe { Retained::from_raw(raw_init) }
        .ok_or_else(|| "NSGlassEffectView initWithFrame 返回空指针".to_owned())
}

fn apply_visual_effect_fallback(
    mtm: MainThreadMarker,
    content_view: &NSView,
    config: &NativeGlassConfig,
) {
    let bounds = content_view.bounds();
    if let Some(existing) = find_managed_glass_view(content_view) {
        existing.removeFromSuperview();
    }
    remove_managed_backdrop_view(content_view);

    let vev = NSVisualEffectView::initWithFrame(mtm.alloc(), bounds);
    let view_id = NSString::from_str(MANAGED_GLASS_VIEW_ID);
    vev.setIdentifier(Some(&view_id));
    vev.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    vev.setState(NSVisualEffectState::Active);
    vev.setMaterial(if config.is_popover {
        NSVisualEffectMaterial::Popover
    } else {
        NSVisualEffectMaterial::Sidebar
    });
    vev.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );

    if config.corner_radius > 0.0 {
        vev.setWantsLayer(true);
        if let Some(layer) = vev.layer() {
            layer.setCornerRadius(config.corner_radius);
            layer.setMasksToBounds(true);
        }
    }

    content_view.addSubview_positioned_relativeTo(&vev, NSWindowOrderingMode::Below, None);
}

/// 在 `AppKit` 主线程上向指定 `NSWindow` 应用或移除原生液态玻璃材质。
///
/// 调用方必须确保：
/// - 处于 macOS 主线程（`is_main_thread() == true`）；
/// - `ns_window_ptr` 为有效的 `NSWindow*` 指针（通常来自 `tauri::WebviewWindow::ns_window()`）。
pub fn apply_window_glass(
    ns_window_ptr: *mut c_void,
    config: &NativeGlassConfig,
) -> Result<NativeGlassBackend, String> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Err("apply_window_glass 必须在 macOS AppKit 主线程调用".to_owned());
    };
    if ns_window_ptr.is_null() {
        return Err("NSWindow 指针为空".to_owned());
    }

    let window: &NSWindow = unsafe { &*ns_window_ptr.cast::<NSWindow>() };
    let Some(content_view) = window.contentView() else {
        return Err("NSWindow 缺少 contentView".to_owned());
    };

    let glass_cls = AnyClass::get(c"NSGlassEffectView");
    let backend = if glass_cls.is_some() {
        NativeGlassBackend::NsGlassEffect
    } else {
        NativeGlassBackend::VisualEffectFallback
    };

    if !config.enabled {
        if let Some(existing) = find_managed_glass_view(&content_view) {
            existing.removeFromSuperview();
        }
        remove_managed_backdrop_view(&content_view);
        window.setOpaque(true);
        let bg = config
            .opaque_fallback_bg
            .map_or_else(NSColor::windowBackgroundColor, |solid| {
                srgb_color(RgbaTint {
                    r: solid.r,
                    g: solid.g,
                    b: solid.b,
                    a: 1.0,
                })
            });
        window.setBackgroundColor(Some(&bg));
        window.invalidateShadow();
        return Ok(backend);
    }

    window.setOpaque(false);
    let clear = NSColor::clearColor();
    window.setBackgroundColor(Some(&clear));
    unsafe { ensure_wkwebview_transparent(&content_view) };

    if let Some(cls) = glass_cls {
        unsafe { apply_ns_glass_effect(mtm, &content_view, cls, config)? };
    } else {
        apply_visual_effect_fallback(mtm, &content_view, config);
    }

    window.invalidateShadow();
    Ok(backend)
}
