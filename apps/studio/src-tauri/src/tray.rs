//! 桌面端双窗口（`main` + `popover`）生命周期与系统托盘交互管理。
//!
//! 关键不变量：
//! 1. OTA 活动期（`handshaking` / `streaming` / `post_commit_hold` ≥5 s 保连期）内，
//!    `CloseRequested` 与托盘退出均严禁退出或关闭主窗，而是拉起聚焦主控台并广播阻断提示事件；
//! 2. `main` 窗口在非 OTA 且 `minimize_to_tray == true` 时拦截 `CloseRequested` 并隐藏；
//! 3. Linux `AppIndicator` 环境下托盘右键菜单显式提供「打开快捷控制浮窗」，保障 `popover` 必达；
//! 4. 非 Wayland 平台采用 `Position::TrayBottomCenter` 紧贴系统栏展开，并按当前屏幕 `work_area()`
//!    执行物理像素安全区钳位，防止 macOS 刘海菜单栏、Dock 或屏幕边缘裁切浮窗标题栏与底栏；
//!    Linux Wayland 会话改用 `TopRight`/居中回退并将失焦防抖放宽至 320 ms，禁用无边框透明规避 `WebKitGTK` 黑角；
//! 5. 语言切换时单次事件循环内同步重建托盘菜单、Tooltip 以及 `main` / `popover` 原生窗口标题。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mm3a_core::StudioLocale;
use serde_json::json;
use tauri::{
    App, AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_positioner::{Position, WindowExt};

use crate::commands::SNAPSHOT_EVENT;
use crate::error::CommandError;
use crate::state::StudioState;

pub const MAIN_WINDOW_LABEL: &str = "main";
pub const POPOVER_WINDOW_LABEL: &str = "popover";
/// 主窗口 Ready-to-Show 安全兜底延时：仅在极端异常导致前端握手超时时强制显示，
/// 避免冷启动或开发态模块加载期间过早暴露空白窗口；正常路径由前端首帧就绪主动触发。
#[cfg(debug_assertions)]
pub const MAIN_WINDOW_READY_FALLBACK_MS: u64 = 5_000;
#[cfg(not(debug_assertions))]
pub const MAIN_WINDOW_READY_FALLBACK_MS: u64 = 2_500;
/// 主窗口完成首帧展示后再延后静默预热隐藏托盘浮窗，避免启动瞬间双 `WKWebView` 争抢资源。
pub const POPOVER_PREWARM_DELAY_MS: u64 = 600;
/// 刷机或 ≥5 s 保连期间拦截关闭/退出时向双窗口广播的状态提示事件名。
pub const OTA_EXIT_BLOCKED_EVENT: &str = "studio://ota-exit-blocked";
/// 从托盘快捷浮窗定向导航主控台目标页签的事件名。
pub const NAVIGATE_EVENT: &str = "studio://navigate";

const TRAY_ICON_ID: &str = "mm3a-studio-tray";
const MENU_OPEN_POPOVER: &str = "open-popover";
const MENU_OPEN_MAIN: &str = "open-main";
const MENU_QUIT: &str = "quit-app";

const MAIN_WINDOW_DEFAULT_SIZE: (f64, f64) = (1220.0, 780.0);
const MAIN_WINDOW_MIN_SIZE: (f64, f64) = (920.0, 620.0);
/// 扩大托盘浮窗尺寸至 360×520，避免英文及夜间问候态裁剪底部按钮。
pub const POPOVER_WINDOW_SIZE: (f64, f64) = (360.0, 520.0);
/// 托盘浮窗外框与当前屏幕可见工作区四边保持的逻辑像素安全间距。
pub const POPOVER_WORK_AREA_MARGIN_LOGICAL: f64 = 8.0;

/// 屏幕可见工作区矩形（物理像素坐标，兼容副屏负坐标）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// 将托盘浮窗外框坐标（物理像素）严格钳位至当前屏幕可见工作区安全区内，
/// 确保顶部标题栏与底部按钮绝不被 macOS 刘海菜单栏、Dock、任务栏或屏幕边缘裁切。
pub fn clamp_popover_outer_position(
    pos_x: i32,
    pos_y: i32,
    win_width: u32,
    win_height: u32,
    work_area: PhysicalRect,
    scale_factor: f64,
) -> (i32, i32) {
    let safe_scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    #[allow(clippy::cast_possible_truncation)]
    let margin = (POPOVER_WORK_AREA_MARGIN_LOGICAL * safe_scale)
        .round()
        .clamp(0.0, f64::from(i32::MAX / 4)) as i32;

    let work_x = i64::from(work_area.x);
    let work_y = i64::from(work_area.y);
    let work_w = i64::from(work_area.width);
    let work_h = i64::from(work_area.height);
    let win_w = i64::from(win_width);
    let win_h = i64::from(win_height);
    let margin_i64 = i64::from(margin);

    let clamp_axis = |pos: i32, area_start: i64, area_len: i64, win_len: i64| -> i32 {
        let min_pos = area_start + margin_i64;
        let max_pos = area_start + area_len - win_len - margin_i64;
        let clamped = if max_pos >= min_pos {
            i64::from(pos).clamp(min_pos, max_pos)
        } else {
            // 极端小屏下优先保住左上角标题栏完整可见，且尽量不越过右下边界。
            let tight_max = (area_start + area_len - win_len).max(area_start);
            i64::from(pos).clamp(area_start, tight_max)
        };
        i32::try_from(clamped).unwrap_or_else(|_| {
            if clamped < i64::from(i32::MIN) {
                i32::MIN
            } else {
                i32::MAX
            }
        })
    };

    (
        clamp_axis(pos_x, work_x, work_w, win_w),
        clamp_axis(pos_y, work_y, work_h, win_h),
    )
}

/// X11 / macOS / Windows 下的 `Focused(false)` 与托盘点击去重防抖窗口（180 ms）。
pub const POPOVER_BLUR_DEBOUNCE: Duration = Duration::from_millis(180);
/// Linux Wayland 合成器下适当放宽失焦防抖至 320 ms，防止弹出或菜单切换瞬态失焦误关浮窗。
pub const POPOVER_BLUR_DEBOUNCE_WAYLAND: Duration = Duration::from_millis(320);

/// 检测当前是否处于 Linux Wayland 会话。
pub fn is_wayland_session() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// 按是否处于 Wayland 会话返回浮窗失焦防抖时长。
pub const fn popover_blur_debounce(is_wayland: bool) -> Duration {
    if is_wayland {
        POPOVER_BLUR_DEBOUNCE_WAYLAND
    } else {
        POPOVER_BLUR_DEBOUNCE
    }
}

/// Linux 下关闭无边框透明以避免 `WebKitGTK` 在部分合成器上出现黑角，其余桌面平台维持透明。
pub const fn popover_window_transparent() -> bool {
    !cfg!(target_os = "linux")
}

/// 原生桌面系统托盘与双窗口本地化文案集。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayStrings {
    pub open_popover_label: &'static str,
    pub open_main_label: &'static str,
    pub quit_label: &'static str,
    pub tooltip: &'static str,
    pub main_window_title: &'static str,
    pub popover_window_title: &'static str,
}

/// 按当前 `StudioLocale` 返回原生系统托盘菜单、Tooltip 与双窗口标题文案。
pub const fn tray_strings(locale: StudioLocale) -> TrayStrings {
    match locale {
        StudioLocale::ZhCn => TrayStrings {
            open_popover_label: "快捷控制",
            open_main_label: "打开主控台",
            quit_label: "退出 MM3A Studio",
            tooltip: "MM3A Studio — 水月雨有源监听中枢",
            main_window_title: "MM3A Studio — 水月雨有源监听中枢",
            popover_window_title: "MM3A 快捷控制",
        },
        StudioLocale::EnUs => TrayStrings {
            open_popover_label: "Quick Control",
            open_main_label: "Open Main Console",
            quit_label: "Quit MM3A Studio",
            tooltip: "MM3A Studio — MOONDROP Active Monitor Hub",
            main_window_title: "MM3A Studio — MOONDROP Active Monitor Hub",
            popover_window_title: "MM3A Quick Control",
        },
    }
}

/// 主窗关闭或托盘退出动作的纯逻辑决策结果（便于离线单测覆盖 OTA 防误退守卫）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseOrQuitDecision {
    /// OTA 活动期或 ≥5 s 保连期：禁止退出/关闭，拉起主窗并提示。
    BlockForActiveOta,
    /// 非 OTA 且勾选最小化到托盘：隐藏主窗驻留托盘。
    HideMainToTray,
    /// 允许正常关闭主窗。
    AllowClose,
    /// 允许正常退出进程。
    ExitApp,
}

/// 统一裁决 `CloseRequested` 与 `MENU_QUIT` 的行为，确保 OTA 期间绝不误退。
pub const fn decide_close_or_quit(
    ota_active: bool,
    minimize_to_tray: bool,
    is_quit: bool,
) -> CloseOrQuitDecision {
    if ota_active {
        return CloseOrQuitDecision::BlockForActiveOta;
    }
    if is_quit {
        return CloseOrQuitDecision::ExitApp;
    }
    if minimize_to_tray {
        CloseOrQuitDecision::HideMainToTray
    } else {
        CloseOrQuitDecision::AllowClose
    }
}

fn current_locale(app: &AppHandle) -> StudioLocale {
    app.try_state::<StudioState>()
        .map_or_else(StudioLocale::default, |st| st.locale())
}

fn build_tray_menu(app: &AppHandle, strings: TrayStrings) -> tauri::Result<Menu<tauri::Wry>> {
    let open_popover_item = MenuItem::with_id(
        app,
        MENU_OPEN_POPOVER,
        strings.open_popover_label,
        true,
        None::<&str>,
    )?;
    let open_main_item = MenuItem::with_id(
        app,
        MENU_OPEN_MAIN,
        strings.open_main_label,
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, strings.quit_label, true, None::<&str>)?;
    Menu::with_items(app, &[&open_popover_item, &open_main_item, &quit_item])
}

/// 实时同步原生托盘菜单、Tooltip 与 `main` / `popover` 双窗口标题至目标语言。
pub fn sync_desktop_locale(app: &AppHandle, locale: StudioLocale) {
    let strings = tray_strings(locale);

    if let Some(tray) = app.tray_by_id(TRAY_ICON_ID) {
        if let Ok(menu) = build_tray_menu(app, strings) {
            let _ = tray.set_menu(Some(menu));
        }
        let _ = tray.set_tooltip(Some(strings.tooltip));
    }

    if let Some(main_window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = main_window.set_title(strings.main_window_title);
    }

    if let Some(popover_window) = app.get_webview_window(POPOVER_WINDOW_LABEL) {
        let _ = popover_window.set_title(strings.popover_window_title);
    }

    crate::mascot::sync_mascot_window_locale(app, locale);
}

/// 纯逻辑防抖追踪器：隔离时间判断，便于离线单元测试验证两类竞态。
#[derive(Debug)]
pub struct PopoverToggleTracker {
    blur_debounce: Duration,
    last_blur_hide_at: Option<Instant>,
    last_toggle_show_at: Option<Instant>,
}

impl Default for PopoverToggleTracker {
    fn default() -> Self {
        Self::with_debounce(POPOVER_BLUR_DEBOUNCE)
    }
}

impl PopoverToggleTracker {
    pub const fn with_debounce(blur_debounce: Duration) -> Self {
        Self {
            blur_debounce,
            last_blur_hide_at: None,
            last_toggle_show_at: None,
        }
    }

    /// 菜单显式触发打开浮窗时记录展示时刻，防止菜单收起引发的瞬态失焦立即隐藏浮窗。
    pub fn mark_shown(&mut self, now: Instant) {
        self.last_toggle_show_at = Some(now);
    }

    /// 处理 `WindowEvent::Focused(false)`：若刚刚由托盘点击或菜单展示（< debounce），忽略瞬态失焦。
    pub fn should_hide_on_blur(&mut self, now: Instant) -> bool {
        if let Some(shown_at) = self.last_toggle_show_at
            && now.saturating_duration_since(shown_at) < self.blur_debounce
        {
            return false;
        }
        self.last_blur_hide_at = Some(now);
        true
    }

    /// 处理托盘左键点击：若窗口当前可见则隐藏；若不可见但刚因点击托盘触发失焦隐藏（< debounce），
    /// 则视本次点击为关闭意图，不再立即弹出。
    pub fn decide_on_tray_click(&mut self, currently_visible: bool, now: Instant) -> PopoverAction {
        if currently_visible {
            self.last_blur_hide_at = Some(now);
            return PopoverAction::Hide;
        }
        if let Some(hidden_at) = self.last_blur_hide_at
            && now.saturating_duration_since(hidden_at) < self.blur_debounce
        {
            return PopoverAction::Ignore;
        }
        self.last_toggle_show_at = Some(now);
        PopoverAction::Show
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopoverAction {
    Show,
    Hide,
    Ignore,
}

/// 统一裁决托盘浮窗失焦事件是否允许隐藏：
/// 仅当用户在设置中显式开启「点击外部自动收起」且当前未处于「置顶钉住」态时，才走防抖隐藏。
pub fn decide_popover_blur_hide(
    auto_hide_on_blur: bool,
    pinned: bool,
    tracker: &mut PopoverToggleTracker,
    now: Instant,
) -> bool {
    if !auto_hide_on_blur || pinned {
        return false;
    }
    tracker.should_hide_on_blur(now)
}

/// 实时同步托盘浮窗的置顶状态（`always_on_top`）。
pub fn sync_popover_window_prefs(app: &AppHandle, pinned: bool) {
    if let Some(popover) = app.get_webview_window(POPOVER_WINDOW_LABEL) {
        let _ = popover.set_always_on_top(pinned);
    }
}

fn current_popover_prefs(app: &AppHandle) -> (bool, bool) {
    app.try_state::<StudioState>().map_or((true, false), |st| {
        (st.popover_pinned(), st.popover_auto_hide_on_blur())
    })
}

fn notify_ota_exit_blocked(app: &AppHandle) {
    let _ = focus_main_window(app);
    if let Some(st) = app.try_state::<StudioState>() {
        let ota = st.ota_status();
        let _ = app.emit(
            OTA_EXIT_BLOCKED_EVENT,
            json!({
                "reason": "ota_in_progress",
                "phase": ota.phase,
                "blocksSent": ota.blocks_sent,
                "totalBlocks": ota.total_blocks,
                "holdRemainingMs": ota.hold_remaining_ms,
                "minPostCommitHoldMs": ota.min_post_commit_hold_ms,
            }),
        );
        if let Ok(snap) = st.snapshot() {
            let _ = app.emit(SNAPSHOT_EVENT, &snap);
        }
        crate::notifications::notify_ota_exit_blocked(app, &st);
    }
}

fn attach_main_close_interceptor(app: &AppHandle, main_window: &WebviewWindow) {
    let main_for_close = main_window.clone();
    let app_for_close = app.clone();
    main_window.on_window_event(move |event| match event {
        WindowEvent::ThemeChanged(_) => {
            crate::liquid_glass::handle_system_theme_changed(&app_for_close, MAIN_WINDOW_LABEL);
        }
        WindowEvent::CloseRequested { api, .. } => {
            let (ota_active, minimize_to_tray) = app_for_close
                .try_state::<StudioState>()
                .map_or((false, true), |st| {
                    (st.is_ota_active(), st.minimize_to_tray())
                });
            match decide_close_or_quit(ota_active, minimize_to_tray, false) {
                CloseOrQuitDecision::BlockForActiveOta => {
                    api.prevent_close();
                    notify_ota_exit_blocked(&app_for_close);
                }
                CloseOrQuitDecision::HideMainToTray => {
                    api.prevent_close();
                    let _ = main_for_close.hide();
                    if let Some(st) = app_for_close.try_state::<StudioState>() {
                        crate::notifications::notify_first_minimize_to_tray(&app_for_close, &st);
                    }
                }
                CloseOrQuitDecision::AllowClose | CloseOrQuitDecision::ExitApp => {
                    crate::mascot::destroy_mascot_window(&app_for_close);
                    if let Some(popover) = app_for_close.get_webview_window(POPOVER_WINDOW_LABEL) {
                        let _ = popover.hide();
                        let _ = popover.destroy();
                    }
                }
            }
        }
        _ => {}
    });
}

/// 托盘快捷浮窗运行时状态（统一托管防抖追踪器、会话类型与一次性延迟预热闸门）。
pub(crate) struct ManagedPopoverRuntime {
    tracker: Arc<Mutex<PopoverToggleTracker>>,
    is_wayland: bool,
    prewarm_scheduled: AtomicBool,
}

impl ManagedPopoverRuntime {
    fn new(is_wayland: bool) -> Self {
        Self {
            tracker: Arc::new(Mutex::new(PopoverToggleTracker::with_debounce(
                popover_blur_debounce(is_wayland),
            ))),
            is_wayland,
            prewarm_scheduled: AtomicBool::new(false),
        }
    }

    fn claim_post_ready_prewarm(&self) -> bool {
        !self.prewarm_scheduled.swap(true, Ordering::AcqRel)
    }
}

/// 幂等创建并初始化隐藏托盘快捷控制浮窗（供延迟预热与用户提前点击托盘按需共用）。
pub fn ensure_popover_window(app: &AppHandle) -> Result<WebviewWindow, CommandError> {
    if let Some(existing) = app.get_webview_window(POPOVER_WINDOW_LABEL) {
        return Ok(existing);
    }

    let strings = tray_strings(current_locale(app));
    let (initial_pinned, _) = current_popover_prefs(app);
    let tracker = app.try_state::<ManagedPopoverRuntime>().map_or_else(
        || {
            Arc::new(Mutex::new(PopoverToggleTracker::with_debounce(
                popover_blur_debounce(is_wayland_session()),
            )))
        },
        |runtime| Arc::clone(&runtime.tracker),
    );

    let popover_window = WebviewWindowBuilder::new(
        app,
        POPOVER_WINDOW_LABEL,
        WebviewUrl::App("tray.html".into()),
    )
    .title(strings.popover_window_title)
    .inner_size(POPOVER_WINDOW_SIZE.0, POPOVER_WINDOW_SIZE.1)
    .resizable(false)
    .decorations(false)
    .transparent(popover_window_transparent())
    .always_on_top(initial_pinned)
    .skip_taskbar(true)
    .visible(false)
    .build()
    .map_err(|err| CommandError::internal(format!("创建托盘快捷控制浮窗失败：{err}")))?;

    if let Err(err) =
        crate::liquid_glass::reapply_window_liquid_glass_for_label(app, POPOVER_WINDOW_LABEL)
    {
        eprintln!(
            "初始化窗口 `{POPOVER_WINDOW_LABEL}` 原生液态玻璃失败，已回退至跨平台光学引擎：{}",
            err.message
        );
    }

    attach_popover_window_events(app, &popover_window, &tracker);
    Ok(popover_window)
}

/// 供快捷键（`OpenTray`）及开发调试钩子显式拉起托盘快捷控制浮窗（同步置顶偏好并按当前会话安全定位）。
pub fn show_popover_window(app: &AppHandle) -> Result<(), CommandError> {
    let window = ensure_popover_window(app)?;
    let (pinned, _) = current_popover_prefs(app);
    let is_wayland =
        app.try_state::<ManagedPopoverRuntime>()
            .map_or_else(is_wayland_session, |runtime| {
                let mut guard = runtime
                    .tracker
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.mark_shown(Instant::now());
                runtime.is_wayland
            });
    let _ = window.set_always_on_top(pinned);
    position_popover_window(&window, is_wayland);
    window
        .show()
        .map_err(|err| CommandError::internal(format!("显示托盘浮窗失败：{err}")))?;
    let _ = window.unminimize();
    let _ = window.set_focus();
    crate::mascot::on_popover_visibility_changed(app, true);
    Ok(())
}

pub fn hide_popover_window(app: &AppHandle) -> Result<(), CommandError> {
    if let Some(popover) = app.get_webview_window(POPOVER_WINDOW_LABEL) {
        popover
            .hide()
            .map_err(|err| CommandError::internal(format!("隐藏托盘浮窗失败：{err}")))?;
        crate::mascot::on_popover_visibility_changed(app, false);
    }
    Ok(())
}

/// 供桌面桌宠双击或右键菜单一键唤出/收起托盘快捷控制浮窗。
pub fn toggle_popover_window(app: &AppHandle) -> Result<bool, CommandError> {
    if let Some(popover) = app.get_webview_window(POPOVER_WINDOW_LABEL)
        && popover.is_visible().unwrap_or(false)
    {
        hide_popover_window(app)?;
        return Ok(false);
    }
    show_popover_window(app)?;
    Ok(true)
}

pub fn focus_main_window(app: &AppHandle) -> Result<(), CommandError> {
    focus_main_window_tab(app, None)
}

/// 主窗口 Ready-to-Show 幂等状态机：确保首帧就绪或兜底定时器仅触发一次显示，
/// 不在用户主动最小化到托盘后误拉起窗口，并在窗口被销毁重建时重置。
#[derive(Debug, Default)]
pub struct MainWindowReadyState {
    shown_once: AtomicBool,
    focus_on_ready: AtomicBool,
}

impl MainWindowReadyState {
    /// 重建已销毁的主窗口前重置就绪门控，使新 `WebView` 可走完整的 Ready-to-Show 握手。
    pub fn reset_for_new_window(&self, focus_on_ready: bool) {
        self.focus_on_ready.store(focus_on_ready, Ordering::Release);
        self.shown_once.store(false, Ordering::Release);
    }

    /// 记录主窗口已由显式用户操作展示，防止滞后的就绪回调或兜底定时器再次触发。
    pub fn mark_shown(&self) {
        self.shown_once.store(true, Ordering::Release);
        self.focus_on_ready.store(false, Ordering::Release);
    }

    /// 查询主窗口是否已完成首次展示（供冷启动首帧快照快路径判断是否避让阻塞式硬件探测）。
    pub fn is_main_window_shown(&self) -> bool {
        self.shown_once.load(Ordering::Acquire)
    }

    /// 原子认领首次显示权：首次调用返回 `Some(should_focus)`，后续重复调用恒返回 `None`。
    pub fn claim_initial_show(&self) -> Option<bool> {
        if self.shown_once.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(self.focus_on_ready.swap(false, Ordering::AcqRel))
    }
}

/// 主窗口完成首帧渲染并显示后，再分批静默预热隐藏的托盘浮窗与透明桌宠，
/// 彻底消除冷启动阶段多 `WKWebView` 并发争抢 `WebContent` 进程、IPC 与构建缓存。
fn schedule_post_ready_prewarm(app: &AppHandle) {
    let should_schedule = app
        .try_state::<ManagedPopoverRuntime>()
        .is_some_and(|runtime| runtime.claim_post_ready_prewarm());
    if !should_schedule {
        return;
    }

    let app_for_popover = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(POPOVER_PREWARM_DELAY_MS)).await;
        if app_for_popover
            .get_webview_window(POPOVER_WINDOW_LABEL)
            .is_some()
        {
            return;
        }
        let app_on_main = app_for_popover.clone();
        let _ = app_for_popover.run_on_main_thread(move || {
            let _ = ensure_popover_window(&app_on_main);
        });
    });

    crate::mascot::schedule_mascot_prewarm(app.clone());
}

/// 前端完成首份快照、主题与玻璃水合并完成首帧排版后触发的幂等 Ready-to-Show 入口。
pub fn notify_main_window_ready(app: &AppHandle) -> bool {
    let should_focus = if let Some(ready_state) = app.try_state::<MainWindowReadyState>() {
        let Some(focus) = ready_state.claim_initial_show() else {
            // 若主窗已先被 `focus_main_window` 等路径展示，仍幂等确保延迟预热已排程。
            schedule_post_ready_prewarm(app);
            return false;
        };
        focus
    } else {
        false
    };

    let Some(main_window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return false;
    };
    if !main_window.is_visible().unwrap_or(false) {
        let _ = main_window.show();
    }
    if should_focus {
        let _ = main_window.unminimize();
        let _ = main_window.set_focus();
    }
    tracing::info!(should_focus, "主窗口首帧就绪并完成展现");
    schedule_post_ready_prewarm(app);
    true
}

/// 启动一次性主窗口就绪兜底异步任务：在 `MAIN_WINDOW_READY_FALLBACK_MS` 后若仍未展现则强制显示。
pub fn spawn_main_window_ready_fallback(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(MAIN_WINDOW_READY_FALLBACK_MS)).await;
        let _ = notify_main_window_ready(&app);
    });
}

/// 统一收口主窗口冷启动与关闭重建的生命周期：设置标题、绑定关闭/主题拦截、
/// 施加原生液态玻璃并武装 Ready-to-Show 兜底定时显示。
fn attach_main_window_lifecycle(
    app: &AppHandle,
    main_window: &WebviewWindow,
    title: &str,
    focus_on_ready: bool,
) {
    if let Some(ready_state) = app.try_state::<MainWindowReadyState>() {
        ready_state.reset_for_new_window(focus_on_ready);
    }
    let _ = main_window.set_title(title);
    attach_main_close_interceptor(app, main_window);
    if let Err(err) =
        crate::liquid_glass::reapply_window_liquid_glass_for_label(app, MAIN_WINDOW_LABEL)
    {
        eprintln!(
            "初始化窗口 `{MAIN_WINDOW_LABEL}` 原生液态玻璃失败，已回退至跨平台光学引擎：{}",
            err.message
        );
    }
    spawn_main_window_ready_fallback(app.clone());
}

fn build_rebuilt_main_window(app: &AppHandle, title: &str) -> Result<WebviewWindow, CommandError> {
    let builder =
        WebviewWindowBuilder::new(app, MAIN_WINDOW_LABEL, WebviewUrl::App("index.html".into()))
            .title(title)
            .inner_size(MAIN_WINDOW_DEFAULT_SIZE.0, MAIN_WINDOW_DEFAULT_SIZE.1)
            .min_inner_size(MAIN_WINDOW_MIN_SIZE.0, MAIN_WINDOW_MIN_SIZE.1)
            .center()
            .resizable(true)
            .visible(false);
    #[cfg(target_os = "macos")]
    let builder = builder
        .transparent(true)
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    builder
        .build()
        .map_err(|err| CommandError::internal(format!("重建主控台窗口失败：{err}")))
}

/// 拉起并聚焦主控台窗口，可选广播 `studio://navigate` 事件直达指定页签（如 `settings` / `console`）。
pub fn focus_main_window_tab(app: &AppHandle, tab: Option<&str>) -> Result<(), CommandError> {
    let strings = tray_strings(current_locale(app));
    if let Some(main) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        if let Some(ready_state) = app.try_state::<MainWindowReadyState>() {
            ready_state.mark_shown();
        }
        let _ = main.set_title(strings.main_window_title);
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
        // 即便主窗在前端首帧握手前被显式拉起（提前置位 `MainWindowReadyState::mark_shown`），
        // 也立即触发幂等延迟预热，避免托盘浮窗延后到首次点击才同步冷建而卡顿主线程。
        schedule_post_ready_prewarm(app);
    } else {
        // 当用户曾关闭驻留托盘并关闭主窗口时，按与冷启动一致的 Overlay 与 Ready-to-Show 形态安全重建。
        let rebuilt = build_rebuilt_main_window(app, strings.main_window_title)?;
        attach_main_window_lifecycle(app, &rebuilt, strings.main_window_title, true);
    }
    if let Some(target_tab) = tab.map(str::trim).filter(|t| !t.is_empty()) {
        let _ = app.emit(NAVIGATE_EVENT, json!({ "tab": target_tab }));
    }
    let _ = hide_popover_window(app);
    Ok(())
}

fn position_popover_window(window: &WebviewWindow, is_wayland: bool) {
    if is_wayland {
        // Wayland 不向客户端暴露托盘绝对坐标，托盘定位会漂移到 (0,0)，改用 TopRight 并居中兜底。
        if window.move_window(Position::TopRight).is_err() {
            let _ = window.center();
        }
    } else if window.move_window(Position::TrayBottomCenter).is_err() {
        let _ = window.center();
    }

    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    if let (Some(monitor), Ok(outer_pos)) = (monitor, window.outer_position()) {
        let scale_factor = monitor.scale_factor();
        let safe_scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        let outer_size = window
            .outer_size()
            .ok()
            .filter(|sz| sz.width > 0 && sz.height > 0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (win_width, win_height) = outer_size.map_or_else(
            || {
                (
                    (POPOVER_WINDOW_SIZE.0 * safe_scale).round().max(1.0) as u32,
                    (POPOVER_WINDOW_SIZE.1 * safe_scale).round().max(1.0) as u32,
                )
            },
            |sz| (sz.width, sz.height),
        );
        let area = monitor.work_area();
        let work_rect = PhysicalRect {
            x: area.position.x,
            y: area.position.y,
            width: area.size.width,
            height: area.size.height,
        };
        let (clamped_x, clamped_y) = clamp_popover_outer_position(
            outer_pos.x,
            outer_pos.y,
            win_width,
            win_height,
            work_rect,
            safe_scale,
        );
        if (clamped_x, clamped_y) != (outer_pos.x, outer_pos.y) {
            let _ = window.set_position(tauri::PhysicalPosition::new(clamped_x, clamped_y));
        }
    }
}

fn show_tray_popover(
    app: &AppHandle,
    tracker: &Arc<Mutex<PopoverToggleTracker>>,
    is_wayland: bool,
) {
    if let Ok(window) = ensure_popover_window(app) {
        let (pinned, _) = current_popover_prefs(app);
        {
            let mut guard = tracker
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.mark_shown(Instant::now());
        }
        let _ = window.set_always_on_top(pinned);
        position_popover_window(&window, is_wayland);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        crate::mascot::on_popover_visibility_changed(app, true);
    }
}

fn toggle_tray_popover(
    app: &AppHandle,
    tracker: &Arc<Mutex<PopoverToggleTracker>>,
    is_wayland: bool,
) {
    let currently_visible = app
        .get_webview_window(POPOVER_WINDOW_LABEL)
        .is_some_and(|window| window.is_visible().unwrap_or(false));
    let action = {
        let mut guard = tracker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.decide_on_tray_click(currently_visible, Instant::now())
    };
    match action {
        PopoverAction::Show => {
            if let Ok(window) = ensure_popover_window(app) {
                let (pinned, _) = current_popover_prefs(app);
                let _ = window.set_always_on_top(pinned);
                position_popover_window(&window, is_wayland);
                let _ = window.show();
                let _ = window.set_focus();
                crate::mascot::on_popover_visibility_changed(app, true);
            }
        }
        PopoverAction::Hide => {
            if let Some(window) = app.get_webview_window(POPOVER_WINDOW_LABEL) {
                let _ = window.hide();
                crate::mascot::on_popover_visibility_changed(app, false);
            }
        }
        PopoverAction::Ignore => {}
    }
}

fn attach_popover_window_events(
    app: &AppHandle,
    popover_window: &WebviewWindow,
    tracker: &Arc<Mutex<PopoverToggleTracker>>,
) {
    let popover_for_blur = popover_window.clone();
    let app_for_blur = app.clone();
    let tracker_for_blur = Arc::clone(tracker);
    popover_window.on_window_event(move |event| match event {
        WindowEvent::ThemeChanged(_) => {
            crate::liquid_glass::handle_system_theme_changed(&app_for_blur, POPOVER_WINDOW_LABEL);
        }
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            crate::mascot::on_popover_geometry_changed(&app_for_blur);
        }
        WindowEvent::Focused(true) => {
            crate::mascot::on_popover_focused(&app_for_blur);
        }
        WindowEvent::Focused(false) => {
            // 若用户正在点击或拖拽独立桌宠窗口，严禁误关托盘悬浮窗。
            if crate::mascot::is_mascot_protecting_popover_focus(&app_for_blur) {
                return;
            }
            let (pinned, auto_hide_on_blur) = current_popover_prefs(&app_for_blur);
            let should_hide = {
                let mut guard = tracker_for_blur
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                decide_popover_blur_hide(auto_hide_on_blur, pinned, &mut guard, Instant::now())
            };
            if should_hide {
                let _ = popover_for_blur.hide();
                crate::mascot::on_popover_visibility_changed(&app_for_blur, false);
            }
        }
        _ => {}
    });
}

/// 检测进程启动参数是否显式请求静默自启（仅 `--silent` 时抑制首帧聚焦，用户主动启动恒聚焦防 macOS 遮挡空白）。
pub fn is_silent_launch_args<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .skip(1)
        .any(|arg| arg.as_ref().eq_ignore_ascii_case("--silent"))
}

pub fn setup_desktop_tray(app: &mut App) -> tauri::Result<()> {
    let strings = tray_strings(current_locale(app.handle()));
    let is_wayland = is_wayland_session();

    // 先注册托盘浮窗运行时与一次性预热闸门，再挂载主窗生命周期，
    // 确保极端快启动下首帧就绪回调或显式拉起主窗绝不会错过 `ManagedPopoverRuntime` 状态。
    let popover_runtime = ManagedPopoverRuntime::new(is_wayland);
    let tracker = Arc::clone(&popover_runtime.tracker);
    app.manage(popover_runtime);

    // 仅在显式 `--silent` 静默自启时传 `focus_on_ready = false`；用户主动冷启恒传 `true`，
    // 防止 macOS 下主窗被最大化应用遮挡导致 WKWebView 挂起呈现整窗纯灰空白。
    let focus_on_ready = !is_silent_launch_args(std::env::args());
    if let Some(main_window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        attach_main_window_lifecycle(
            app.handle(),
            &main_window,
            strings.main_window_title,
            focus_on_ready,
        );
    }

    let menu = build_tray_menu(app.handle(), strings)?;
    let tracker_for_menu = Arc::clone(&tracker);
    let tracker_for_click = Arc::clone(&tracker);
    let tray_builder = TrayIconBuilder::with_id(TRAY_ICON_ID);
    #[cfg(target_os = "macos")]
    let tray_builder =
        tray_builder.icon_templated(tauri::include_image!("icons/tray-icon-macos-template.png"));
    #[cfg(not(target_os = "macos"))]
    let tray_builder = tray_builder.icon(tauri::include_image!("icons/tray-icon.png"));
    tray_builder
        .tooltip(strings.tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            MENU_OPEN_POPOVER => {
                show_tray_popover(app, &tracker_for_menu, is_wayland);
            }
            MENU_OPEN_MAIN => {
                let _ = focus_main_window(app);
            }
            MENU_QUIT => {
                let ota_active = app
                    .try_state::<StudioState>()
                    .is_some_and(|st| st.is_ota_active());
                match decide_close_or_quit(ota_active, false, true) {
                    CloseOrQuitDecision::BlockForActiveOta => notify_ota_exit_blocked(app),
                    CloseOrQuitDecision::ExitApp => {
                        crate::mascot::destroy_mascot_window(app);
                        app.exit(0);
                    }
                    CloseOrQuitDecision::HideMainToTray | CloseOrQuitDecision::AllowClose => {}
                }
            }
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            tauri_plugin_positioner::on_tray_event(tray.app_handle(), &event);
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_tray_popover(tray.app_handle(), &tracker_for_click, is_wayland);
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popover_never_hides_on_blur_by_default_or_when_pinned() {
        let t0 = Instant::now();
        let after_debounce = t0 + Duration::from_millis(600);

        // 默认策略（auto_hide_on_blur = false, pinned = true）：绝不因失焦隐藏。
        let mut tracker = PopoverToggleTracker::default();
        tracker.mark_shown(t0);
        assert!(!decide_popover_blur_hide(
            false,
            true,
            &mut tracker,
            after_debounce
        ));

        // 即使取消置顶但未开启自动收起（auto_hide_on_blur = false, pinned = false）：仍不隐藏。
        assert!(!decide_popover_blur_hide(
            false,
            false,
            &mut tracker,
            after_debounce
        ));

        // 开启自动收起但仍处于钉住状态（auto_hide_on_blur = true, pinned = true）：仍不隐藏。
        assert!(!decide_popover_blur_hide(
            true,
            true,
            &mut tracker,
            after_debounce
        ));
    }

    #[test]
    fn popover_auto_hides_on_blur_only_when_enabled_unpinned_and_past_debounce() {
        let t0 = Instant::now();
        let mut tracker = PopoverToggleTracker::with_debounce(POPOVER_BLUR_DEBOUNCE);
        tracker.mark_shown(t0);

        // 防抖窗内（50 ms < 180 ms）拒绝误隐藏。
        assert!(!decide_popover_blur_hide(
            true,
            false,
            &mut tracker,
            t0 + Duration::from_millis(50)
        ));

        // 超出防抖窗且未置顶 + 已开启自动收起 -> 允许隐藏。
        assert!(decide_popover_blur_hide(
            true,
            false,
            &mut tracker,
            t0 + Duration::from_millis(250)
        ));
    }

    #[test]
    fn main_window_ready_state_is_idempotent_and_resets_on_rebuild() {
        let ready = MainWindowReadyState::default();
        assert!(!ready.is_main_window_shown());

        // 冷启动首次认领返回 Some(false)（展示但不强抢焦点），二次认领为 None（严格幂等）。
        assert_eq!(ready.claim_initial_show(), Some(false));
        assert!(ready.is_main_window_shown());
        assert_eq!(ready.claim_initial_show(), None);
        assert_eq!(ready.claim_initial_show(), None);

        // 窗口销毁重建后重置门控并标记需要聚焦。
        ready.reset_for_new_window(true);
        assert!(!ready.is_main_window_shown());
        assert_eq!(ready.claim_initial_show(), Some(true));
        assert!(ready.is_main_window_shown());
        assert_eq!(ready.claim_initial_show(), None);

        // 若用户在就绪前已通过托盘或单实例显式拉起窗口，mark_shown 阻止兜底定时器重复触发。
        ready.reset_for_new_window(false);
        assert!(!ready.is_main_window_shown());
        ready.mark_shown();
        assert!(ready.is_main_window_shown());
        assert_eq!(ready.claim_initial_show(), None);
    }

    #[test]
    fn popover_prewarm_gate_claims_once() {
        let runtime = ManagedPopoverRuntime::new(false);
        assert!(runtime.claim_post_ready_prewarm());
        assert!(!runtime.claim_post_ready_prewarm());
        const {
            assert!(MAIN_WINDOW_READY_FALLBACK_MS >= 2_500);
            assert!(POPOVER_PREWARM_DELAY_MS == 600);
        }
    }

    #[test]
    fn early_focus_main_window_still_allows_single_idempotent_prewarm_claim() {
        let ready = MainWindowReadyState::default();
        let runtime = ManagedPopoverRuntime::new(false);

        // 模拟前端首帧就绪前即触发 `focus_main_window`：`mark_shown()` 先行置位，预热闸门同步认领一次。
        ready.mark_shown();
        assert!(ready.is_main_window_shown());
        assert!(runtime.claim_post_ready_prewarm());

        // 后续 `notify_main_window_ready` 与兜底定时器抵达时均不重复显窗、不重复派生预热任务。
        assert_eq!(ready.claim_initial_show(), None);
        assert!(!runtime.claim_post_ready_prewarm());
    }

    #[test]
    fn desktop_window_capabilities_grant_start_dragging_and_keep_default_mobile_safe() {
        fn parse_cap(raw: &str, name: &str) -> serde_json::Value {
            serde_json::from_str(raw)
                .unwrap_or_else(|err| panic!("解析 capability `{name}` 失败：{err}"))
        }

        fn string_list<'a>(cap: &'a serde_json::Value, field: &str) -> Vec<&'a str> {
            cap.get(field)
                .and_then(serde_json::Value::as_array)
                .map_or_default(|items| {
                    items
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .collect::<Vec<_>>()
                })
        }

        let default_cap = parse_cap(include_str!("../capabilities/default.json"), "default.json");
        let desktop_main_cap = parse_cap(
            include_str!("../capabilities/desktop-main.json"),
            "desktop-main.json",
        );
        let tray_cap = parse_cap(include_str!("../capabilities/tray.json"), "tray.json");
        let mascot_cap = parse_cap(include_str!("../capabilities/mascot.json"), "mascot.json");

        // 所有桌面窗口（main / popover / mascot）必须显式授予窗口拖拽权限，且限定在桌面平台。
        let desktop_caps = [
            ("desktop-main.json", MAIN_WINDOW_LABEL, &desktop_main_cap),
            ("tray.json", POPOVER_WINDOW_LABEL, &tray_cap),
            ("mascot.json", "mascot", &mascot_cap),
        ];
        for (file, expected_window, cap) in desktop_caps {
            let windows = string_list(cap, "windows");
            let platforms = string_list(cap, "platforms");
            let permissions = string_list(cap, "permissions");

            assert!(
                windows.contains(&expected_window),
                "{file} 的 windows 必须包含 `{expected_window}`"
            );
            assert!(
                permissions.contains(&"core:window:allow-start-dragging"),
                "{file} 必须授予 `core:window:allow-start-dragging`"
            );
            assert!(
                !platforms.is_empty()
                    && platforms
                        .iter()
                        .all(|p| matches!(*p, "linux" | "macOS" | "windows")),
                "{file} 必须限定在桌面平台（linux/macOS/windows），实际为：{platforms:?}"
            );
        }

        // default.json 同时覆盖桌面与移动端，严禁混入仅桌面端可用的窗口权限。
        let default_windows = string_list(&default_cap, "windows");
        let default_permissions = string_list(&default_cap, "permissions");
        assert!(default_windows.contains(&MAIN_WINDOW_LABEL));
        assert!(default_permissions.contains(&"core:default"));
        assert!(
            !default_permissions.contains(&"core:window:allow-start-dragging"),
            "default.json 供移动端共用，禁止混入桌面专属 `core:window:allow-start-dragging`"
        );
        assert!(
            !default_permissions.contains(&"core:window:allow-toggle-maximize"),
            "default.json 供移动端共用，禁止混入桌面专属 `core:window:allow-toggle-maximize`"
        );
        assert!(
            !default_permissions.contains(&"core:window:allow-set-ignore-cursor-events"),
            "default.json 供移动端共用，禁止混入桌面专属 `core:window:allow-set-ignore-cursor-events`"
        );
    }

    #[test]
    fn silent_launch_args_control_focus_on_ready() {
        assert!(!is_silent_launch_args(["mm3a-studio"]));
        assert!(!is_silent_launch_args(["mm3a-studio", "--profile", "dev"]));
        assert!(is_silent_launch_args(["mm3a-studio", "--silent"]));
        assert!(is_silent_launch_args(["mm3a-studio", "--SILENT"]));

        // 正常用户主动冷启：focus_on_ready = true（首帧就绪时聚焦主窗防 macOS 遮挡空白）
        let ready = MainWindowReadyState::default();
        ready.reset_for_new_window(!is_silent_launch_args(["mm3a-studio"]));
        assert_eq!(ready.claim_initial_show(), Some(true));

        // 静默自启（--silent）：focus_on_ready = false
        ready.reset_for_new_window(!is_silent_launch_args(["mm3a-studio", "--silent"]));
        assert_eq!(ready.claim_initial_show(), Some(false));
    }

    #[test]
    fn clamp_popover_outer_position_protects_macos_notch_menubar_and_right_edge() {
        // 14 寸 MacBook Pro 刘海屏（2x 缩放）：work_area.y = 74 避开顶部刘海菜单栏，底部留给 Dock。
        let work_area = PhysicalRect {
            x: 0,
            y: 74,
            width: 3_024,
            height: 1_810,
        };
        let (win_w, win_h) = (720, 1_040);
        // 8pt * 2.0 = 16px 安全边距 -> x ∈ [16, 2288], y ∈ [90, 828]。

        // 顶部被菜单栏或负坐标裁切 -> 强制拉回 90px（菜单栏下方 + 8pt 间距）。
        assert_eq!(
            clamp_popover_outer_position(1_200, -120, win_w, win_h, work_area, 2.0),
            (1_200, 90)
        );
        assert_eq!(
            clamp_popover_outer_position(1_200, 48, win_w, win_h, work_area, 2.0),
            (1_200, 90)
        );

        // 右上角托盘图标靠边导致浮窗右缘越出屏幕 -> 左移至 3024 - 720 - 16 = 2288。
        assert_eq!(
            clamp_popover_outer_position(2_650, 74, win_w, win_h, work_area, 2.0),
            (2_288, 90)
        );

        // 已在安全区内 -> 保持原坐标不变。
        assert_eq!(
            clamp_popover_outer_position(1_800, 110, win_w, win_h, work_area, 2.0),
            (1_800, 110)
        );
    }

    #[test]
    fn clamp_popover_outer_position_protects_bottom_dock_and_negative_secondary_display() {
        // 左侧外接副屏（负 X 坐标，1x 缩放），底部存在 Dock/任务栏。
        let secondary_work = PhysicalRect {
            x: -1_920,
            y: 25,
            width: 1_920,
            height: 980,
        };
        let (win_w, win_h) = (360, 520);
        // margin = 8 -> x ∈ [-1912, -368], y ∈ [33, 477]。

        // 底部溢出 Dock / Windows 任务栏 -> 钳位至 25 + 980 - 520 - 8 = 477。
        assert_eq!(
            clamp_popover_outer_position(-500, 960, win_w, win_h, secondary_work, 1.0),
            (-500, 477)
        );
        // 左缘与右缘均越界 -> 分别收敛至安全边界。
        assert_eq!(
            clamp_popover_outer_position(-2_100, 200, win_w, win_h, secondary_work, 1.0),
            (-1_912, 200)
        );
        assert_eq!(
            clamp_popover_outer_position(-100, 200, win_w, win_h, secondary_work, 1.0),
            (-368, 200)
        );
    }

    #[test]
    fn clamp_popover_outer_position_handles_small_screens_and_invalid_scale() {
        // 极端小屏：工作区高度小于浮窗高度 -> 顶部锚定在 work_area.y，确保标题栏恒可见。
        let tiny_work = PhysicalRect {
            x: 0,
            y: 38,
            width: 340,
            height: 480,
        };
        assert_eq!(
            clamp_popover_outer_position(50, -20, 360, 520, tiny_work, 1.0),
            (0, 38)
        );
        assert_eq!(
            clamp_popover_outer_position(-50, 200, 360, 520, tiny_work, 1.0),
            (0, 38)
        );

        // 紧贴屏：工作区刚好略大于浮窗但容不下双倍边距 -> 在 [work.y, work.y + slack] 内钳位。
        let tight_work = PhysicalRect {
            x: 0,
            y: 30,
            width: 368,
            height: 528,
        };
        assert_eq!(
            clamp_popover_outer_position(20, 10, 360, 520, tight_work, 1.0),
            (8, 30)
        );

        // 非法 scale_factor（0 / 负数 / NaN）安全回退至 1.0（margin = 8px）。
        let standard_work = PhysicalRect {
            x: 0,
            y: 24,
            width: 1_440,
            height: 850,
        };
        assert_eq!(
            clamp_popover_outer_position(1_300, 0, 360, 520, standard_work, 0.0),
            (1_072, 32)
        );
        assert_eq!(
            clamp_popover_outer_position(1_300, 0, 360, 520, standard_work, f64::NAN),
            (1_072, 32)
        );
    }
}
