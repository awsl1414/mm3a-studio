//! 窗口锚点采样、工作区缓存、悬浮窗 16 ms 节流跟随与 650 ms 挥手告别复位。

use std::time::{Duration, Instant};

#[cfg(desktop)]
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, WebviewWindow};

use super::geometry::clamp_logical_to_work_area;
#[cfg(desktop)]
use super::geometry::{
    compute_popover_dock_pose, resolve_anchor_recommended_dock, resolve_work_area_from_rects,
};
#[cfg(desktop)]
use super::lifecycle::emit_mascot_state;
#[cfg(desktop)]
use super::{
    MASCOT_ANCHOR_EVENT, MASCOT_WINDOW_LABEL, MascotAnchorEventDto, MascotAnchorReason,
    WindowAnchorRectDto, is_wayland_session,
};
use super::{
    MASCOT_WINDOW_SIZE, MascotDesktopStateDto, MascotLogicalRectDto, MascotWindowManager,
    PendingPopoverRestore, PopoverSyncPlan,
};
#[cfg(desktop)]
use crate::tray::{MAIN_WINDOW_LABEL, POPOVER_WINDOW_LABEL};

const POPOVER_FOLLOW_THROTTLE: Duration = Duration::from_millis(16);
#[cfg(desktop)]
const POPOVER_TRAILING_SYNC_DELAY: Duration = Duration::from_millis(20);
#[cfg(desktop)]
const POPOVER_HIDE_RESTORE_DELAY: Duration = Duration::from_millis(650);
#[cfg(desktop)]
const WORK_AREA_CACHE_TTL: Duration = Duration::from_secs(2);

impl MascotWindowManager {
    /// 规划 `popover` 几何变化同步：超过 16 ms 立即直写，节流窗内合并调度单次 20 ms 尾沿补齐，杜绝拖拽末帧丢失。
    pub fn plan_popover_geometry_sync(&self, now: Instant) -> PopoverSyncPlan {
        self.with_inner(|guard| {
            if !guard.active || !guard.docked_to_popover || guard.dragging {
                return PopoverSyncPlan::Ignore;
            }
            let throttled = guard
                .last_popover_sync_at
                .is_some_and(|prev| now.saturating_duration_since(prev) < POPOVER_FOLLOW_THROTTLE);
            if !throttled {
                guard.last_popover_sync_at = Some(now);
                guard.popover_sync_gen = guard.popover_sync_gen.saturating_add(1);
                guard.popover_trailing_sync_pending = false;
                return PopoverSyncPlan::SyncNow;
            }
            guard.popover_sync_gen = guard.popover_sync_gen.saturating_add(1);
            if guard.popover_trailing_sync_pending {
                PopoverSyncPlan::Ignore
            } else {
                guard.popover_trailing_sync_pending = true;
                PopoverSyncPlan::ScheduleTrailing {
                    generation: guard.popover_sync_gen,
                }
            }
        })
    }

    /// 认领已排队的尾沿同步任务；若已被更新的前沿同步、拖拽或隐藏取消则返回 `false`。
    pub fn claim_trailing_popover_sync(&self, now: Instant) -> bool {
        self.with_inner(|guard| {
            if !guard.popover_trailing_sync_pending
                || !guard.active
                || !guard.docked_to_popover
                || guard.dragging
            {
                guard.popover_trailing_sync_pending = false;
                return false;
            }
            guard.popover_trailing_sync_pending = false;
            guard.last_popover_sync_at = Some(now);
            true
        })
    }

    /// 在 `popover` 隐藏时生成带代际号的 650 ms 复位计划（期间保留当前物理坐标，避免挥手期拖拽瞬移）。
    pub fn plan_popover_hidden_restore(
        &self,
    ) -> (Option<PendingPopoverRestore>, MascotDesktopStateDto) {
        self.with_inner(|guard| {
            let was_docked = guard.docked_to_popover;
            guard.docked_to_popover = false;
            guard.dock_edge = None;
            guard.popover_trailing_sync_pending = false;
            guard.restore_gen = guard.restore_gen.saturating_add(1);
            let restore = was_docked
                .then_some(guard.pre_dock_pos)
                .flatten()
                .map(|(x, y)| PendingPopoverRestore {
                    logical_x: x,
                    logical_y: y,
                    generation: guard.restore_gen,
                });
            (restore, Self::dto_from_locked(guard))
        })
    }

    /// 650 ms 挥手告别到期后校验代际号，仅当期间未被抓取、移动、重开悬浮窗或召回时放行复位并更新坐标。
    pub fn claim_popover_hidden_restore(
        &self,
        plan: PendingPopoverRestore,
    ) -> Option<MascotDesktopStateDto> {
        self.with_inner(|guard| {
            if guard.restore_gen != plan.generation
                || !guard.active
                || guard.docked_to_popover
                || guard.dragging
            {
                return None;
            }
            guard.logical_x = Some(plan.logical_x);
            guard.logical_y = Some(plan.logical_y);
            Some(Self::dto_from_locked(guard))
        })
    }

    #[cfg(test)]
    pub fn cancel_pending_restore(&self) {
        self.with_inner(|guard| {
            guard.restore_gen = guard.restore_gen.saturating_add(1);
        });
    }

    /// 休眠唤醒或外接显示器断开后将已激活桌宠坐标重钳位至最新工作区安全边界，防止桌宠滞留屏幕外。
    pub fn reclamp_to_work_area(
        &self,
        work_area: MascotLogicalRectDto,
    ) -> Option<MascotDesktopStateDto> {
        self.with_inner(|guard| {
            guard.work_area_cache = None;
            let mut changed = false;
            if let Some((px, py)) = guard.pre_dock_pos {
                let (cx, cy) = clamp_logical_to_work_area(
                    px,
                    py,
                    MASCOT_WINDOW_SIZE.0,
                    MASCOT_WINDOW_SIZE.1,
                    work_area,
                );
                if (cx - px).abs() > f64::EPSILON || (cy - py).abs() > f64::EPSILON {
                    guard.pre_dock_pos = Some((cx, cy));
                }
            }
            if !guard.active || guard.dragging {
                return None;
            }
            if let (Some(x), Some(y)) = (guard.logical_x, guard.logical_y) {
                let (cx, cy) = clamp_logical_to_work_area(
                    x,
                    y,
                    MASCOT_WINDOW_SIZE.0,
                    MASCOT_WINDOW_SIZE.1,
                    work_area,
                );
                if (cx - x).abs() > f64::EPSILON || (cy - y).abs() > f64::EPSILON {
                    guard.logical_x = Some(cx);
                    guard.logical_y = Some(cy);
                    changed = true;
                }
            }
            changed.then(|| Self::dto_from_locked(guard))
        })
    }

    /// 系统唤醒后强制刷新显示器工作区缓存、重钳位桌宠坐标并向三窗广播最新锚点。
    #[cfg(desktop)]
    pub fn reclamp_after_wake(app: &AppHandle) {
        let Some(mgr) = app.try_state::<MascotWindowManager>() else {
            return;
        };
        let state_before = mgr.snapshot_state();
        let (target_x, target_y) = (
            state_before.logical_x.unwrap_or(0.0),
            state_before.logical_y.unwrap_or(0.0),
        );
        let work_area = resolve_work_area_for_point_inner(app, target_x, target_y, true);
        if let Some(clamped) = mgr.reclamp_to_work_area(work_area) {
            if !is_wayland_session()
                && let (Some(cx), Some(cy)) = (clamped.logical_x, clamped.logical_y)
                && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
            {
                let _ = win.set_position(LogicalPosition::new(cx, cy));
            }
            emit_mascot_state(app, &clamped);
        }
        broadcast_anchor_event(app, MascotAnchorReason::Sync);
    }
}

#[cfg(desktop)]
pub(super) fn read_window_anchor(window: Option<&WebviewWindow>) -> WindowAnchorRectDto {
    let Some(win) = window else {
        return WindowAnchorRectDto::default();
    };
    let visible = win.is_visible().unwrap_or(false);
    let scale = win.scale_factor().unwrap_or(1.0).max(0.1);
    let pos = win.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
    let size = win.outer_size().unwrap_or(tauri::PhysicalSize::new(0, 0));
    WindowAnchorRectDto {
        visible,
        logical_x: f64::from(pos.x) / scale,
        logical_y: f64::from(pos.y) / scale,
        logical_width: f64::from(size.width) / scale,
        logical_height: f64::from(size.height) / scale,
        scale_factor: scale,
    }
}

#[cfg(desktop)]
pub(super) fn resolve_work_area_for_point(
    app: &AppHandle,
    target_x: f64,
    target_y: f64,
) -> MascotLogicalRectDto {
    resolve_work_area_for_point_inner(app, target_x, target_y, false)
}

#[cfg(desktop)]
pub(super) fn resolve_work_area_for_point_inner(
    app: &AppHandle,
    target_x: f64,
    target_y: f64,
    force_refresh: bool,
) -> MascotLogicalRectDto {
    let now = Instant::now();
    if !force_refresh
        && let Some(mgr) = app.try_state::<MascotWindowManager>()
        && let Some(hit) = mgr.with_inner(|guard| {
            guard
                .work_area_cache
                .as_ref()
                .filter(|(cached_at, _)| {
                    now.saturating_duration_since(*cached_at) < WORK_AREA_CACHE_TTL
                })
                .map(|(_, rects)| resolve_work_area_from_rects(rects, target_x, target_y))
        })
    {
        return hit;
    }

    let rects: Vec<MascotLogicalRectDto> = app.available_monitors().map_or_default(|monitors| {
        monitors
            .into_iter()
            .map(|monitor| {
                let scale = monitor.scale_factor().max(0.1);
                let area = monitor.work_area();
                MascotLogicalRectDto {
                    x: f64::from(area.position.x) / scale,
                    y: f64::from(area.position.y) / scale,
                    width: f64::from(area.size.width) / scale,
                    height: f64::from(area.size.height) / scale,
                }
            })
            .collect()
    });

    if let Some(mgr) = app.try_state::<MascotWindowManager>() {
        mgr.with_inner(|guard| guard.work_area_cache = Some((now, rects.clone())));
    }

    resolve_work_area_from_rects(&rects, target_x, target_y)
}

#[cfg(desktop)]
pub(super) fn broadcast_anchor_event(app: &AppHandle, reason: MascotAnchorReason) {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return;
    };
    let popover = read_window_anchor(app.get_webview_window(POPOVER_WINDOW_LABEL).as_ref());
    let main = read_window_anchor(app.get_webview_window(MAIN_WINDOW_LABEL).as_ref());
    let ref_anchor = if popover.visible {
        Some(popover)
    } else {
        main.visible.then_some(main)
    };
    let (ref_x, ref_y) = ref_anchor.map_or((0.0, 0.0), |a| {
        (
            a.logical_x + a.logical_width * 0.5,
            a.logical_y + a.logical_height * 0.5,
        )
    });
    let work_area = resolve_work_area_for_point(app, ref_x, ref_y);

    let (seq, recommended_dock) = mgr.with_inner(|guard| {
        guard.anchor_seq = guard.anchor_seq.saturating_add(1);
        let dock = resolve_anchor_recommended_dock(
            popover,
            work_area,
            guard.dock_popover_enabled,
            guard.docked_to_popover,
        );
        (guard.anchor_seq, dock)
    });

    let _ = app.emit(
        MASCOT_ANCHOR_EVENT,
        &MascotAnchorEventDto {
            seq,
            reason,
            popover,
            main,
            work_area,
            recommended_dock,
        },
    );
}

#[cfg(desktop)]
fn raise_mascot_above_popover(win: &WebviewWindow) {
    // 两个 always_on_top 窗口同处 macOS layer=5 时，后聚焦的 popover 会压住桌宠指尖；
    // 通过重申 always_on_top 仅提升 z-order 而不抢夺焦点，让米娅手指自然搭在玻璃边框之上。
    if let Err(err) = win.set_always_on_top(false) {
        tracing::warn!(error = %err, "重申桌宠置顶前解除置顶失败");
    }
    if let Err(err) = win.set_always_on_top(true) {
        tracing::warn!(error = %err, "重申桌宠置顶提升 z-order 失败");
    }
}

/// 供 `tray.rs` 在 `popover` 获得焦点时调用：若米娅正停靠在副板边沿，保持其位于副板之上不截断指尖。
#[cfg(desktop)]
pub fn on_popover_focused(app: &AppHandle) {
    if is_wayland_session() {
        return;
    }
    let is_docked = app.try_state::<MascotWindowManager>().is_some_and(|mgr| {
        let s = mgr.snapshot_state();
        s.active && s.docked_to_popover
    });
    if is_docked && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
        raise_mascot_above_popover(&win);
    }
}

/// 供 `tray.rs` 在 `popover` 显隐变化时调用：自动吸附停靠或挥手滑回原桌面坐标。
#[cfg(desktop)]
pub fn on_popover_visibility_changed(app: &AppHandle, visible: bool) {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return;
    };
    if !mgr.snapshot_state().active {
        return;
    }

    if visible {
        let popover_anchor =
            read_window_anchor(app.get_webview_window(POPOVER_WINDOW_LABEL).as_ref());
        let work_area = resolve_work_area_for_point(
            app,
            popover_anchor.logical_x + popover_anchor.logical_width * 0.5,
            popover_anchor.logical_y + popover_anchor.logical_height * 0.5,
        );
        let mut target_pose: Option<(f64, f64)> = None;
        let state = mgr.mutate_and_snapshot(|guard| {
            guard.restore_gen = guard.restore_gen.saturating_add(1);
            guard.popover_trailing_sync_pending = false;
            if guard.dock_popover_enabled && !guard.dragging {
                if !guard.docked_to_popover
                    && let (Some(px), Some(py)) = (guard.logical_x, guard.logical_y)
                {
                    guard.pre_dock_pos = Some((px, py));
                }
                let pose = compute_popover_dock_pose(popover_anchor, work_area, MASCOT_WINDOW_SIZE);
                guard.docked_to_popover = true;
                guard.dock_edge = Some(pose.edge);
                guard.logical_x = Some(pose.logical_x);
                guard.logical_y = Some(pose.logical_y);
                target_pose = Some((pose.logical_x, pose.logical_y));
            }
        });
        // 必须在释放 `mgr.inner` 互斥锁后再调用 OS 窗口定位/置顶 API，避免跨线程 AB-BA 死锁与主线程回调重入自死锁。
        if let Some((lx, ly)) = target_pose
            && !is_wayland_session()
            && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
        {
            let _ = win.set_position(LogicalPosition::new(lx, ly));
            raise_mascot_above_popover(&win);
        }
        emit_mascot_state(app, &state);
        broadcast_anchor_event(app, MascotAnchorReason::PopoverShown);
        return;
    }

    let (restore_plan, state) = mgr.plan_popover_hidden_restore();
    emit_mascot_state(app, &state);
    broadcast_anchor_event(app, MascotAnchorReason::PopoverHidden);

    // 播放 650 ms 挥手告别后柔和回到原桌面坐标；期间若被抓取、移动或重开悬浮窗则由代际号自动取消
    if let Some(plan) = restore_plan
        && !is_wayland_session()
        && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
    {
        let app_clone = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(POPOVER_HIDE_RESTORE_DELAY).await;
            if let Some(manager) = app_clone.try_state::<MascotWindowManager>()
                && let Some(restored_state) = manager.claim_popover_hidden_restore(plan)
            {
                let _ = win.set_position(LogicalPosition::new(plan.logical_x, plan.logical_y));
                emit_mascot_state(&app_clone, &restored_state);
            }
        });
    }
}

#[cfg(desktop)]
fn sync_mascot_to_popover_now(app: &AppHandle) {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return;
    };
    let popover_anchor = read_window_anchor(app.get_webview_window(POPOVER_WINDOW_LABEL).as_ref());
    if !popover_anchor.visible {
        return;
    }
    let work_area = resolve_work_area_for_point(
        app,
        popover_anchor.logical_x + popover_anchor.logical_width * 0.5,
        popover_anchor.logical_y + popover_anchor.logical_height * 0.5,
    );
    let pose = compute_popover_dock_pose(popover_anchor, work_area, MASCOT_WINDOW_SIZE);

    if !is_wayland_session()
        && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
    {
        let _ = win.set_position(LogicalPosition::new(pose.logical_x, pose.logical_y));
        raise_mascot_above_popover(&win);
    }

    let Some(updated_state) = mgr.with_inner(|guard| {
        if !guard.active || !guard.docked_to_popover || guard.dragging {
            return None;
        }
        guard.dock_edge = Some(pose.edge);
        guard.logical_x = Some(pose.logical_x);
        guard.logical_y = Some(pose.logical_y);
        Some(MascotWindowManager::dto_from_locked(guard))
    }) else {
        return;
    };

    emit_mascot_state(app, &updated_state);
    broadcast_anchor_event(app, MascotAnchorReason::PopoverMoved);
}

/// 供 `tray.rs` 在 `popover` 的 `Moved` / `Resized` 事件内直调：
/// 16 ms 前沿节流直写 + 20 ms 合并尾沿补齐，确保拖拽停止末帧零错位并同步最新坐标。
#[cfg(desktop)]
pub fn on_popover_geometry_changed(app: &AppHandle) {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return;
    };
    match mgr.plan_popover_geometry_sync(Instant::now()) {
        PopoverSyncPlan::Ignore => {}
        PopoverSyncPlan::SyncNow => sync_mascot_to_popover_now(app),
        PopoverSyncPlan::ScheduleTrailing { .. } => {
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(POPOVER_TRAILING_SYNC_DELAY).await;
                if let Some(manager) = app_clone.try_state::<MascotWindowManager>()
                    && manager.claim_trailing_popover_sync(Instant::now())
                {
                    sync_mascot_to_popover_now(&app_clone);
                }
            });
        }
    }
}
