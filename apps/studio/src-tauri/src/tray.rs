use tauri::{
    App, AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_positioner::{Position, WindowExt};

const TRAY_ICON_ID: &str = "mm3a-studio-tray";
const MENU_OPEN_MAIN: &str = "open-main";
const MENU_QUIT: &str = "quit-app";

pub fn focus_main_window(app: &AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
    if let Some(tray) = app.get_webview_window("tray") {
        let _ = tray.hide();
    }
}

fn toggle_tray_popover(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("tray") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.move_window(Position::TrayCenter);
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

pub fn setup_desktop_tray(app: &mut App) -> tauri::Result<()> {
    // Pre-warm hidden frameless popover on desktop so tray toggle has zero startup latency
    // while keeping mobile builds completely free of multi-window desktop assumptions.
    let tray_window = WebviewWindowBuilder::new(app, "tray", WebviewUrl::App("tray.html".into()))
        .title("MM3A 快捷控制")
        .inner_size(340.0, 460.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;

    let tray_window_for_blur = tray_window.clone();
    tray_window.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            let _ = tray_window_for_blur.hide();
        }
    });

    let open_item = MenuItem::with_id(app, MENU_OPEN_MAIN, "展开主控台", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, "退出 MM3A Studio", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &quit_item])?;

    let tray_icon = tauri::include_image!("icons/tray-icon.png");

    TrayIconBuilder::with_id(TRAY_ICON_ID)
        .icon(tray_icon)
        .tooltip("MM3A Studio — 水月雨有源监听中枢")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            MENU_OPEN_MAIN => focus_main_window(app),
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            tauri_plugin_positioner::on_tray_event(tray.app_handle(), &event);
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_tray_popover(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}
