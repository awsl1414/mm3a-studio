//! 桌面端双窗口（`main` + `popover`）生命周期与系统托盘交互管理。
//!
//! 关键不变量：
//! 1. `main` 窗口在 `minimize_to_tray == true` 时拦截 `CloseRequested` 并隐藏，避免误退进程；
//! 2. 若 `main` 已被真实关闭，`focus_main_window` 自动重建并重新绑定拦截器；
//! 3. `popover`（系统托盘快捷浮窗，原 `"tray"` 窗口统一命名）使用 180 ms 防抖消除点击托盘图标时
//!    先 `Focused(false)` 隐藏又立刻重开的跨平台竞态；
//! 4. 语言切换时单次事件循环内同步重建托盘菜单、Tooltip 以及 `main` / `popover` 原生窗口标题。

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mm3a_core::StudioLocale;
use tauri::{
    App, AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_positioner::{Position, WindowExt};

use crate::error::CommandError;
use crate::state::StudioState;

pub const MAIN_WINDOW_LABEL: &str = "main";
pub const POPOVER_WINDOW_LABEL: &str = "popover";
const TRAY_ICON_ID: &str = "mm3a-studio-tray";
const MENU_OPEN_MAIN: &str = "open-main";
const MENU_QUIT: &str = "quit-app";

const MAIN_WINDOW_DEFAULT_SIZE: (f64, f64) = (1220.0, 780.0);
const MAIN_WINDOW_MIN_SIZE: (f64, f64) = (920.0, 620.0);
const POPOVER_WINDOW_SIZE: (f64, f64) = (340.0, 480.0);

/// `Focused(false)` 与托盘图标点击去重防抖窗口（180 ms）。
pub const POPOVER_BLUR_DEBOUNCE: Duration = Duration::from_millis(180);

/// 原生桌面系统托盘与双窗口本地化文案集。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayStrings {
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
            open_main_label: "展开主控台",
            quit_label: "退出 MM3A Studio",
            tooltip: "MM3A Studio — 水月雨有源监听中枢",
            main_window_title: "MM3A Studio — 水月雨有源监听中枢",
            popover_window_title: "MM3A 快捷控制",
        },
        StudioLocale::EnUs => TrayStrings {
            open_main_label: "Open Main Console",
            quit_label: "Quit MM3A Studio",
            tooltip: "MM3A Studio — MOONDROP Active Monitor Hub",
            main_window_title: "MM3A Studio — MOONDROP Active Monitor Hub",
            popover_window_title: "MM3A Quick Control",
        },
    }
}

fn current_locale(app: &AppHandle) -> StudioLocale {
    app.try_state::<StudioState>()
        .map_or_else(StudioLocale::default, |st| st.locale())
}

/// 实时同步原生托盘菜单、Tooltip 与 `main` / `popover` 双窗口标题至目标语言。
pub fn sync_desktop_locale(app: &AppHandle, locale: StudioLocale) {
    let strings = tray_strings(locale);

    if let Some(tray) = app.tray_by_id(TRAY_ICON_ID) {
        if let (Ok(open_item), Ok(quit_item)) = (
            MenuItem::with_id(
                app,
                MENU_OPEN_MAIN,
                strings.open_main_label,
                true,
                None::<&str>,
            ),
            MenuItem::with_id(app, MENU_QUIT, strings.quit_label, true, None::<&str>),
        ) && let Ok(menu) = Menu::with_items(app, &[&open_item, &quit_item])
        {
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
}

/// 纯逻辑防抖追踪器：隔离时间判断，便于离线单元测试验证两类竞态。
#[derive(Debug, Default)]
pub struct PopoverToggleTracker {
    last_blur_hide_at: Option<Instant>,
    last_toggle_show_at: Option<Instant>,
}

impl PopoverToggleTracker {
    /// 处理 `WindowEvent::Focused(false)`：若刚刚由托盘点击展示（< 180 ms），忽略瞬态失焦。
    pub fn should_hide_on_blur(&mut self, now: Instant) -> bool {
        if let Some(shown_at) = self.last_toggle_show_at
            && now.saturating_duration_since(shown_at) < POPOVER_BLUR_DEBOUNCE
        {
            return false;
        }
        self.last_blur_hide_at = Some(now);
        true
    }

    /// 处理托盘左键点击：若窗口当前可见则隐藏；若不可见但刚因点击托盘触发失焦隐藏（< 180 ms），
    /// 则视本次点击为关闭意图，不再立即弹出。
    pub fn decide_on_tray_click(&mut self, currently_visible: bool, now: Instant) -> PopoverAction {
        if currently_visible {
            self.last_blur_hide_at = Some(now);
            return PopoverAction::Hide;
        }
        if let Some(hidden_at) = self.last_blur_hide_at
            && now.saturating_duration_since(hidden_at) < POPOVER_BLUR_DEBOUNCE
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

fn attach_main_close_interceptor(app: &AppHandle, main_window: &WebviewWindow) {
    let main_for_close = main_window.clone();
    let app_for_close = app.clone();
    main_window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            let should_hide = app_for_close
                .try_state::<StudioState>()
                .is_none_or(|st| st.minimize_to_tray());
            if should_hide {
                api.prevent_close();
                let _ = main_for_close.hide();
            }
        }
    });
}

pub fn hide_popover_window(app: &AppHandle) -> Result<(), CommandError> {
    if let Some(popover) = app.get_webview_window(POPOVER_WINDOW_LABEL) {
        popover
            .hide()
            .map_err(|err| CommandError::internal(format!("隐藏托盘浮窗失败：{err}")))?;
    }
    Ok(())
}

pub fn focus_main_window(app: &AppHandle) -> Result<(), CommandError> {
    let strings = tray_strings(current_locale(app));
    if let Some(main) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = main.set_title(strings.main_window_title);
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
    } else {
        // 当用户曾关闭驻留托盘并关闭主窗口时，允许从托盘安全重建主控台窗口。
        let rebuilt =
            WebviewWindowBuilder::new(app, MAIN_WINDOW_LABEL, WebviewUrl::App("index.html".into()))
                .title(strings.main_window_title)
                .inner_size(MAIN_WINDOW_DEFAULT_SIZE.0, MAIN_WINDOW_DEFAULT_SIZE.1)
                .min_inner_size(MAIN_WINDOW_MIN_SIZE.0, MAIN_WINDOW_MIN_SIZE.1)
                .center()
                .resizable(true)
                .visible(true)
                .build()
                .map_err(|err| CommandError::internal(format!("重建主控台窗口失败：{err}")))?;
        attach_main_close_interceptor(app, &rebuilt);
        let _ = rebuilt.set_focus();
    }
    let _ = hide_popover_window(app);
    Ok(())
}

fn toggle_tray_popover(app: &AppHandle, tracker: &Arc<Mutex<PopoverToggleTracker>>) {
    if let Some(window) = app.get_webview_window(POPOVER_WINDOW_LABEL) {
        let currently_visible = window.is_visible().unwrap_or(false);
        let action = {
            let mut guard = tracker
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.decide_on_tray_click(currently_visible, Instant::now())
        };
        match action {
            PopoverAction::Show => {
                let _ = window.move_window(Position::TrayCenter);
                let _ = window.show();
                let _ = window.set_focus();
            }
            PopoverAction::Hide => {
                let _ = window.hide();
            }
            PopoverAction::Ignore => {}
        }
    }
}

pub fn setup_desktop_tray(app: &mut App) -> tauri::Result<()> {
    let strings = tray_strings(current_locale(app.handle()));

    if let Some(main_window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = main_window.set_title(strings.main_window_title);
        attach_main_close_interceptor(app.handle(), &main_window);
    }

    let tracker = Arc::new(Mutex::new(PopoverToggleTracker::default()));

    // 桌面端预热隐藏的无边框浮窗（popover）以消除首次呼出托盘的启动延迟；移动端不构建此模块。
    let popover_window = WebviewWindowBuilder::new(
        app,
        POPOVER_WINDOW_LABEL,
        WebviewUrl::App("tray.html".into()),
    )
    .title(strings.popover_window_title)
    .inner_size(POPOVER_WINDOW_SIZE.0, POPOVER_WINDOW_SIZE.1)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .build()?;

    let popover_for_blur = popover_window.clone();
    let tracker_for_blur = Arc::clone(&tracker);
    popover_window.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            let should_hide = {
                let mut guard = tracker_for_blur
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.should_hide_on_blur(Instant::now())
            };
            if should_hide {
                let _ = popover_for_blur.hide();
            }
        }
    });

    let open_item = MenuItem::with_id(
        app,
        MENU_OPEN_MAIN,
        strings.open_main_label,
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, strings.quit_label, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &quit_item])?;

    let tray_icon = tauri::include_image!("icons/tray-icon.png");

    let tracker_for_click = Arc::clone(&tracker);
    TrayIconBuilder::with_id(TRAY_ICON_ID)
        .icon(tray_icon)
        .tooltip(strings.tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            MENU_OPEN_MAIN => {
                let _ = focus_main_window(app);
            }
            MENU_QUIT => app.exit(0),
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
                toggle_tray_popover(tray.app_handle(), &tracker_for_click);
            }
        })
        .build(app)?;

    Ok(())
}
