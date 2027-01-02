//! 独立隔离的 macOS 26/27 原生液态玻璃 (`NSGlassEffectView`) 与 `NSVisualEffectView` 回退桥接层。
//!
//! 全部 Objective-C FFI `unsafe` 严格收敛于本 crate，主工作区保持 `unsafe_code = "deny"`。
//! 仅调用 Apple 官方公开 API：`NSGlassEffectView.{style, cornerRadius, tintColor, effectIsInteractive}`，
//! 不依赖已弃用的 `cocoa`/`objc` 0.2 与任何私有 `_variant` SPI。

#![cfg(target_os = "macos")]

use std::ffi::c_void;
use std::panic::AssertUnwindSafe;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSUserInterfaceItemIdentification, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowOrderingMode, NSWorkspace, NSWorkspaceDidWakeNotification,
    NSWorkspaceWillSleepNotification,
};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{
    NSInteger, NSNotification, NSNotificationCenter, NSNumber, NSObjectProtocol, NSString,
    NSUserDefaults, ns_string,
};
use objc2_quartz_core::kCACornerCurveContinuous;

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
    /// macOS 27.0+ `effectIsInteractive`（默认 `NO`，仅对交互式浮窗如 `popover` 开启）。
    ///
    /// 结构边界：`NSGlassEffectView` 的交互反馈面向托管在其 `contentView` 内的原生 `AppKit` 控件，
    /// 而本桥接层为保证 z-order 确定性与双层防直透将 `WKWebView` 保留为同级上层兄弟视图，
    /// 因此 Web DOM 控件不会自动继承 `AppKit` `contentView` 级指针反馈，此为有意取舍。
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

/// 通过 macOS 原生 `NSWorkspace.sharedWorkspace.frontmostApplication` 零 fork 查询当前前台应用名称。
///
/// 优先返回非空 `localizedName`，为空时回退至 `bundleIdentifier`；全程仅调用 `objc2-app-kit` 安全绑定
/// （零 `unsafe`、零 `posix_spawn`、零 `osascript` 与 System Events 权限弹窗），并包裹 `autoreleasepool`
/// 确保在后台线程重复调用时零自动释放池泄漏。
pub fn frontmost_application_name() -> Option<String> {
    objc2::rc::autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let app = workspace.frontmostApplication()?;
        if let Some(name) = app.localizedName() {
            let text = name.to_string();
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
        if let Some(bundle_id) = app.bundleIdentifier() {
            let text = bundle_id.to_string();
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
        None
    })
}

/// macOS `NSWorkspace` 原生系统休眠 / 唤醒通知类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacOsPowerEvent {
    WillSleep,
    DidWake,
}

struct PowerObserverHandles {
    notification_center: Retained<NSNotificationCenter>,
    will_sleep: Retained<ProtocolObject<dyn NSObjectProtocol>>,
    did_wake: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

// SAFETY: `NSNotificationCenter` 的 observer 注册与 `removeObserver:` 均为线程安全 Foundation API，
// 且 `PowerObserverHandles` 受外层 `Mutex<Option<_>>` 独占串行保护，仅在注册和注销时访问。
unsafe impl Send for PowerObserverHandles {}

/// macOS `NSWorkspace.sharedWorkspace().notificationCenter()` 原生休眠 / 唤醒监听句柄。
///
/// 全程事件驱动（0 子进程、0 后台轮询线程、0.0% 闲置 CPU），在 [`Self::stop`] 或 [`Drop`] 时
/// 自动执行 `removeObserver:` 释放观察者与闭包的强引用，彻底杜绝通知泄漏与孤儿进程。
pub struct MacOsPowerObserver {
    handles: Mutex<Option<PowerObserverHandles>>,
}

impl std::fmt::Debug for MacOsPowerObserver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacOsPowerObserver")
            .field("active", &self.is_active())
            .finish()
    }
}

impl MacOsPowerObserver {
    /// 返回当前观察者是否仍处于已注册状态。
    pub fn is_active(&self) -> bool {
        self.handles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some()
    }

    /// 幂等注销 `NSWorkspace` 休眠与唤醒观察者并释放内部回调闭包。
    pub fn stop(&self) {
        let taken = self
            .handles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(handles) = taken {
            objc2::rc::autoreleasepool(|_| {
                // SAFETY: `will_sleep` 与 `did_wake` 均为该 `notification_center` 返回的有效观察者令牌，
                // 且外层 `Mutex::take` 保证了最多注销一次。
                unsafe {
                    handles
                        .notification_center
                        .removeObserver(handles.will_sleep.as_ref());
                    handles
                        .notification_center
                        .removeObserver(handles.did_wake.as_ref());
                }
            });
        }
    }
}

impl Drop for MacOsPowerObserver {
    fn drop(&mut self) {
        self.stop();
    }
}

fn register_power_observer_on_center(
    notification_center: Retained<NSNotificationCenter>,
    on_event: Arc<dyn Fn(MacOsPowerEvent) + Send + Sync>,
) -> MacOsPowerObserver {
    let cb_sleep = Arc::clone(&on_event);
    let will_sleep_block = RcBlock::new(move |_notification: NonNull<NSNotification>| {
        cb_sleep(MacOsPowerEvent::WillSleep);
    });
    let cb_wake = on_event;
    let did_wake_block = RcBlock::new(move |_notification: NonNull<NSNotification>| {
        cb_wake(MacOsPowerEvent::DidWake);
    });

    // SAFETY: 通知名称为系统静态常量，block 生命周期由 `NSNotificationCenter` 强持有直至 `removeObserver:`。
    let (will_sleep, did_wake) = unsafe {
        let will_sleep = notification_center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceWillSleepNotification),
            None,
            None,
            &will_sleep_block,
        );
        let did_wake = notification_center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceDidWakeNotification),
            None,
            None,
            &did_wake_block,
        );
        (will_sleep, did_wake)
    };

    MacOsPowerObserver {
        handles: Mutex::new(Some(PowerObserverHandles {
            notification_center,
            will_sleep,
            did_wake,
        })),
    }
}

/// 订阅 macOS `NSWorkspace.sharedWorkspace().notificationCenter()` 的原生系统休眠与唤醒通知。
///
/// 回调在投递线程（通常为 `AppKit` 主事件循环）同步执行，调用方应仅做非阻塞通道发送等 O(1) 操作。
pub fn register_power_observer<F>(on_event: F) -> MacOsPowerObserver
where
    F: Fn(MacOsPowerEvent) + Send + Sync + 'static,
{
    objc2::rc::autoreleasepool(|_| {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        register_power_observer_on_center(center, Arc::new(on_event))
    })
}

/// 将非有限（`NaN`/`±Inf`）或负值半径收敛为 `>= 0.0` 的有限 `f64`，
/// 防止触发 `CALayerInvalidGeometry` Objective-C 异常跨 FFI 展开导致 UB/中止。
fn sanitize_non_negative_f64(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// 将颜色分量收敛至 `0.0..=1.0` 有限范围，过滤 `NaN`/`±Inf`。
fn sanitize_unit_channel(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn srgb_color(tint: RgbaTint) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        sanitize_unit_channel(tint.r),
        sanitize_unit_channel(tint.g),
        sanitize_unit_channel(tint.b),
        sanitize_unit_channel(tint.a),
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

unsafe fn configure_wkwebview_background(view: &NSView, under_page_color: &NSColor) {
    if let Some(wk_cls) = AnyClass::get(c"WKWebView") {
        // SAFETY: `view` 为主线程有效 `NSView`，`wk_cls` 为运行时解析到的 `WKWebView` 类。
        let is_wk: bool = unsafe { msg_send![view, isKindOfClass: wk_cls] };
        if is_wk {
            // SAFETY: `view` 已通过 `WKWebView` 类型检查。
            let responds_kvc: bool =
                unsafe { msg_send![view, respondsToSelector: sel!(setValue:forKey:)] };
            if responds_kvc {
                // 使用 `objc2::exception::catch` 防御未来 macOS 移除 KVC 键 `"drawsBackground"`
                // 抛出 `NSUnknownKeyException` 导致的跨 FFI 异常展开 UB。
                let _ = objc2::exception::catch(AssertUnwindSafe(|| {
                    let no_val = NSNumber::new_bool(false);
                    let key = ns_string!("drawsBackground");
                    // SAFETY: `view` 响应 `setValue:forKey:`，参数均为有效 Foundation 对象；
                    // 潜在 `NSUnknownKeyException` 已由外层 `exception::catch` 捕获。
                    let _: () = unsafe { msg_send![view, setValue: &*no_val, forKey: key] };
                }));
            }
            // SAFETY: `view` 为有效 `WKWebView` 实例，查询是否响应公开方法 `setUnderPageBackgroundColor:`。
            let responds_under: bool =
                unsafe { msg_send![view, respondsToSelector: sel!(setUnderPageBackgroundColor:)] };
            if responds_under {
                // SAFETY: 已确认 `view` 响应 `setUnderPageBackgroundColor:` 且 `under_page_color` 为有效 `NSColor`。
                let _: () =
                    unsafe { msg_send![view, setUnderPageBackgroundColor: under_page_color] };
            }
        }
    }

    let subviews = view.subviews();
    for idx in 0..subviews.count() {
        let subview = subviews.objectAtIndex(idx);
        // SAFETY: 调用方已确保位于 AppKit 主线程，递归遍历同窗口有效子视图。
        unsafe { configure_wkwebview_background(&subview, under_page_color) };
    }
}

unsafe fn ensure_wkwebview_transparent(view: &NSView) {
    let clear = NSColor::clearColor();
    // SAFETY: 调用方位于 AppKit 主线程，`view` 与 `clear` 均有效。
    unsafe { configure_wkwebview_background(view, &clear) };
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
        // SAFETY: `view` 为 `content_view` 有效子视图，`glass_cls` 为运行期查询到的 `NSGlassEffectView`。
        let is_glass: bool = unsafe { msg_send![&*view, isKindOfClass: glass_cls] };
        if is_glass {
            view
        } else {
            view.removeFromSuperview();
            // SAFETY: 主线程分配并初始化新的 `NSGlassEffectView` 实例。
            unsafe { create_ns_glass_view(glass_cls, bounds)? }
        }
    } else {
        // SAFETY: 主线程分配并初始化新的 `NSGlassEffectView` 实例。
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
    // SAFETY: 运行期 selector 探测后再发送 `setStyle:`，防止未来 SDK 变更引发未识别 selector 异常。
    let supports_style: bool =
        unsafe { msg_send![&*glass_view, respondsToSelector: sel!(setStyle:)] };
    if supports_style {
        // SAFETY: 已验证 `glass_view` 响应 `setStyle:` 且 `style_raw` 为有效 `NSInteger`。
        let _: () = unsafe { msg_send![&*glass_view, setStyle: style_raw] };
    }

    let corner_radius: CGFloat = sanitize_non_negative_f64(config.corner_radius);
    // SAFETY: 运行期 selector 探测 `setCornerRadius:`。
    let supports_corner_radius: bool =
        unsafe { msg_send![&*glass_view, respondsToSelector: sel!(setCornerRadius:)] };
    if supports_corner_radius {
        // SAFETY: 已验证 `glass_view` 响应 `setCornerRadius:` 且 `corner_radius` 为有限非负值。
        let _: () = unsafe { msg_send![&*glass_view, setCornerRadius: corner_radius] };
    }
    if corner_radius > 0.0 {
        // 同步超椭圆连续曲率，消除玻璃视图层与 Apple 26/27 原生浮窗圆角的曲率微差。
        glass_view.setWantsLayer(true);
        if let Some(layer) = glass_view.layer() {
            // SAFETY: `kCACornerCurveContinuous` 为 QuartzCore 静态只读常量。
            layer.setCornerCurve(unsafe { kCACornerCurveContinuous });
        }
    }

    // SAFETY: 运行期 selector 探测 `setTintColor:`。
    let supports_tint_color: bool =
        unsafe { msg_send![&*glass_view, respondsToSelector: sel!(setTintColor:)] };
    if supports_tint_color {
        let tint_color = config.tint.map(srgb_color);
        let tint_ptr: *const NSColor = tint_color
            .as_deref()
            .map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: 已验证 `glass_view` 响应 `setTintColor:`，`tint_ptr` 在调用期间有效或为 null（清除着色）。
        let _: () = unsafe { msg_send![&*glass_view, setTintColor: tint_ptr] };
    }

    // macOS 27.0+ `effectIsInteractive`（按运行时 selector 探测启用，macOS 26.x 上安全跳过）。
    // 注意：`glass_view` 不托管 `WKWebView` 作为其 `contentView`，仅在支持交互态玻璃的浮窗上启用该标记；
    // 若后续需要原生 AppKit 控件级悬停/按压折射反馈，需由独立原生宿主视图承载，而非破坏 sibling 层级。
    // SAFETY: 运行期 selector 探测 `setEffectIsInteractive:`。
    let supports_interactive: bool =
        unsafe { msg_send![&*glass_view, respondsToSelector: sel!(setEffectIsInteractive:)] };
    if supports_interactive {
        // SAFETY: 已验证 `glass_view` 响应 `setEffectIsInteractive:`。
        let _: () = unsafe { msg_send![&*glass_view, setEffectIsInteractive: config.interactive] };
    }

    // 视图层级不变量：`NSGlassEffectView` 官方头文件仅保证 `contentView` 位于玻璃效果内，
    // 对任意直接 subview 不保证与玻璃或内容视图之间的 z-order。
    // 因此禁止将 `WKWebView` 塞入 `glass_view` 内部，而是把 `glass_view` 作为 `WKWebView` 的下层
    // sibling 插入 `NSWindow.contentView`，并在其更下方叠放 `NSVisualEffectView` 基底以实现确定性
    // z-order 与双层防直透（避免窗后终端代码或高对比文字清晰穿透）。
    // SAFETY: 在 AppKit 主线程读取视图父节点弱引用。
    if unsafe { glass_view.superview() }.is_none() {
        content_view.addSubview_positioned_relativeTo(
            &glass_view,
            NSWindowOrderingMode::Below,
            None,
        );
    }

    // 双层原生防直透光学基底：置于 `glass_view` 下方，与上层 `WKWebView` 共同构成三层确定性栈。
    apply_backdrop_visual_effect(mtm, content_view, &glass_view, config);
    Ok(())
}

fn apply_vev_continuous_corners(vev: &NSVisualEffectView, corner_radius: f64) {
    let radius = sanitize_non_negative_f64(corner_radius);
    if radius <= 0.0 {
        if let Some(layer) = vev.layer() {
            layer.setCornerRadius(0.0);
            layer.setMasksToBounds(false);
        }
        return;
    }
    vev.setWantsLayer(true);
    if let Some(layer) = vev.layer() {
        layer.setCornerRadius(radius);
        // SAFETY: `kCACornerCurveContinuous` 为 QuartzCore 静态只读常量。
        layer.setCornerCurve(unsafe { kCACornerCurveContinuous });
        layer.setMasksToBounds(true);
    }
}

fn configure_visual_effect_view(
    vev: &NSVisualEffectView,
    identifier: &str,
    bounds: objc2_foundation::NSRect,
    config: &NativeGlassConfig,
) {
    let view_id = NSString::from_str(identifier);
    vev.setIdentifier(Some(&view_id));
    vev.setFrame(bounds);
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
    apply_vev_continuous_corners(vev, config.corner_radius);
}

fn apply_backdrop_visual_effect(
    mtm: MainThreadMarker,
    content_view: &NSView,
    glass_view: &NSView,
    config: &NativeGlassConfig,
) {
    let bounds = content_view.bounds();
    // 原地复用已挂载的 `NSVisualEffectView` 基底，避免每次切主题/外观刷新重建 WindowServer 合成表面引起闪烁。
    if let Some(existing) = find_managed_subview(content_view, MANAGED_GLASS_BACKDROP_ID) {
        match existing.downcast::<NSVisualEffectView>() {
            Ok(vev) => {
                configure_visual_effect_view(&vev, MANAGED_GLASS_BACKDROP_ID, bounds, config);
                return;
            }
            Err(other) => {
                other.removeFromSuperview();
            }
        }
    }

    let vev = NSVisualEffectView::initWithFrame(mtm.alloc(), bounds);
    configure_visual_effect_view(&vev, MANAGED_GLASS_BACKDROP_ID, bounds, config);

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
    // SAFETY: `glass_cls` 为运行期已解析的 `NSGlassEffectView` 类，按 ObjC +1 所有权规则执行 `alloc` + `initWithFrame:`。
    let raw_alloc: *mut AnyObject = unsafe { msg_send![glass_cls, alloc] };
    if raw_alloc.is_null() {
        return Err("NSGlassEffectView alloc 返回空指针".to_owned());
    }
    // SAFETY: `raw_alloc` 非空，消费其 +1 所有权并返回初始化后的 +1 `NSView` 指针（或 null）。
    let raw_init: *mut NSView = unsafe { msg_send![raw_alloc, initWithFrame: bounds] };
    // SAFETY: `raw_init` 持有 `initWithFrame:` 返回的 +1 所有权，交由 `Retained::from_raw` 托管释放。
    unsafe { Retained::from_raw(raw_init) }
        .ok_or_else(|| "NSGlassEffectView initWithFrame 返回空指针".to_owned())
}

fn apply_visual_effect_fallback(
    mtm: MainThreadMarker,
    content_view: &NSView,
    config: &NativeGlassConfig,
) {
    let bounds = content_view.bounds();
    remove_managed_backdrop_view(content_view);

    if let Some(existing) = find_managed_glass_view(content_view) {
        match existing.downcast::<NSVisualEffectView>() {
            Ok(vev) => {
                configure_visual_effect_view(&vev, MANAGED_GLASS_VIEW_ID, bounds, config);
                return;
            }
            Err(other) => {
                other.removeFromSuperview();
            }
        }
    }

    let vev = NSVisualEffectView::initWithFrame(mtm.alloc(), bounds);
    configure_visual_effect_view(&vev, MANAGED_GLASS_VIEW_ID, bounds, config);

    content_view.addSubview_positioned_relativeTo(&vev, NSWindowOrderingMode::Below, None);
}

/// 通过比对 `NSApplication.sharedApplication.windows` 列表验证目标指针确实为当前进程
/// 由 `AppKit` 托管的存活 `NSWindow`（全程不解引用未验证的外部裸指针，杜绝 UB）。
fn resolve_managed_ns_window(
    _mtm: MainThreadMarker,
    ns_window_ptr: *mut c_void,
) -> Result<Retained<NSWindow>, String> {
    if ns_window_ptr.is_null() {
        return Err("NSWindow 指针为空".to_owned());
    }
    let Some(app_cls) = AnyClass::get(c"NSApplication") else {
        return Err("当前进程未加载 NSApplication".to_owned());
    };
    // SAFETY: 已在主线程确认 `NSApplication` 类存在，`sharedApplication` 为官方类方法。
    let app: Option<Retained<AnyObject>> = unsafe { msg_send![app_cls, sharedApplication] };
    let Some(app) = app else {
        return Err("无法获取 NSApplication.sharedApplication".to_owned());
    };
    // SAFETY: `app` 为主线程有效 `NSApplication` 单例，`windows` 返回 `NSArray<NSWindow>`。
    let windows: Option<Retained<objc2_foundation::NSArray<NSWindow>>> =
        unsafe { msg_send![&app, windows] };
    let Some(windows) = windows else {
        return Err("无法读取 NSApplication.windows 列表".to_owned());
    };
    let target = ns_window_ptr.cast_const();
    for window in &windows {
        let candidate = Retained::as_ptr(&window).cast::<c_void>();
        if candidate == target {
            return Ok(window);
        }
    }
    Err("目标指针不是当前 AppKit 托管的有效 NSWindow".to_owned())
}

/// 在 `AppKit` 主线程上向指定 `NSWindow` 应用或移除原生液态玻璃材质。
///
/// 安全保证：函数内部仅通过 `NSApplication.sharedApplication.windows` 的地址等值查找
/// 获取受托管的 `Retained<NSWindow>`，从不直接解引用传入的裸指针。
/// 仍建议仅传入来自 `tauri::WebviewWindow::ns_window()` 的窗口句柄并在 macOS 主线程调用。
pub fn apply_window_glass(
    ns_window_ptr: *mut c_void,
    config: &NativeGlassConfig,
) -> Result<NativeGlassBackend, String> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Err("apply_window_glass 必须在 macOS AppKit 主线程调用".to_owned());
    };
    let window = resolve_managed_ns_window(mtm, ns_window_ptr)?;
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
        // 同步禁用 WKWebView 默认白色底图并对齐主题底色，杜绝关闭玻璃材质时的冷启动白闪。
        // SAFETY: 已通过 `MainThreadMarker` 验证当前处于 AppKit 主线程，`content_view` 与 `bg` 均有效。
        unsafe { configure_wkwebview_background(&content_view, &bg) };
        window.invalidateShadow();
        return Ok(backend);
    }

    window.setOpaque(false);
    let clear = NSColor::clearColor();
    window.setBackgroundColor(Some(&clear));
    // SAFETY: 已在 AppKit 主线程，`content_view` 为受托管窗口的有效内容视图。
    unsafe { ensure_wkwebview_transparent(&content_view) };

    if let Some(cls) = glass_cls {
        // SAFETY: 已在 AppKit 主线程，`cls` 为运行期解析到的 `NSGlassEffectView` 类。
        unsafe { apply_ns_glass_effect(mtm, &content_view, cls, config)? };
    } else {
        apply_visual_effect_fallback(mtm, &content_view, config);
    }

    window.invalidateShadow();
    Ok(backend)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_observer_delivers_sleep_and_wake_and_unregisters_on_stop_and_drop() {
        let center = NSNotificationCenter::new();
        let received = Arc::new(Mutex::new(Vec::<MacOsPowerEvent>::new()));

        // 1. 显式 stop() 路径：注册期间精准收到 WillSleep / DidWake，stop() 后彻底注销且幂等。
        let received_cb = Arc::clone(&received);
        let observer = register_power_observer_on_center(
            center.clone(),
            Arc::new(move |evt| {
                received_cb
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(evt);
            }),
        );
        assert!(observer.is_active());

        // SAFETY: 测试专用独立 `NSNotificationCenter`，投递系统常量通知名称验证监听行为。
        unsafe {
            center.postNotificationName_object(NSWorkspaceWillSleepNotification, None);
            center.postNotificationName_object(NSWorkspaceDidWakeNotification, None);
        }
        assert_eq!(
            *received
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            vec![MacOsPowerEvent::WillSleep, MacOsPowerEvent::DidWake]
        );

        observer.stop();
        assert!(!observer.is_active());
        observer.stop();

        // SAFETY: 同上，注销后再次投递以确认不会再触发回调。
        unsafe {
            center.postNotificationName_object(NSWorkspaceWillSleepNotification, None);
            center.postNotificationName_object(NSWorkspaceDidWakeNotification, None);
        }
        assert_eq!(
            received
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .len(),
            2
        );

        // 2. Drop 路径：离开作用域后自动 removeObserver，后续投递不再触发回调。
        {
            let received_drop = Arc::clone(&received);
            let _scoped = register_power_observer_on_center(
                center.clone(),
                Arc::new(move |evt| {
                    received_drop
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(evt);
                }),
            );
            // SAFETY: 同上，验证作用域内可收到通知。
            unsafe {
                center.postNotificationName_object(NSWorkspaceWillSleepNotification, None);
            }
        }
        assert_eq!(
            received
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .len(),
            3
        );
        // SAFETY: 同上，验证 Drop 自动注销后不再触发回调。
        unsafe {
            center.postNotificationName_object(NSWorkspaceDidWakeNotification, None);
        }
        assert_eq!(
            received
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .len(),
            3
        );
    }

    #[test]
    fn workspace_power_observer_registers_and_stops_cleanly() {
        let observer = register_power_observer(|_| {});
        assert!(observer.is_active());
        observer.stop();
        assert!(!observer.is_active());
    }

    #[test]
    fn float_sanitizers_reject_nan_infinity_and_negative_values() {
        assert_eq!(sanitize_non_negative_f64(f64::NAN), 0.0);
        assert_eq!(sanitize_non_negative_f64(f64::INFINITY), 0.0);
        assert_eq!(sanitize_non_negative_f64(f64::NEG_INFINITY), 0.0);
        assert_eq!(sanitize_non_negative_f64(-12.0), 0.0);
        assert!((sanitize_non_negative_f64(18.5) - 18.5).abs() < 1e-9);

        assert_eq!(sanitize_unit_channel(f64::NAN), 0.0);
        assert_eq!(sanitize_unit_channel(f64::INFINITY), 0.0);
        assert_eq!(sanitize_unit_channel(f64::NEG_INFINITY), 0.0);
        assert_eq!(sanitize_unit_channel(-0.2), 0.0);
        assert_eq!(sanitize_unit_channel(1.8), 1.0);
        assert!((sanitize_unit_channel(0.42) - 0.42).abs() < 1e-9);

        // 非有限 RgbaTint 不得导致 NSColor 构造崩溃
        let _color = srgb_color(RgbaTint {
            r: f64::NAN,
            g: f64::INFINITY,
            b: f64::NEG_INFINITY,
            a: 2.0,
        });
    }
}
