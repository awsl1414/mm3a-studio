//! 桌面桌宠窗口生命周期：创建、预热、抛物线召唤/召回、拖拽结算、就绪握手与销毁。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::{
    AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use super::anchor::{
    broadcast_anchor_event, read_window_anchor, resolve_work_area_for_point_inner,
};
use super::geometry::{
    compute_home_slot_window_origin, compute_parabolic_arc_point, compute_popover_dock_pose,
    compute_spawn_landing_logical, compute_spawn_physical_origin,
};
use super::hit_test::start_cursor_hit_test_poller;
use super::{
    MASCOT_COMMAND_EVENT, MASCOT_NEAR_HOME_SLOT_EVENT, MASCOT_STATE_EVENT,
    MASCOT_TRANSITION_PHASE_EVENT, MASCOT_WINDOW_LABEL, MASCOT_WINDOW_SIZE, MascotAnchorReason,
    MascotCommandEventDto, MascotDesktopStateDto, MascotDockEdge, MascotLogicalRectDto,
    MascotNearHomeSlotEventDto, MascotSpawnAnchorDto, MascotTransitionPhaseEventDto,
    MascotWindowManager, PendingSummonPlan, SummonDispatch, WindowAnchorRectDto,
    is_wayland_session, mascot_window_transparent,
};
use crate::error::CommandError;
use crate::state::StudioState;
use crate::tray::{MAIN_WINDOW_LABEL, POPOVER_WINDOW_LABEL};

const PARABOLIC_ARC_LIFT_PX: f64 = 28.0;
const HOP_OUT_INITIAL_PAINT_DELAY: Duration = Duration::from_millis(32);
const HOP_OUT_ANIMATION_STEPS: u32 = 22;
const HOP_OUT_STEP_DURATION: Duration = Duration::from_millis(16);
const RECALL_PREP_DURATION: Duration = Duration::from_millis(100);
const RECALL_ANIMATION_STEPS: u32 = 16;
const RECALL_STEP_DURATION: Duration = Duration::from_millis(16);
const MASCOT_READY_FALLBACK_DURATION: Duration = Duration::from_millis(1_800);
const MASCOT_PREWARM_DELAY: Duration = Duration::from_millis(1_500);

fn mascot_title(locale: mm3a_core::StudioLocale) -> &'static str {
    match locale {
        mm3a_core::StudioLocale::ZhCn => "星月·米娅 — 桌面声学伙伴",
        mm3a_core::StudioLocale::EnUs => "Starlight Mia — Desktop Companion",
    }
}

pub(super) fn emit_mascot_state(app: &AppHandle, state: &MascotDesktopStateDto) {
    let _ = app.emit(MASCOT_STATE_EVENT, state);
}

fn emit_transition_phase(
    app: &AppHandle,
    phase: &'static str,
    reason: Option<&'static str>,
    reduced_motion: bool,
) {
    let _ = app.emit(
        MASCOT_TRANSITION_PHASE_EVENT,
        &MascotTransitionPhaseEventDto {
            phase,
            reason,
            reduced_motion,
        },
    );
}

pub(super) fn emit_near_home_slot(app: &AppHandle, near: bool, distance_px: f64) {
    let _ = app.emit(
        MASCOT_NEAR_HOME_SLOT_EVENT,
        &MascotNearHomeSlotEventDto { near, distance_px },
    );
}

fn is_pure_monitor_mode(app: &AppHandle) -> bool {
    app.try_state::<StudioState>()
        .is_some_and(|st| st.snapshot().is_ok_and(|s| s.preferences.pure_monitor_mode))
}

fn ensure_mascot_window(app: &AppHandle) -> Result<WebviewWindow, CommandError> {
    if let Some(existing) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
        return Ok(existing);
    }
    let locale = app
        .try_state::<StudioState>()
        .map_or_else(mm3a_core::StudioLocale::default, |st| st.locale());

    // 关键约束：绝不施加 liquid_glass，必须 transparent + shadow(false) + visible(false) 避免 (0,0) 闪现
    let window = WebviewWindowBuilder::new(
        app,
        MASCOT_WINDOW_LABEL,
        WebviewUrl::App("mascot.html".into()),
    )
    .title(mascot_title(locale))
    .inner_size(MASCOT_WINDOW_SIZE.0, MASCOT_WINDOW_SIZE.1)
    .resizable(false)
    .decorations(false)
    .transparent(mascot_window_transparent())
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .build()
    .map_err(|err| CommandError::internal(format!("创建桌面桌宠窗口失败：{err}")))?;

    let app_for_event = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Focused(true) => {
            if let Some(mgr) = app_for_event.try_state::<MascotWindowManager>() {
                mgr.mark_interaction_guard(Instant::now());
            }
        }
        WindowEvent::Destroyed => {
            if let Some(mgr) = app_for_event.try_state::<MascotWindowManager>() {
                let next = mgr.reset_for_destroy();
                emit_mascot_state(&app_for_event, &next);
            }
        }
        _ => {}
    });

    Ok(window)
}

/// 主窗就绪后的后台非阻塞隐藏预热：消除首次点击召唤时的 `WebView` 进程冷启延迟。
pub fn schedule_mascot_prewarm(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(MASCOT_PREWARM_DELAY).await;
        if is_pure_monitor_mode(&app) || app.get_webview_window(MASCOT_WINDOW_LABEL).is_some() {
            return;
        }
        let app_for_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            if !is_pure_monitor_mode(&app_for_main)
                && app_for_main
                    .get_webview_window(MASCOT_WINDOW_LABEL)
                    .is_none()
            {
                let _ = ensure_mascot_window(&app_for_main);
            }
        });
    });
}

fn spawn_hop_out_flight(
    app: &AppHandle,
    window: &WebviewWindow,
    plan: PendingSummonPlan,
    cancel: Arc<AtomicBool>,
) {
    let win_anim = window.clone();
    let app_anim = app.clone();
    tauri::async_runtime::spawn(async move {
        // 让出 2 帧窗口期，与前端双 rAF 起始态提交对齐后再移动窗口，避免首帧被跳帧吃掉。
        tokio::time::sleep(HOP_OUT_INITIAL_PAINT_DELAY).await;
        for step in 1..=HOP_OUT_ANIMATION_STEPS {
            if cancel.load(Ordering::Relaxed)
                || !app_anim
                    .try_state::<MascotWindowManager>()
                    .is_some_and(|m| m.snapshot_state().active)
            {
                return;
            }
            let t = f64::from(step) / f64::from(HOP_OUT_ANIMATION_STEPS);
            let (cur_x, cur_y) = compute_parabolic_arc_point(
                (plan.start_logical_x, plan.start_logical_y),
                (plan.target_logical_x, plan.target_logical_y),
                t,
                PARABOLIC_ARC_LIFT_PX,
            );
            let _ = win_anim.set_position(LogicalPosition::new(cur_x, cur_y));
            tokio::time::sleep(HOP_OUT_STEP_DURATION).await;
        }
        if !cancel.load(Ordering::Relaxed)
            && app_anim
                .try_state::<MascotWindowManager>()
                .is_some_and(|m| m.snapshot_state().active)
        {
            let _ = win_anim.set_position(LogicalPosition::new(
                plan.target_logical_x,
                plan.target_logical_y,
            ));
            start_cursor_hit_test_poller(&app_anim);
            emit_transition_phase(&app_anim, "landed", None, false);
        }
    });
}

/// 统一执行「显窗 -> 通知前端双 rAF 入场 -> 抛物线飞出 -> 落地启轮询」闭环。
fn begin_visible_summon_flight(
    app: &AppHandle,
    window: &WebviewWindow,
    plan: PendingSummonPlan,
    cancel: Arc<AtomicBool>,
    state: &MascotDesktopStateDto,
) {
    let init_pos = if is_wayland_session() || plan.reduced_motion {
        (plan.target_logical_x, plan.target_logical_y)
    } else {
        (plan.start_logical_x, plan.start_logical_y)
    };
    let _ = window.set_position(LogicalPosition::new(init_pos.0, init_pos.1));
    let _ = window.set_ignore_cursor_events(false);
    if let Err(err) = window.set_always_on_top(true) {
        tracing::warn!(error = %err, "设置桌面桌宠窗口置顶失败");
    }
    if let Err(err) = window.show() {
        tracing::warn!(error = %err, "显示桌面桌宠窗口失败");
    }

    emit_mascot_state(app, state);
    emit_transition_phase(app, "flying_out", None, plan.reduced_motion);
    let _ = app.emit(
        MASCOT_COMMAND_EVENT,
        &MascotCommandEventDto {
            action: "hop_out",
            target_logical_x: Some(plan.target_logical_x),
            target_logical_y: Some(plan.target_logical_y),
            reduced_motion: plan.reduced_motion,
        },
    );
    broadcast_anchor_event(app, MascotAnchorReason::Sync);

    if !is_wayland_session() && !plan.reduced_motion {
        spawn_hop_out_flight(app, window, plan, cancel);
    } else {
        start_cursor_hit_test_poller(app);
        emit_transition_phase(app, "landed", None, plan.reduced_motion);
    }
}

fn resolve_summon_start_logical(
    anchor: Option<MascotSpawnAnchorDto>,
    main_win: Option<&WebviewWindow>,
    main_anchor: WindowAnchorRectDto,
    work_area: MascotLogicalRectDto,
) -> (f64, f64) {
    if let (Some(slot), Some(mw)) = (anchor, main_win) {
        let inner_pos = mw.inner_position().unwrap_or(PhysicalPosition::new(0, 0));
        let scale = mw.scale_factor().unwrap_or(1.0).max(0.1);
        let (px, py) = compute_spawn_physical_origin(
            (inner_pos.x, inner_pos.y),
            scale,
            slot,
            MASCOT_WINDOW_SIZE,
        );
        return (f64::from(px) / scale, f64::from(py) / scale);
    }
    compute_home_slot_window_origin(main_anchor, MASCOT_WINDOW_SIZE).unwrap_or((
        work_area.x + work_area.width - 36.0,
        work_area.y + work_area.height - MASCOT_WINDOW_SIZE.1,
    ))
}

fn resolve_summon_target(
    app: &AppHandle,
    main_anchor: WindowAnchorRectDto,
    popover_anchor: WindowAnchorRectDto,
    work_area: MascotLogicalRectDto,
) -> (f64, f64, bool, Option<MascotDockEdge>) {
    let dock_enabled = app
        .try_state::<MascotWindowManager>()
        .is_some_and(|m| m.snapshot_state().dock_popover_enabled);
    if popover_anchor.visible && dock_enabled {
        let pose = compute_popover_dock_pose(popover_anchor, work_area, MASCOT_WINDOW_SIZE);
        (pose.logical_x, pose.logical_y, true, Some(pose.edge))
    } else {
        let (lx, ly) = compute_spawn_landing_logical(main_anchor, work_area, MASCOT_WINDOW_SIZE);
        (lx, ly, false, None)
    }
}

fn schedule_ready_fallback(app: &AppHandle, window: &WebviewWindow, generation: u64) {
    let win_fallback = window.clone();
    let app_fallback = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(MASCOT_READY_FALLBACK_DURATION).await;
        if let Some(manager) = app_fallback.try_state::<MascotWindowManager>()
            && let Some((plan, cancel_token, fallback_state)) =
                manager.claim_ready_fallback(generation)
        {
            begin_visible_summon_flight(
                &app_fallback,
                &win_fallback,
                plan,
                cancel_token,
                &fallback_state,
            );
        }
    });
}

/// 召唤独立透明桌面桌宠窗口，从主窗左下角槽位精确屏幕坐标抛物线跃出至桌边。
pub fn summon_desktop_mascot(
    app: &AppHandle,
    anchor: Option<MascotSpawnAnchorDto>,
) -> Result<MascotDesktopStateDto, CommandError> {
    if is_pure_monitor_mode(app) {
        destroy_mascot_window(app);
        return Ok(get_desktop_mascot_state(app));
    }

    let window = ensure_mascot_window(app)?;
    let main_win = app.get_webview_window(MAIN_WINDOW_LABEL);
    let main_anchor = read_window_anchor(main_win.as_ref());
    let popover_anchor = read_window_anchor(app.get_webview_window(POPOVER_WINDOW_LABEL).as_ref());
    let work_area = resolve_work_area_for_point_inner(
        app,
        main_anchor.logical_x + main_anchor.logical_width * 0.5,
        main_anchor.logical_y + main_anchor.logical_height * 0.5,
        true,
    );
    let reduced_motion = anchor.is_some_and(|a| a.reduced_motion);
    let start = resolve_summon_start_logical(anchor, main_win.as_ref(), main_anchor, work_area);
    let (target_x, target_y, docked_popover, dock_edge) =
        resolve_summon_target(app, main_anchor, popover_anchor, work_area);

    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return Ok(MascotDesktopStateDto::default());
    };
    mgr.mark_interaction_guard(Instant::now());

    match mgr.begin_summon_request(
        start,
        (target_x, target_y),
        docked_popover,
        dock_edge,
        reduced_motion,
    ) {
        SummonDispatch::LaunchNow {
            plan,
            cancel_token,
            state,
        } => {
            begin_visible_summon_flight(app, &window, plan, cancel_token, &state);
            Ok(state)
        }
        SummonDispatch::WaitForReady { generation, state } => {
            let park = if is_wayland_session() || reduced_motion {
                (target_x, target_y)
            } else {
                start
            };
            let _ = window.set_position(LogicalPosition::new(park.0, park.1));
            emit_mascot_state(app, &state);
            schedule_ready_fallback(app, &window, generation);
            Ok(state)
        }
    }
}

fn spawn_recall_animation(
    app: &AppHandle,
    window: &WebviewWindow,
    start: (f64, f64),
    target: (f64, f64),
    cancel: Arc<AtomicBool>,
    reason: Option<&'static str>,
) {
    let win_clone = window.clone();
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        // 100 ms 挥手蓄力 + 256 ms 抛物线飞回主窗侧栏槽位（总时长 356 ms <= 420 ms）
        tokio::time::sleep(RECALL_PREP_DURATION).await;
        for step in 1..=RECALL_ANIMATION_STEPS {
            if cancel.load(Ordering::Relaxed)
                || app_clone
                    .try_state::<MascotWindowManager>()
                    .is_some_and(|m| m.snapshot_state().active)
            {
                return;
            }
            let t = f64::from(step) / f64::from(RECALL_ANIMATION_STEPS);
            let (cur_x, cur_y) =
                compute_parabolic_arc_point(start, target, t, PARABOLIC_ARC_LIFT_PX);
            let _ = win_clone.set_position(LogicalPosition::new(cur_x, cur_y));
            tokio::time::sleep(RECALL_STEP_DURATION).await;
        }
        if !cancel.load(Ordering::Relaxed)
            && !app_clone
                .try_state::<MascotWindowManager>()
                .is_some_and(|m| m.snapshot_state().active)
        {
            let _ = win_clone.hide();
            emit_transition_phase(&app_clone, "docked_home", reason, false);
        }
    });
}

/// 召回桌宠回主窗侧栏：先挥手蓄力再沿抛物线弧线飞回槽位并优雅隐藏（总时长 <= 360 ms）。
pub fn recall_desktop_mascot(app: &AppHandle) -> MascotDesktopStateDto {
    recall_desktop_mascot_with_reason(app, None)
}

pub(super) fn recall_desktop_mascot_with_reason(
    app: &AppHandle,
    reason: Option<&'static str>,
) -> MascotDesktopStateDto {
    let _ = app.emit(
        MASCOT_COMMAND_EVENT,
        &MascotCommandEventDto {
            action: "return_home",
            target_logical_x: None,
            target_logical_y: None,
            reduced_motion: false,
        },
    );
    emit_transition_phase(app, "returning", reason, false);

    let main_anchor = read_window_anchor(app.get_webview_window(MAIN_WINDOW_LABEL).as_ref());
    let (start_pos, last_origin, was_near) =
        app.try_state::<MascotWindowManager>()
            .map_or(((None, None), None, false), |m| {
                m.with_inner(|guard| {
                    (
                        (guard.logical_x, guard.logical_y),
                        guard.last_spawn_origin,
                        guard.near_home_slot,
                    )
                })
            });
    if was_near {
        emit_near_home_slot(app, false, 0.0);
    }

    let (next_state, anim_cancel) = app.try_state::<MascotWindowManager>().map_or(
        (MascotDesktopStateDto::default(), None),
        |mgr| {
            mgr.mark_interaction_guard(Instant::now());
            let (dto, token) = mgr.begin_recall();
            (dto, Some(token))
        },
    );
    emit_mascot_state(app, &next_state);

    let Some(window) = app.get_webview_window(MASCOT_WINDOW_LABEL) else {
        emit_transition_phase(app, "docked_home", reason, true);
        return next_state;
    };
    let home_target =
        compute_home_slot_window_origin(main_anchor, MASCOT_WINDOW_SIZE).or(last_origin);
    if window.is_visible().unwrap_or(false)
        && !is_wayland_session()
        && main_anchor.visible
        && let (Some(sx), Some(sy)) = start_pos
        && let Some(target) = home_target
    {
        let cancel = anim_cancel.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
        spawn_recall_animation(app, &window, (sx, sy), target, cancel, reason);
    } else {
        let _ = window.hide();
        emit_transition_phase(app, "docked_home", reason, true);
    }
    next_state
}

/// 彻底销毁 `mascot` 窗口并终止命中轮询任务（用于 `pureMonitorMode`、主窗关闭与退出防僵尸）。
pub fn destroy_mascot_window(app: &AppHandle) {
    if let Some(mgr) = app.try_state::<MascotWindowManager>() {
        let next = mgr.reset_for_destroy();
        emit_mascot_state(app, &next);
    }
    if let Some(window) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
        let _ = window.hide();
        let _ = window.destroy();
    }
}

pub fn get_desktop_mascot_state(app: &AppHandle) -> MascotDesktopStateDto {
    app.try_state::<MascotWindowManager>()
        .map_or_else(MascotDesktopStateDto::default, |m| m.snapshot_state())
}

pub fn notify_mascot_ready(app: &AppHandle) -> MascotDesktopStateDto {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return MascotDesktopStateDto::default();
    };
    let (state, pending_flight) = mgr.mark_ready_and_take_pending();
    if let Some((plan, cancel_token)) = pending_flight {
        if let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
            begin_visible_summon_flight(app, &win, plan, cancel_token, &state);
            return state;
        }
    } else if state.active
        && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
    {
        if !win.is_visible().unwrap_or(false) {
            let _ = win.show();
        }
        emit_mascot_state(app, &state);
        broadcast_anchor_event(app, MascotAnchorReason::Sync);
        return state;
    }
    emit_mascot_state(app, &state);
    state
}

/// 同步桌面桌宠原生窗口标题语言。
pub fn sync_mascot_window_locale(app: &AppHandle, locale: mm3a_core::StudioLocale) {
    if let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
        let _ = win.set_title(mascot_title(locale));
    }
}
