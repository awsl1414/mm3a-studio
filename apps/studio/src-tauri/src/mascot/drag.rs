//! 桌面桌宠窗口拖拽移动、72 px 磁吸停靠与底边落坐结算。

use std::time::Instant;

use tauri::{AppHandle, LogicalPosition, Manager};

use super::anchor::{
    broadcast_anchor_event, on_popover_visibility_changed, read_window_anchor,
    resolve_work_area_for_point,
};
use super::geometry::{
    HOME_SLOT_MAGNET_DISTANCE_PX, POPOVER_MAGNET_DISTANCE_PX, clamp_logical_to_work_area,
    compute_popover_dock_pose, home_slot_distance_px, is_within_home_slot_magnet,
    is_within_popover_magnet,
};
use super::lifecycle::{emit_mascot_state, emit_near_home_slot, recall_desktop_mascot_with_reason};
use super::{
    INTERACTION_FOCUS_GUARD, MASCOT_WINDOW_LABEL, MASCOT_WINDOW_SIZE, MascotAnchorReason,
    MascotDesktopStateDto, MascotLogicalRectDto, MascotWindowManager, is_wayland_session,
};
use crate::error::CommandError;
use crate::tray::{MAIN_WINDOW_LABEL, POPOVER_WINDOW_LABEL};

pub fn move_desktop_mascot(
    app: &AppHandle,
    logical_x: f64,
    logical_y: f64,
) -> Result<(), CommandError> {
    if !logical_x.is_finite() || !logical_y.is_finite() {
        return Err(CommandError::invalid_args("无效的桌宠逻辑坐标", None));
    }
    let work_area = resolve_work_area_for_point(
        app,
        logical_x + MASCOT_WINDOW_SIZE.0 * 0.5,
        logical_y + MASCOT_WINDOW_SIZE.1 * 0.5,
    );
    let (clamped_x, clamped_y) = clamp_logical_to_work_area(
        logical_x,
        logical_y,
        MASCOT_WINDOW_SIZE.0,
        MASCOT_WINDOW_SIZE.1,
        work_area,
    );
    if !is_wayland_session()
        && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
    {
        let _ = win.set_position(LogicalPosition::new(clamped_x, clamped_y));
    }
    let dragging_now = app.try_state::<MascotWindowManager>().is_some_and(|mgr| {
        mgr.with_inner(|guard| {
            guard.restore_gen = guard.restore_gen.saturating_add(1);
            guard.logical_x = Some(clamped_x);
            guard.logical_y = Some(clamped_y);
            if !guard.docked_to_popover {
                guard.pre_dock_pos = Some((clamped_x, clamped_y));
            }
            if guard.dragging {
                guard.interaction_guard_until = Some(Instant::now() + INTERACTION_FOCUS_GUARD);
            }
            guard.dragging
        })
    });

    if dragging_now {
        let main_anchor = read_window_anchor(app.get_webview_window(MAIN_WINDOW_LABEL).as_ref());
        let mascot_rect = MascotLogicalRectDto {
            x: clamped_x,
            y: clamped_y,
            width: MASCOT_WINDOW_SIZE.0,
            height: MASCOT_WINDOW_SIZE.1,
        };
        let dist = home_slot_distance_px(mascot_rect, main_anchor).unwrap_or(f64::INFINITY);
        let near_now = dist.is_finite() && dist <= HOME_SLOT_MAGNET_DISTANCE_PX;
        let changed = app.try_state::<MascotWindowManager>().is_some_and(|mgr| {
            mgr.with_inner(|guard| {
                let diff = guard.near_home_slot != near_now;
                guard.near_home_slot = near_now;
                diff
            })
        });
        if changed {
            emit_near_home_slot(app, near_now, if dist.is_finite() { dist } else { 9999.0 });
        }
    }
    Ok(())
}

fn begin_mascot_drag(app: &AppHandle, mgr: &MascotWindowManager) -> MascotDesktopStateDto {
    let state = mgr.mutate_and_snapshot(|guard| {
        guard.dragging = true;
        guard.docked_to_popover = false;
        guard.dock_edge = None;
        guard.popover_trailing_sync_pending = false;
        guard.restore_gen = guard.restore_gen.saturating_add(1);
    });
    if let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
        let _ = win.set_ignore_cursor_events(false);
    }
    emit_mascot_state(app, &state);
    state
}

fn settle_mascot_drag(
    app: &AppHandle,
    mgr: &MascotWindowManager,
    drop_logical_x: Option<f64>,
    drop_logical_y: Option<f64>,
) -> MascotDesktopStateDto {
    let mascot_anchor = read_window_anchor(app.get_webview_window(MASCOT_WINDOW_LABEL).as_ref());
    let cur_x = drop_logical_x
        .filter(|v| v.is_finite())
        .unwrap_or(mascot_anchor.logical_x);
    let cur_y = drop_logical_y
        .filter(|v| v.is_finite())
        .unwrap_or(mascot_anchor.logical_y);
    let work_area = resolve_work_area_for_point(
        app,
        cur_x + MASCOT_WINDOW_SIZE.0 * 0.5,
        cur_y + MASCOT_WINDOW_SIZE.1 * 0.5,
    );
    let main_anchor = read_window_anchor(app.get_webview_window(MAIN_WINDOW_LABEL).as_ref());
    let popover_anchor = read_window_anchor(app.get_webview_window(POPOVER_WINDOW_LABEL).as_ref());
    let dock_enabled = mgr.snapshot_state().dock_popover_enabled;
    let mascot_rect = MascotLogicalRectDto {
        x: cur_x,
        y: cur_y,
        width: MASCOT_WINDOW_SIZE.0,
        height: MASCOT_WINDOW_SIZE.1,
    };

    let was_near_home = mgr.with_inner(|guard| {
        let prev = guard.near_home_slot;
        guard.near_home_slot = false;
        guard.logical_x = Some(cur_x);
        guard.logical_y = Some(cur_y);
        prev
    });
    if was_near_home {
        emit_near_home_slot(app, false, 0.0);
    }
    if is_within_home_slot_magnet(mascot_rect, main_anchor, HOME_SLOT_MAGNET_DISTANCE_PX) {
        return recall_desktop_mascot_with_reason(app, Some("drag_home"));
    }

    let (final_x, final_y, docked, edge) = if dock_enabled
        && is_within_popover_magnet(mascot_rect, popover_anchor, POPOVER_MAGNET_DISTANCE_PX)
    {
        let pose = compute_popover_dock_pose(popover_anchor, work_area, MASCOT_WINDOW_SIZE);
        (pose.logical_x, pose.logical_y, true, Some(pose.edge))
    } else {
        let bottom_y = work_area.y + work_area.height - MASCOT_WINDOW_SIZE.1;
        let snapped_y = if (bottom_y - cur_y).abs() <= 96.0 {
            bottom_y
        } else {
            cur_y
        };
        let (cx, cy) = clamp_logical_to_work_area(
            cur_x,
            snapped_y,
            MASCOT_WINDOW_SIZE.0,
            MASCOT_WINDOW_SIZE.1,
            work_area,
        );
        (cx, cy, false, None)
    };
    if !is_wayland_session()
        && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
    {
        let _ = win.set_position(LogicalPosition::new(final_x, final_y));
    }

    let state = mgr.mutate_and_snapshot(|guard| {
        guard.dragging = false;
        guard.docked_to_popover = docked;
        guard.dock_edge = edge;
        guard.logical_x = Some(final_x);
        guard.logical_y = Some(final_y);
        if !docked {
            guard.pre_dock_pos = Some((final_x, final_y));
        }
    });
    emit_mascot_state(app, &state);
    broadcast_anchor_event(app, MascotAnchorReason::DragSettled);
    state
}

/// 同步拖拽状态并在松手时执行 72 px 悬浮窗磁吸与屏幕底边落坐结算。
pub fn set_mascot_drag_state(
    app: &AppHandle,
    dragging: bool,
    drop_logical_x: Option<f64>,
    drop_logical_y: Option<f64>,
) -> MascotDesktopStateDto {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return MascotDesktopStateDto::default();
    };
    mgr.mark_interaction_guard(Instant::now());
    if dragging {
        begin_mascot_drag(app, &mgr)
    } else {
        settle_mascot_drag(app, &mgr, drop_logical_x, drop_logical_y)
    }
}

pub fn set_mascot_dock_preference(app: &AppHandle, dock_popover: bool) -> MascotDesktopStateDto {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return MascotDesktopStateDto::default();
    };
    mgr.mark_interaction_guard(Instant::now());
    let state = mgr.mutate_and_snapshot(|guard| {
        guard.dock_popover_enabled = dock_popover;
        if !dock_popover {
            guard.docked_to_popover = false;
            guard.dock_edge = None;
            guard.popover_trailing_sync_pending = false;
        }
    });
    emit_mascot_state(app, &state);
    if dock_popover {
        on_popover_visibility_changed(
            app,
            app.get_webview_window(POPOVER_WINDOW_LABEL)
                .is_some_and(|w| w.is_visible().unwrap_or(false)),
        );
    } else {
        broadcast_anchor_event(app, MascotAnchorReason::Sync);
    }
    state
}
