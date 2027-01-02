//! 透明区点击穿透（HitRect + 30 Hz 光标轮询边缘翻转）与 `popover` 失焦保护窗。

#[cfg(desktop)]
use std::sync::Arc;
#[cfg(desktop)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[cfg(desktop)]
use tauri::{AppHandle, LogicalSize, Manager};

use super::{INTERACTION_FOCUS_GUARD, MascotHitRectDto, MascotWindowManager};
#[cfg(desktop)]
use super::{
    MASCOT_COMPACT_WAYLAND_SIZE, MASCOT_WINDOW_LABEL, MASCOT_WINDOW_SIZE, is_wayland_session,
};
#[cfg(desktop)]
use crate::error::CommandError;

#[cfg(desktop)]
const HIT_TEST_POLL_INTERVAL: Duration = Duration::from_millis(33);

/// 校验全局物理光标坐标是否落入 `mascot` 窗口的前端命中矩形内（用于拦截 macOS 失焦竞态）。
pub fn is_cursor_in_mascot_hit_regions(
    cursor_phys: (f64, f64),
    window_outer_pos_phys: (i32, i32),
    scale_factor: f64,
    regions: &[MascotHitRectDto],
) -> bool {
    if !cursor_phys.0.is_finite() || !cursor_phys.1.is_finite() {
        return false;
    }
    let safe_scale = if scale_factor.is_finite() && scale_factor > 0.1 {
        scale_factor
    } else {
        1.0
    };
    let local_x = (cursor_phys.0 - f64::from(window_outer_pos_phys.0)) / safe_scale;
    let local_y = (cursor_phys.1 - f64::from(window_outer_pos_phys.1)) / safe_scale;
    point_in_hit_regions(local_x, local_y, regions)
}

/// 校验窗口局部逻辑坐标是否命中任一前端上报的有效交互矩形。
pub fn point_in_hit_regions(local_x: f64, local_y: f64, regions: &[MascotHitRectDto]) -> bool {
    if !local_x.is_finite() || !local_y.is_finite() {
        return false;
    }
    regions.iter().any(|rect| {
        rect.width > 0.0
            && rect.height > 0.0
            && local_x >= rect.x
            && local_x <= rect.x + rect.width
            && local_y >= rect.y
            && local_y <= rect.y + rect.height
    })
}

/// 默认未上报命中区时的角色主体包围盒（底居中 168×172 角色舞台，避免透明头顶误拦截）。
pub fn default_hit_regions() -> Vec<MascotHitRectDto> {
    vec![MascotHitRectDto {
        x: 46.0,
        y: 102.0,
        width: 168.0,
        height: 174.0,
    }]
}

impl MascotWindowManager {
    pub fn mark_interaction_guard(&self, now: Instant) {
        self.with_inner(|guard| {
            guard.interaction_guard_until = Some(now + INTERACTION_FOCUS_GUARD);
        });
    }

    pub fn is_within_interaction_guard(&self, now: Instant) -> bool {
        self.with_inner(|guard| {
            guard
                .interaction_guard_until
                .is_some_and(|until| now < until)
        })
    }

    pub fn hit_regions_snapshot(&self) -> Vec<MascotHitRectDto> {
        self.with_inner(|guard| guard.hit_regions.clone())
    }

    /// 综合判断当前点击/失焦瞬间是否处于桌宠保护态；若光标正落在桌宠命中区，立即刷新保护窗拦截 `AppKit` 失焦竞态。
    pub fn is_protecting_popover_focus(
        &self,
        mascot_focused: bool,
        cursor_in_hit_regions: bool,
        now: Instant,
    ) -> bool {
        if mascot_focused {
            return true;
        }
        self.with_inner(|guard| {
            if cursor_in_hit_regions {
                guard.interaction_guard_until = Some(now + INTERACTION_FOCUS_GUARD);
                return true;
            }
            guard
                .interaction_guard_until
                .is_some_and(|until| now < until)
        })
    }
}

#[cfg(desktop)]
pub(super) fn start_cursor_hit_test_poller(app: &AppHandle) {
    if is_wayland_session() {
        return;
    }
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return;
    };
    let stop_flag = Arc::new(AtomicBool::new(false));
    let still_active = mgr.with_inner(|guard| {
        if !guard.active {
            return false;
        }
        MascotWindowManager::stop_poller_locked(guard);
        guard.poller_stop = Some(Arc::clone(&stop_flag));
        true
    });
    if !still_active {
        return;
    }

    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(HIT_TEST_POLL_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        while !stop_flag.load(Ordering::Relaxed) {
            interval.tick().await;
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            let Some(window) = app_handle.get_webview_window(MASCOT_WINDOW_LABEL) else {
                break;
            };
            if !window.is_visible().unwrap_or(false) {
                continue;
            }
            let Some(mgr) = app_handle.try_state::<MascotWindowManager>() else {
                break;
            };
            let (dragging, regions, prev_ignore) = mgr.with_inner(|guard| {
                (
                    guard.dragging,
                    guard.hit_regions.clone(),
                    guard.ignore_cursor_active,
                )
            });
            if dragging {
                if prev_ignore {
                    let _ = window.set_ignore_cursor_events(false);
                    mgr.with_inner(|guard| guard.ignore_cursor_active = false);
                }
                continue;
            }
            let (Ok(cursor), Ok(win_pos)) = (app_handle.cursor_position(), window.outer_position())
            else {
                continue;
            };
            let scale = window.scale_factor().unwrap_or(1.0).max(0.1);
            let local_x = (cursor.x - f64::from(win_pos.x)) / scale;
            let local_y = (cursor.y - f64::from(win_pos.y)) / scale;
            let desired_ignore = !point_in_hit_regions(local_x, local_y, &regions);
            if desired_ignore != prev_ignore {
                let _ = window.set_ignore_cursor_events(desired_ignore);
                mgr.with_inner(|guard| guard.ignore_cursor_active = desired_ignore);
            }
        }
    });
}

#[cfg(desktop)]
pub fn set_mascot_hit_regions(
    app: &AppHandle,
    regions: Vec<MascotHitRectDto>,
) -> Result<(), CommandError> {
    if regions.iter().any(|r| {
        !r.x.is_finite()
            || !r.y.is_finite()
            || !r.width.is_finite()
            || !r.height.is_finite()
            || r.width < 0.0
            || r.height < 0.0
    }) {
        return Err(CommandError::invalid_args("无效的桌宠命中矩形参数", None));
    }

    let effective = if regions.is_empty() {
        default_hit_regions()
    } else {
        regions
    };

    if let Some(mgr) = app.try_state::<MascotWindowManager>() {
        mgr.with_inner(|guard| guard.hit_regions.clone_from(&effective));
    }

    // Wayland 降级策略：根据是否存在气泡/菜单命中区在紧致与完整画布尺寸间平滑切换
    if is_wayland_session()
        && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
    {
        let needs_expanded = effective.len() > 1
            || effective
                .iter()
                .any(|r| r.y < 92.0 || r.width > 180.0 || r.height > 190.0);
        let (w, h) = if needs_expanded {
            MASCOT_WINDOW_SIZE
        } else {
            MASCOT_COMPACT_WAYLAND_SIZE
        };
        let _ = win.set_size(LogicalSize::new(w, h));
        let _ = win.set_ignore_cursor_events(false);
    }

    Ok(())
}

/// 供 `tray.rs` 在 `popover` 收到 `Focused(false)` 时查询：
/// 若 `mascot` 已获焦点、处于 450 ms 交互保护窗内，或当前光标正落在可见 `mascot` 的命中区内，严禁误关 `popover`。
#[cfg(desktop)]
pub fn is_mascot_protecting_popover_focus(app: &AppHandle) -> bool {
    let now = Instant::now();
    let mascot_win = app.get_webview_window(MASCOT_WINDOW_LABEL);
    if mascot_win
        .as_ref()
        .is_some_and(|w| w.is_focused().unwrap_or(false))
    {
        return true;
    }

    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return false;
    };
    if mgr.is_within_interaction_guard(now) {
        return true;
    }
    let cursor_in_hit = mascot_win
        .as_ref()
        .filter(|w| w.is_visible().unwrap_or(false))
        .and_then(|win| {
            let cursor = app.cursor_position().ok()?;
            let win_pos = win.outer_position().ok()?;
            let scale = win.scale_factor().unwrap_or(1.0);
            let regions = mgr.hit_regions_snapshot();
            Some(is_cursor_in_mascot_hit_regions(
                (cursor.x, cursor.y),
                (win_pos.x, win_pos.y),
                scale,
                &regions,
            ))
        })
        .unwrap_or(false);

    mgr.is_protecting_popover_focus(false, cursor_in_hit, now)
}
