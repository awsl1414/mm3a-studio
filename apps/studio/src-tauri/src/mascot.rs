//! 桌面端第 3 独立透明桌宠窗口（`mascot`）生命周期、零 `unsafe` 透明区穿透与托盘悬浮窗停靠联动。
//!
//! 关键不变量：
//! 1. 严禁对 `mascot` 窗口施加 macOS `liquid_glass`（`NSGlassEffectView`），保持纯 Alpha 透明且 `shadow(false)`；
//! 2. 全模块零 `unsafe`、零 `unwrap()`/`expect()`；透明区穿透依赖前端上报 `HitRect` + 30 Hz 光标命中边缘翻转；
//! 3. `pureMonitorMode == true`、主窗 `AllowClose`、托盘 `ExitApp` 与应用退出时均显式销毁 `mascot` 窗口并停任务，杜绝僵尸进程；
//! 4. `popover` 移动时在 Rust 侧以 16 ms 节流直写 `mascot` 坐标，零 JS 往返延迟；点击 `mascot` 时保护 `popover` 不被失焦误关。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
#[cfg(desktop)]
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

#[cfg(desktop)]
use crate::error::CommandError;
#[cfg(desktop)]
use crate::state::StudioState;
#[cfg(desktop)]
use crate::tray::{MAIN_WINDOW_LABEL, POPOVER_WINDOW_LABEL, is_wayland_session, tray_strings};

#[cfg(not(desktop))]
fn is_wayland_session() -> bool {
    false
}

pub const MASCOT_WINDOW_LABEL: &str = "mascot";
pub const MASCOT_WINDOW_SIZE: (f64, f64) = (260.0, 280.0);
pub const MASCOT_COMPACT_WAYLAND_SIZE: (f64, f64) = (176.0, 196.0);

pub const MASCOT_ANCHOR_EVENT: &str = "mm3a://mascot-anchor";
pub const MASCOT_COMMAND_EVENT: &str = "mm3a://mascot-command";
pub const MASCOT_STATE_EVENT: &str = "mm3a://mascot-state";
pub const MASCOT_TRANSITION_PHASE_EVENT: &str = "mascot://transition-phase";
pub const MASCOT_NEAR_HOME_SLOT_EVENT: &str = "mascot://near-home-slot";

pub const POPOVER_MAGNET_DISTANCE_PX: f64 = 72.0;
pub const HOME_SLOT_MAGNET_DISTANCE_PX: f64 = 110.0;
const TOP_PEEK_MIN_CLEARANCE_PX: f64 = 112.0;
const SIDE_PEEK_MIN_CLEARANCE_PX: f64 = 130.0;
const MAIN_SIDEBAR_SLOT_CENTER_OFFSET_X: f64 = 124.0;
const MAIN_SIDEBAR_SLOT_CENTER_OFFSET_BOTTOM: f64 = 82.0;
const PARABOLIC_ARC_LIFT_PX: f64 = 28.0;
const HIT_TEST_POLL_INTERVAL: Duration = Duration::from_millis(33);
const POPOVER_FOLLOW_THROTTLE: Duration = Duration::from_millis(16);
const INTERACTION_FOCUS_GUARD: Duration = Duration::from_millis(250);
const HOP_OUT_ANIMATION_STEPS: u32 = 22;
const HOP_OUT_STEP_DURATION: Duration = Duration::from_millis(16);
const RECALL_PREP_DURATION: Duration = Duration::from_millis(100);
const RECALL_ANIMATION_STEPS: u32 = 16;
const RECALL_STEP_DURATION: Duration = Duration::from_millis(16);

/// macOS/Windows/Linux X11 透明桌宠窗口开关；Wayland 下保留紧致无框模式以规避无合成器黑底。
pub const fn mascot_window_transparent() -> bool {
    !cfg!(target_os = "linux")
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotLogicalRectDto {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotSpawnAnchorDto {
    pub slot_x: f64,
    pub slot_y: f64,
    pub slot_width: f64,
    pub slot_height: f64,
    #[serde(default)]
    pub reduced_motion: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotHitRectDto {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::enum_variant_names)]
pub enum MascotDockEdge {
    TopPeek,
    LeftPeek,
    RightPeek,
    BottomPeek,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowAnchorRectDto {
    pub visible: bool,
    pub logical_x: f64,
    pub logical_y: f64,
    pub logical_width: f64,
    pub logical_height: f64,
    pub scale_factor: f64,
}

impl Default for WindowAnchorRectDto {
    fn default() -> Self {
        Self {
            visible: false,
            logical_x: 0.0,
            logical_y: 0.0,
            logical_width: 0.0,
            logical_height: 0.0,
            scale_factor: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopoverDockPoseDto {
    pub edge: MascotDockEdge,
    pub logical_x: f64,
    pub logical_y: f64,
    pub facing: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MascotAnchorReason {
    PopoverShown,
    PopoverMoved,
    PopoverHidden,
    MainShown,
    MainHidden,
    MainMoved,
    DragSettled,
    Sync,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotAnchorEventDto {
    pub seq: u64,
    pub reason: MascotAnchorReason,
    pub popover: WindowAnchorRectDto,
    pub main: WindowAnchorRectDto,
    pub work_area: MascotLogicalRectDto,
    pub recommended_dock: Option<PopoverDockPoseDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotCommandEventDto {
    pub action: &'static str,
    pub target_logical_x: Option<f64>,
    pub target_logical_y: Option<f64>,
    pub reduced_motion: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotTransitionPhaseEventDto {
    pub phase: &'static str,
    pub reason: Option<&'static str>,
    pub reduced_motion: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotNearHomeSlotEventDto {
    pub near: bool,
    pub distance_px: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotDesktopStateDto {
    pub supported: bool,
    pub active: bool,
    pub ready: bool,
    pub docked_to_popover: bool,
    pub dock_edge: Option<MascotDockEdge>,
    pub dock_popover_enabled: bool,
    pub is_wayland: bool,
    pub logical_x: Option<f64>,
    pub logical_y: Option<f64>,
}

impl Default for MascotDesktopStateDto {
    fn default() -> Self {
        Self {
            supported: true,
            active: false,
            ready: false,
            docked_to_popover: false,
            dock_edge: None,
            dock_popover_enabled: true,
            is_wayland: is_wayland_session(),
            logical_x: None,
            logical_y: None,
        }
    }
}

/// 将坐标安全钳位在目标显示器工作区内（完整支持负坐标副屏）。
pub fn clamp_logical_to_work_area(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    work_area: MascotLogicalRectDto,
) -> (f64, f64) {
    let min_x = work_area.x;
    let max_x = (work_area.x + work_area.width - width).max(min_x);
    let min_y = work_area.y;
    let max_y = (work_area.y + work_area.height - height).max(min_y);
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

/// 由主窗口客户区物理原点、HiDPI 缩放因子与槽位逻辑矩形换算桌宠初始物理屏幕坐标（支持 2× Retina 与负坐标副屏）。
#[allow(clippy::cast_possible_truncation)]
pub fn compute_spawn_physical_origin(
    main_inner_pos: (i32, i32),
    scale_factor: f64,
    slot_anchor: MascotSpawnAnchorDto,
    mascot_size: (f64, f64),
) -> (i32, i32) {
    let safe_scale = if scale_factor.is_finite() && scale_factor > 0.1 {
        scale_factor
    } else {
        1.0
    };
    let slot_center_x = slot_anchor.slot_x + slot_anchor.slot_width * 0.5;
    let slot_bottom_y = slot_anchor.slot_y + slot_anchor.slot_height;
    let offset_left = slot_center_x - mascot_size.0 * 0.5;
    let offset_top = slot_bottom_y - mascot_size.1;
    let phys_x = main_inner_pos.0 + (offset_left * safe_scale).round() as i32;
    let phys_y = main_inner_pos.1 + (offset_top * safe_scale).round() as i32;
    (phys_x, phys_y)
}

/// 计算「走出程序」抛物线跃出后的桌面落点：优先停靠在主窗左下外侧或屏幕底边工作区安全位。
pub fn compute_spawn_landing_logical(
    main_rect: WindowAnchorRectDto,
    work_area: MascotLogicalRectDto,
    mascot_size: (f64, f64),
) -> (f64, f64) {
    let preferred_x = if main_rect.visible {
        let left_candidate = main_rect.logical_x - mascot_size.0 + 38.0;
        if left_candidate >= work_area.x {
            left_candidate
        } else {
            main_rect.logical_x + main_rect.logical_width - 42.0
        }
    } else {
        work_area.x + work_area.width - mascot_size.0 - 24.0
    };
    let preferred_y = work_area.y + work_area.height - mascot_size.1;
    clamp_logical_to_work_area(
        preferred_x,
        preferred_y,
        mascot_size.0,
        mascot_size.1,
        work_area,
    )
}

/// 多边自适应托盘悬浮窗停靠求解器（纯逻辑，支持 macOS 菜单栏贴顶与 Windows 底部任务栏场景）。
pub fn compute_popover_dock_pose(
    popover: WindowAnchorRectDto,
    work_area: MascotLogicalRectDto,
    mascot_size: (f64, f64),
) -> PopoverDockPoseDto {
    let top_clearance = popover.logical_y - work_area.y;
    let left_clearance = popover.logical_x - work_area.x;
    let work_right = work_area.x + work_area.width;
    let popover_right = popover.logical_x + popover.logical_width;
    let right_clearance = work_right - popover_right;

    if top_clearance >= TOP_PEEK_MIN_CLEARANCE_PX {
        // 策略 1：顶边趴窗探头（双手精准搭在悬浮窗顶边沿）
        let raw_x = popover.logical_x + popover.logical_width - 216.0;
        let raw_y = popover.logical_y - mascot_size.1 + 78.0;
        let (x, y) =
            clamp_logical_to_work_area(raw_x, raw_y, mascot_size.0, mascot_size.1, work_area);
        return PopoverDockPoseDto {
            edge: MascotDockEdge::TopPeek,
            logical_x: x,
            logical_y: y,
            facing: "right",
        };
    }

    if left_clearance >= SIDE_PEEK_MIN_CLEARANCE_PX {
        // 策略 2：左侧边扶窗探头（典型 macOS 右上角菜单栏贴顶场景）
        let raw_x = popover.logical_x - mascot_size.0 + 96.0;
        let raw_y = popover.logical_y + 18.0;
        let (x, y) =
            clamp_logical_to_work_area(raw_x, raw_y, mascot_size.0, mascot_size.1, work_area);
        return PopoverDockPoseDto {
            edge: MascotDockEdge::LeftPeek,
            logical_x: x,
            logical_y: y,
            facing: "right",
        };
    }

    if right_clearance >= SIDE_PEEK_MIN_CLEARANCE_PX {
        // 策略 3：右侧边扶窗探头（面向左探出半身）
        let raw_x = popover_right - 96.0;
        let raw_y = popover.logical_y + 18.0;
        let (x, y) =
            clamp_logical_to_work_area(raw_x, raw_y, mascot_size.0, mascot_size.1, work_area);
        return PopoverDockPoseDto {
            edge: MascotDockEdge::RightPeek,
            logical_x: x,
            logical_y: y,
            facing: "left",
        };
    }

    // 策略 4：窄屏或极端边缘兜底，贴近悬浮窗底部右侧并严格钳位
    let raw_x = popover_right - mascot_size.0 + 18.0;
    let raw_y = popover.logical_y + popover.logical_height - 96.0;
    let (x, y) = clamp_logical_to_work_area(raw_x, raw_y, mascot_size.0, mascot_size.1, work_area);
    PopoverDockPoseDto {
        edge: MascotDockEdge::BottomPeek,
        logical_x: x,
        logical_y: y,
        facing: "right",
    }
}

/// 由主窗口逻辑矩形推算左侧栏底部米娅槽位中心屏幕逻辑坐标。
pub fn compute_main_home_slot_center(main_rect: WindowAnchorRectDto) -> Option<(f64, f64)> {
    if !main_rect.visible || main_rect.logical_width < 120.0 || main_rect.logical_height < 120.0 {
        return None;
    }
    let center_x =
        main_rect.logical_x + MAIN_SIDEBAR_SLOT_CENTER_OFFSET_X.min(main_rect.logical_width * 0.35);
    let center_y = (main_rect.logical_y + main_rect.logical_height
        - MAIN_SIDEBAR_SLOT_CENTER_OFFSET_BOTTOM)
        .max(main_rect.logical_y + 40.0);
    Some((center_x, center_y))
}

/// 将桌宠窗口中心对齐到主窗左侧栏底部米娅槽位中心，得到窗口左上角逻辑坐标。
pub fn compute_home_slot_window_origin(
    main_rect: WindowAnchorRectDto,
    mascot_size: (f64, f64),
) -> Option<(f64, f64)> {
    let (cx, cy) = compute_main_home_slot_center(main_rect)?;
    Some((cx - mascot_size.0 * 0.5, cy - mascot_size.1 * 0.5))
}

/// 沿 `easeOutCubic` 进度与上拱抛物线插值计算飞出/飞回轨迹上的瞬时窗口坐标。
pub fn compute_parabolic_arc_point(
    start: (f64, f64),
    end: (f64, f64),
    progress: f64,
    peak_lift_px: f64,
) -> (f64, f64) {
    let t = progress.clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - t).powi(3);
    let arc_lift = -peak_lift_px * (4.0 * t * (1.0 - t));
    let x = (end.0 - start.0).mul_add(ease, start.0);
    let y = (end.1 - start.1).mul_add(ease, start.1) + arc_lift;
    (x, y)
}

/// 计算桌面桌宠窗口中心到主窗左下角米娅槽位中心的欧氏距离（逻辑像素）。
pub fn home_slot_distance_px(
    mascot_rect: MascotLogicalRectDto,
    main_rect: WindowAnchorRectDto,
) -> Option<f64> {
    let (slot_x, slot_y) = compute_main_home_slot_center(main_rect)?;
    let pet_x = mascot_rect.x + mascot_rect.width * 0.5;
    let pet_y = mascot_rect.y + mascot_rect.height * 0.5;
    Some((pet_x - slot_x).hypot(pet_y - slot_y))
}

/// 判定拖拽中的米娅是否进入主窗左下角侧栏槽位的星光磁吸感应圈（默认 110 px）。
pub fn is_within_home_slot_magnet(
    mascot_rect: MascotLogicalRectDto,
    main_rect: WindowAnchorRectDto,
    threshold_px: f64,
) -> bool {
    home_slot_distance_px(mascot_rect, main_rect)
        .is_some_and(|dist| dist.is_finite() && dist <= threshold_px)
}

/// 判定松手位置是否落入 `popover` 有效磁吸半径（默认 72 px）内。
pub fn is_within_popover_magnet(
    mascot_rect: MascotLogicalRectDto,
    popover: WindowAnchorRectDto,
    threshold_px: f64,
) -> bool {
    if !popover.visible || popover.logical_width <= 0.0 || popover.logical_height <= 0.0 {
        return false;
    }
    let mascot_right = mascot_rect.x + mascot_rect.width;
    let mascot_bottom = mascot_rect.y + mascot_rect.height;
    let pop_right = popover.logical_x + popover.logical_width;
    let pop_bottom = popover.logical_y + popover.logical_height;

    let dx = if mascot_right < popover.logical_x {
        popover.logical_x - mascot_right
    } else if mascot_rect.x > pop_right {
        mascot_rect.x - pop_right
    } else {
        0.0
    };
    let dy = if mascot_bottom < popover.logical_y {
        popover.logical_y - mascot_bottom
    } else if mascot_rect.y > pop_bottom {
        mascot_rect.y - pop_bottom
    } else {
        0.0
    };
    dx.hypot(dy) <= threshold_px
}

/// 校验窗口局部逻辑坐标是否命中任一前端上报的有效交互矩形（左闭右开半开语义 + 浮点容错）。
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

#[derive(Debug)]
struct MascotInnerState {
    active: bool,
    ready: bool,
    docked_to_popover: bool,
    dock_edge: Option<MascotDockEdge>,
    dock_popover_enabled: bool,
    dragging: bool,
    ignore_cursor_active: bool,
    logical_x: Option<f64>,
    logical_y: Option<f64>,
    pre_dock_pos: Option<(f64, f64)>,
    hit_regions: Vec<MascotHitRectDto>,
    anchor_seq: u64,
    last_popover_sync_at: Option<Instant>,
    interaction_guard_until: Option<Instant>,
    poller_stop: Option<Arc<AtomicBool>>,
    anim_cancel: Option<Arc<AtomicBool>>,
    near_home_slot: bool,
    last_spawn_origin: Option<(f64, f64)>,
}

impl Default for MascotInnerState {
    fn default() -> Self {
        Self {
            active: false,
            ready: false,
            docked_to_popover: false,
            dock_edge: None,
            dock_popover_enabled: true,
            dragging: false,
            ignore_cursor_active: false,
            logical_x: None,
            logical_y: None,
            pre_dock_pos: None,
            hit_regions: default_hit_regions(),
            anchor_seq: 0,
            last_popover_sync_at: None,
            interaction_guard_until: None,
            poller_stop: None,
            anim_cancel: None,
            near_home_slot: false,
            last_spawn_origin: None,
        }
    }
}

/// 桌面端独立透明桌宠托管管理器。
#[derive(Debug, Default)]
pub struct MascotWindowManager {
    inner: Mutex<MascotInnerState>,
}

impl MascotWindowManager {
    pub fn snapshot_state(&self) -> MascotDesktopStateDto {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        MascotDesktopStateDto {
            supported: true,
            active: guard.active,
            ready: guard.ready,
            docked_to_popover: guard.docked_to_popover,
            dock_edge: guard.dock_edge,
            dock_popover_enabled: guard.dock_popover_enabled,
            is_wayland: is_wayland_session(),
            logical_x: guard.logical_x,
            logical_y: guard.logical_y,
        }
    }

    pub fn mark_interaction_guard(&self, now: Instant) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.interaction_guard_until = Some(now + INTERACTION_FOCUS_GUARD);
    }

    pub fn is_within_interaction_guard(&self, now: Instant) -> bool {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .interaction_guard_until
            .is_some_and(|until| now < until)
    }

    fn stop_poller_locked(guard: &mut MascotInnerState) {
        if let Some(flag) = guard.poller_stop.take() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    fn cancel_animation_locked(guard: &mut MascotInnerState) {
        if let Some(flag) = guard.anim_cancel.take() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    fn replace_animation_token_locked(guard: &mut MascotInnerState) -> Arc<AtomicBool> {
        Self::cancel_animation_locked(guard);
        let token = Arc::new(AtomicBool::new(false));
        guard.anim_cancel = Some(Arc::clone(&token));
        token
    }

    pub fn reset_for_destroy(&self) -> MascotDesktopStateDto {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Self::stop_poller_locked(&mut guard);
        Self::cancel_animation_locked(&mut guard);
        guard.active = false;
        guard.ready = false;
        guard.docked_to_popover = false;
        guard.dock_edge = None;
        guard.dragging = false;
        guard.ignore_cursor_active = false;
        guard.near_home_slot = false;
        guard.pre_dock_pos = None;
        guard.interaction_guard_until = None;
        MascotDesktopStateDto {
            supported: true,
            active: false,
            ready: false,
            docked_to_popover: false,
            dock_edge: None,
            dock_popover_enabled: guard.dock_popover_enabled,
            is_wayland: is_wayland_session(),
            logical_x: guard.logical_x,
            logical_y: guard.logical_y,
        }
    }
}

#[cfg(desktop)]
fn read_window_anchor(window: Option<&WebviewWindow>) -> WindowAnchorRectDto {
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
fn resolve_work_area_for_point(
    app: &AppHandle,
    target_x: f64,
    target_y: f64,
) -> MascotLogicalRectDto {
    if let Ok(monitors) = app.available_monitors() {
        for monitor in &monitors {
            let scale = monitor.scale_factor().max(0.1);
            let area = monitor.work_area();
            let rect = MascotLogicalRectDto {
                x: f64::from(area.position.x) / scale,
                y: f64::from(area.position.y) / scale,
                width: f64::from(area.size.width) / scale,
                height: f64::from(area.size.height) / scale,
            };
            if target_x >= rect.x
                && target_x <= rect.x + rect.width
                && target_y >= rect.y
                && target_y <= rect.y + rect.height
            {
                return rect;
            }
        }
        if let Some(first) = monitors.first() {
            let scale = first.scale_factor().max(0.1);
            let area = first.work_area();
            return MascotLogicalRectDto {
                x: f64::from(area.position.x) / scale,
                y: f64::from(area.position.y) / scale,
                width: f64::from(area.size.width) / scale,
                height: f64::from(area.size.height) / scale,
            };
        }
    }
    MascotLogicalRectDto {
        x: 0.0,
        y: 0.0,
        width: 1440.0,
        height: 900.0,
    }
}

#[cfg(desktop)]
fn emit_mascot_state(app: &AppHandle, state: &MascotDesktopStateDto) {
    let _ = app.emit(MASCOT_STATE_EVENT, state);
}

#[cfg(desktop)]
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

#[cfg(desktop)]
fn emit_near_home_slot(app: &AppHandle, near: bool, distance_px: f64) {
    let _ = app.emit(
        MASCOT_NEAR_HOME_SLOT_EVENT,
        &MascotNearHomeSlotEventDto { near, distance_px },
    );
}

#[cfg(desktop)]
fn broadcast_anchor_event(app: &AppHandle, reason: MascotAnchorReason) {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return;
    };
    let popover_win = app.get_webview_window(POPOVER_WINDOW_LABEL);
    let main_win = app.get_webview_window(MAIN_WINDOW_LABEL);
    let popover = read_window_anchor(popover_win.as_ref());
    let main = read_window_anchor(main_win.as_ref());

    let ref_x = if popover.visible {
        popover.logical_x + popover.logical_width * 0.5
    } else if main.visible {
        main.logical_x + main.logical_width * 0.5
    } else {
        0.0
    };
    let ref_y = if popover.visible {
        popover.logical_y + popover.logical_height * 0.5
    } else if main.visible {
        main.logical_y + main.logical_height * 0.5
    } else {
        0.0
    };
    let work_area = resolve_work_area_for_point(app, ref_x, ref_y);

    let (seq, recommended_dock) = {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.anchor_seq = guard.anchor_seq.saturating_add(1);
        let dock = if popover.visible && guard.dock_popover_enabled {
            Some(compute_popover_dock_pose(
                popover,
                work_area,
                MASCOT_WINDOW_SIZE,
            ))
        } else {
            None
        };
        (guard.anchor_seq, dock)
    };

    let payload = MascotAnchorEventDto {
        seq,
        reason,
        popover,
        main,
        work_area,
        recommended_dock,
    };
    let _ = app.emit(MASCOT_ANCHOR_EVENT, &payload);
}

#[cfg(desktop)]
fn ensure_mascot_window(app: &AppHandle) -> Result<WebviewWindow, CommandError> {
    if let Some(existing) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
        return Ok(existing);
    }

    let locale = app
        .try_state::<StudioState>()
        .map_or_else(mm3a_core::StudioLocale::default, |st| st.locale());
    let title = match locale {
        mm3a_core::StudioLocale::ZhCn => "星月·米娅 — 桌面声学伙伴",
        mm3a_core::StudioLocale::EnUs => "Starlight Mia — Desktop Companion",
    };

    // 关键约束：绝不施加 liquid_glass，必须 transparent + shadow(false) + visible(false) 避免 (0,0) 闪现
    let window = WebviewWindowBuilder::new(
        app,
        MASCOT_WINDOW_LABEL,
        WebviewUrl::App("mascot.html".into()),
    )
    .title(title)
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

#[cfg(desktop)]
fn start_cursor_hit_test_poller(app: &AppHandle) {
    if is_wayland_session() {
        return;
    }
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return;
    };
    let stop_flag = Arc::new(AtomicBool::new(false));
    {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        MascotWindowManager::stop_poller_locked(&mut guard);
        guard.poller_stop = Some(Arc::clone(&stop_flag));
    }

    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(HIT_TEST_POLL_INTERVAL);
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
            let (dragging, regions, prev_ignore) = {
                let guard = mgr
                    .inner
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                (
                    guard.dragging,
                    guard.hit_regions.clone(),
                    guard.ignore_cursor_active,
                )
            };
            if dragging {
                if prev_ignore {
                    let _ = window.set_ignore_cursor_events(false);
                    let mut guard = mgr
                        .inner
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    guard.ignore_cursor_active = false;
                }
                continue;
            }
            let Ok(cursor) = app_handle.cursor_position() else {
                continue;
            };
            let Ok(win_pos) = window.outer_position() else {
                continue;
            };
            let scale = window.scale_factor().unwrap_or(1.0).max(0.1);
            let local_x = (cursor.x - f64::from(win_pos.x)) / scale;
            let local_y = (cursor.y - f64::from(win_pos.y)) / scale;

            let hit = point_in_hit_regions(local_x, local_y, &regions);
            let desired_ignore = !hit;
            if desired_ignore != prev_ignore {
                let _ = window.set_ignore_cursor_events(desired_ignore);
                let mut guard = mgr
                    .inner
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.ignore_cursor_active = desired_ignore;
            }
        }
    });
}

/// 召唤独立透明桌面桌宠窗口，从主窗左下角槽位精确屏幕坐标抛物线跃出至桌边。
#[cfg(desktop)]
#[allow(clippy::too_many_lines)]
pub fn summon_desktop_mascot(
    app: &AppHandle,
    anchor: Option<MascotSpawnAnchorDto>,
) -> Result<MascotDesktopStateDto, CommandError> {
    if app
        .try_state::<StudioState>()
        .is_some_and(|st| st.snapshot().is_ok_and(|s| s.preferences.pure_monitor_mode))
    {
        destroy_mascot_window(app);
        return Ok(app
            .try_state::<MascotWindowManager>()
            .map_or_else(MascotDesktopStateDto::default, |m| m.snapshot_state()));
    }

    let window = ensure_mascot_window(app)?;
    let main_win = app.get_webview_window(MAIN_WINDOW_LABEL);
    let popover_win = app.get_webview_window(POPOVER_WINDOW_LABEL);
    let main_anchor = read_window_anchor(main_win.as_ref());
    let popover_anchor = read_window_anchor(popover_win.as_ref());

    let work_area = resolve_work_area_for_point(
        app,
        main_anchor.logical_x + main_anchor.logical_width * 0.5,
        main_anchor.logical_y + main_anchor.logical_height * 0.5,
    );
    let reduced_motion = anchor.is_some_and(|a| a.reduced_motion);

    let (start_logical_x, start_logical_y) = if let (Some(slot), Some(mw)) =
        (anchor, main_win.as_ref())
    {
        let inner_pos = mw.inner_position().unwrap_or(PhysicalPosition::new(0, 0));
        let scale = mw.scale_factor().unwrap_or(1.0).max(0.1);
        let (px, py) = compute_spawn_physical_origin(
            (inner_pos.x, inner_pos.y),
            scale,
            slot,
            MASCOT_WINDOW_SIZE,
        );
        (f64::from(px) / scale, f64::from(py) / scale)
    } else if let Some(origin) = compute_home_slot_window_origin(main_anchor, MASCOT_WINDOW_SIZE) {
        origin
    } else {
        // 主窗不可见时退化为从工作区右下边缘轻盈滑入
        (
            work_area.x + work_area.width - 36.0,
            work_area.y + work_area.height - MASCOT_WINDOW_SIZE.1,
        )
    };

    let (target_x, target_y, docked_popover, dock_edge) = if popover_anchor.visible
        && app
            .try_state::<MascotWindowManager>()
            .is_some_and(|m| m.snapshot_state().dock_popover_enabled)
    {
        let pose = compute_popover_dock_pose(popover_anchor, work_area, MASCOT_WINDOW_SIZE);
        (pose.logical_x, pose.logical_y, true, Some(pose.edge))
    } else {
        let (lx, ly) = compute_spawn_landing_logical(main_anchor, work_area, MASCOT_WINDOW_SIZE);
        (lx, ly, false, None)
    };

    if is_wayland_session() || reduced_motion {
        let _ = window.set_position(LogicalPosition::new(target_x, target_y));
    } else {
        let _ = window.set_position(LogicalPosition::new(start_logical_x, start_logical_y));
    }

    let (state, anim_cancel) = if let Some(mgr) = app.try_state::<MascotWindowManager>() {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cancel_token = MascotWindowManager::replace_animation_token_locked(&mut guard);
        guard.active = true;
        guard.docked_to_popover = docked_popover;
        guard.dock_edge = dock_edge;
        guard.logical_x = Some(target_x);
        guard.logical_y = Some(target_y);
        guard.pre_dock_pos = Some((target_x, target_y));
        guard.ignore_cursor_active = false;
        guard.near_home_slot = false;
        guard.last_spawn_origin = Some((start_logical_x, start_logical_y));
        (
            MascotDesktopStateDto {
                supported: true,
                active: true,
                ready: guard.ready,
                docked_to_popover: docked_popover,
                dock_edge,
                dock_popover_enabled: guard.dock_popover_enabled,
                is_wayland: is_wayland_session(),
                logical_x: Some(target_x),
                logical_y: Some(target_y),
            },
            Some(cancel_token),
        )
    } else {
        (MascotDesktopStateDto::default(), None)
    };

    let _ = window.set_ignore_cursor_events(false);
    let _ = window.set_always_on_top(true);
    if state.ready {
        let _ = window.show();
    } else {
        // 等待前端 notify_mascot_ready 握手显示；同时保底 320 ms 防止极端慢加载不显示
        let win_clone = window.clone();
        let app_clone = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(320)).await;
            if app_clone
                .try_state::<MascotWindowManager>()
                .is_some_and(|m| m.snapshot_state().active)
            {
                let _ = win_clone.show();
            }
        });
    }

    start_cursor_hit_test_poller(app);
    emit_transition_phase(app, "flying_out", None, reduced_motion);

    // 约 352 ms（60 Hz）平滑抛物线跃出动画（Wayland 或 reducedMotion 下直接温和显现）
    if !is_wayland_session() && !reduced_motion {
        let win_anim = window.clone();
        let app_anim = app.clone();
        let cancel = anim_cancel.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
        tauri::async_runtime::spawn(async move {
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
                    (start_logical_x, start_logical_y),
                    (target_x, target_y),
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
                let _ = win_anim.set_position(LogicalPosition::new(target_x, target_y));
                emit_transition_phase(&app_anim, "landed", None, false);
            }
        });
    } else {
        emit_transition_phase(app, "landed", None, reduced_motion);
    }

    let _ = app.emit(
        MASCOT_COMMAND_EVENT,
        &MascotCommandEventDto {
            action: "hop_out",
            target_logical_x: Some(target_x),
            target_logical_y: Some(target_y),
            reduced_motion,
        },
    );
    emit_mascot_state(app, &state);
    broadcast_anchor_event(app, MascotAnchorReason::Sync);

    Ok(state)
}

/// 召回桌宠回主窗侧栏：先挥手蓄力再沿抛物线弧线飞回槽位并优雅隐藏（总时长 <= 360 ms）。
#[cfg(desktop)]
pub fn recall_desktop_mascot(app: &AppHandle) -> MascotDesktopStateDto {
    recall_desktop_mascot_with_reason(app, None)
}

#[cfg(desktop)]
#[allow(clippy::too_many_lines)]
fn recall_desktop_mascot_with_reason(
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
                let guard = m
                    .inner
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                (
                    (guard.logical_x, guard.logical_y),
                    guard.last_spawn_origin,
                    guard.near_home_slot,
                )
            });
    if was_near {
        emit_near_home_slot(app, false, 0.0);
    }

    let (next_state, anim_cancel) = if let Some(mgr) = app.try_state::<MascotWindowManager>() {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        MascotWindowManager::stop_poller_locked(&mut guard);
        let cancel_token = MascotWindowManager::replace_animation_token_locked(&mut guard);
        guard.active = false;
        guard.docked_to_popover = false;
        guard.dock_edge = None;
        guard.dragging = false;
        guard.near_home_slot = false;
        (
            MascotDesktopStateDto {
                supported: true,
                active: false,
                ready: guard.ready,
                docked_to_popover: false,
                dock_edge: None,
                dock_popover_enabled: guard.dock_popover_enabled,
                is_wayland: is_wayland_session(),
                logical_x: guard.logical_x,
                logical_y: guard.logical_y,
            },
            Some(cancel_token),
        )
    } else {
        (MascotDesktopStateDto::default(), None)
    };

    emit_mascot_state(app, &next_state);

    if let Some(window) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
        let home_target =
            compute_home_slot_window_origin(main_anchor, MASCOT_WINDOW_SIZE).or(last_origin);
        if !is_wayland_session()
            && main_anchor.visible
            && let (Some(sx), Some(sy)) = start_pos
            && let Some((target_x, target_y)) = home_target
        {
            let win_clone = window.clone();
            let app_clone = app.clone();
            let cancel = anim_cancel.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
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
                    let (cur_x, cur_y) = compute_parabolic_arc_point(
                        (sx, sy),
                        (target_x, target_y),
                        t,
                        PARABOLIC_ARC_LIFT_PX,
                    );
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
        } else {
            let _ = window.hide();
            emit_transition_phase(app, "docked_home", reason, true);
        }
    } else {
        emit_transition_phase(app, "docked_home", reason, true);
    }

    next_state
}

/// 彻底销毁 `mascot` 窗口并终止命中轮询任务（用于 `pureMonitorMode`、主窗关闭与退出防僵尸）。
#[cfg(desktop)]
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

#[cfg(desktop)]
pub fn get_desktop_mascot_state(app: &AppHandle) -> MascotDesktopStateDto {
    app.try_state::<MascotWindowManager>()
        .map_or_else(MascotDesktopStateDto::default, |m| m.snapshot_state())
}

#[cfg(desktop)]
pub fn notify_mascot_ready(app: &AppHandle) -> MascotDesktopStateDto {
    let state = if let Some(mgr) = app.try_state::<MascotWindowManager>() {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.ready = true;
        let should_show = guard.active;
        let snapshot = MascotDesktopStateDto {
            supported: true,
            active: guard.active,
            ready: true,
            docked_to_popover: guard.docked_to_popover,
            dock_edge: guard.dock_edge,
            dock_popover_enabled: guard.dock_popover_enabled,
            is_wayland: is_wayland_session(),
            logical_x: guard.logical_x,
            logical_y: guard.logical_y,
        };
        drop(guard);
        if should_show && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
            let _ = win.show();
        }
        snapshot
    } else {
        MascotDesktopStateDto::default()
    };

    emit_mascot_state(app, &state);
    broadcast_anchor_event(app, MascotAnchorReason::Sync);
    state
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
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.hit_regions.clone_from(&effective);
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

#[cfg(desktop)]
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
    let dragging_now = if let Some(mgr) = app.try_state::<MascotWindowManager>() {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.logical_x = Some(clamped_x);
        guard.logical_y = Some(clamped_y);
        if !guard.docked_to_popover {
            guard.pre_dock_pos = Some((clamped_x, clamped_y));
        }
        guard.dragging
    } else {
        false
    };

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
        let changed = if let Some(mgr) = app.try_state::<MascotWindowManager>() {
            let mut guard = mgr
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.near_home_slot == near_now {
                false
            } else {
                guard.near_home_slot = near_now;
                true
            }
        } else {
            false
        };
        if changed {
            emit_near_home_slot(app, near_now, if dist.is_finite() { dist } else { 9999.0 });
        }
    }
    Ok(())
}

/// 同步拖拽状态并在松手时执行 72 px 悬浮窗磁吸与屏幕底边落坐结算。
#[cfg(desktop)]
#[allow(clippy::too_many_lines)]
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
        let state = {
            let mut guard = mgr
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.dragging = true;
            guard.docked_to_popover = false;
            guard.dock_edge = None;
            MascotDesktopStateDto {
                supported: true,
                active: guard.active,
                ready: guard.ready,
                docked_to_popover: false,
                dock_edge: None,
                dock_popover_enabled: guard.dock_popover_enabled,
                is_wayland: is_wayland_session(),
                logical_x: guard.logical_x,
                logical_y: guard.logical_y,
            }
        };
        if let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
            let _ = win.set_ignore_cursor_events(false);
        }
        emit_mascot_state(app, &state);
        return state;
    }

    // 松手结算：优先判定是否落入主窗左下角 110 px 星光磁吸圈触发拖拽回家，其次判定 popover 或底边
    let mascot_anchor = read_window_anchor(app.get_webview_window(MASCOT_WINDOW_LABEL).as_ref());
    let cur_x = drop_logical_x.unwrap_or(mascot_anchor.logical_x);
    let cur_y = drop_logical_y.unwrap_or(mascot_anchor.logical_y);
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

    let was_near_home = {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let prev = guard.near_home_slot;
        guard.near_home_slot = false;
        guard.logical_x = Some(cur_x);
        guard.logical_y = Some(cur_y);
        prev
    };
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

    let state = {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.dragging = false;
        guard.docked_to_popover = docked;
        guard.dock_edge = edge;
        guard.logical_x = Some(final_x);
        guard.logical_y = Some(final_y);
        if !docked {
            guard.pre_dock_pos = Some((final_x, final_y));
        }
        MascotDesktopStateDto {
            supported: true,
            active: guard.active,
            ready: guard.ready,
            docked_to_popover: docked,
            dock_edge: edge,
            dock_popover_enabled: guard.dock_popover_enabled,
            is_wayland: is_wayland_session(),
            logical_x: Some(final_x),
            logical_y: Some(final_y),
        }
    };
    emit_mascot_state(app, &state);
    broadcast_anchor_event(app, MascotAnchorReason::DragSettled);
    state
}

#[cfg(desktop)]
pub fn set_mascot_dock_preference(app: &AppHandle, dock_popover: bool) -> MascotDesktopStateDto {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return MascotDesktopStateDto::default();
    };
    let state = {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.dock_popover_enabled = dock_popover;
        if !dock_popover {
            guard.docked_to_popover = false;
            guard.dock_edge = None;
        }
        MascotDesktopStateDto {
            supported: true,
            active: guard.active,
            ready: guard.ready,
            docked_to_popover: guard.docked_to_popover,
            dock_edge: guard.dock_edge,
            dock_popover_enabled: guard.dock_popover_enabled,
            is_wayland: is_wayland_session(),
            logical_x: guard.logical_x,
            logical_y: guard.logical_y,
        }
    };
    emit_mascot_state(app, &state);
    if dock_popover {
        on_popover_visibility_changed(
            app,
            app.get_webview_window(POPOVER_WINDOW_LABEL)
                .is_some_and(|w| w.is_visible().unwrap_or(false)),
        );
    }
    state
}

/// 供 `tray.rs` 在 `popover` 显隐变化时调用：自动吸附停靠或挥手滑回原桌面坐标。
#[cfg(desktop)]
pub fn on_popover_visibility_changed(app: &AppHandle, visible: bool) {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return;
    };
    let is_active = mgr.snapshot_state().active;
    if !is_active {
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
        let state = {
            let mut guard = mgr
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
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
                if !is_wayland_session()
                    && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
                {
                    let _ = win.set_position(LogicalPosition::new(pose.logical_x, pose.logical_y));
                    let _ = win.set_always_on_top(true);
                }
            }
            MascotDesktopStateDto {
                supported: true,
                active: guard.active,
                ready: guard.ready,
                docked_to_popover: guard.docked_to_popover,
                dock_edge: guard.dock_edge,
                dock_popover_enabled: guard.dock_popover_enabled,
                is_wayland: is_wayland_session(),
                logical_x: guard.logical_x,
                logical_y: guard.logical_y,
            }
        };
        emit_mascot_state(app, &state);
        broadcast_anchor_event(app, MascotAnchorReason::PopoverShown);
    } else {
        let (restore_pos, state) = {
            let mut guard = mgr
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let was_docked = guard.docked_to_popover;
            guard.docked_to_popover = false;
            guard.dock_edge = None;
            let restore = if was_docked { guard.pre_dock_pos } else { None };
            if let Some((rx, ry)) = restore {
                guard.logical_x = Some(rx);
                guard.logical_y = Some(ry);
            }
            let dto = MascotDesktopStateDto {
                supported: true,
                active: guard.active,
                ready: guard.ready,
                docked_to_popover: false,
                dock_edge: None,
                dock_popover_enabled: guard.dock_popover_enabled,
                is_wayland: is_wayland_session(),
                logical_x: guard.logical_x,
                logical_y: guard.logical_y,
            };
            (restore, dto)
        };
        emit_mascot_state(app, &state);
        broadcast_anchor_event(app, MascotAnchorReason::PopoverHidden);

        // 播放 650 ms 挥手告别后柔和回到原桌面坐标
        if let Some((rx, ry)) = restore_pos
            && !is_wayland_session()
            && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
        {
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(650)).await;
                let still_free = app_clone
                    .try_state::<MascotWindowManager>()
                    .is_some_and(|m| {
                        let s = m.snapshot_state();
                        s.active && !s.docked_to_popover
                    });
                if still_free {
                    let _ = win.set_position(LogicalPosition::new(rx, ry));
                }
            });
        }
    }
}

/// 供 `tray.rs` 在 `popover` 的 `Moved` / `Resized` 事件内直调：16 ms 节流零延迟同步 `mascot` 坐标。
#[cfg(desktop)]
pub fn on_popover_geometry_changed(app: &AppHandle) {
    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return;
    };
    let now = Instant::now();
    let should_sync = {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !guard.active
            || !guard.docked_to_popover
            || guard.dragging
            || guard
                .last_popover_sync_at
                .is_some_and(|prev| now.saturating_duration_since(prev) < POPOVER_FOLLOW_THROTTLE)
        {
            false
        } else {
            guard.last_popover_sync_at = Some(now);
            true
        }
    };
    if !should_sync {
        return;
    }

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
    }

    let edge_changed_state = {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let prev_edge = guard.dock_edge;
        guard.dock_edge = Some(pose.edge);
        guard.logical_x = Some(pose.logical_x);
        guard.logical_y = Some(pose.logical_y);
        if prev_edge == Some(pose.edge) {
            None
        } else {
            Some(MascotDesktopStateDto {
                supported: true,
                active: guard.active,
                ready: guard.ready,
                docked_to_popover: true,
                dock_edge: Some(pose.edge),
                dock_popover_enabled: guard.dock_popover_enabled,
                is_wayland: is_wayland_session(),
                logical_x: Some(pose.logical_x),
                logical_y: Some(pose.logical_y),
            })
        }
    };

    if let Some(state) = edge_changed_state {
        emit_mascot_state(app, &state);
    }
    broadcast_anchor_event(app, MascotAnchorReason::PopoverMoved);
}

/// 供 `tray.rs` 在 `popover` 收到 `Focused(false)` 时查询：
/// 若 `mascot` 当前获得焦点或处于 250 ms 交互保护窗内，严禁误关 `popover`！
#[cfg(desktop)]
pub fn is_mascot_protecting_popover_focus(app: &AppHandle) -> bool {
    if app
        .get_webview_window(MASCOT_WINDOW_LABEL)
        .is_some_and(|w| w.is_focused().unwrap_or(false))
    {
        return true;
    }
    app.try_state::<MascotWindowManager>()
        .is_some_and(|mgr| mgr.is_within_interaction_guard(Instant::now()))
}

/// 同步桌面桌宠原生窗口标题语言。
#[cfg(desktop)]
pub fn sync_mascot_window_locale(app: &AppHandle, locale: mm3a_core::StudioLocale) {
    let _ = tray_strings(locale);
    if let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
        let title = match locale {
            mm3a_core::StudioLocale::ZhCn => "星月·米娅 — 桌面声学伙伴",
            mm3a_core::StudioLocale::EnUs => "Starlight Mia — Desktop Companion",
        };
        let _ = win.set_title(title);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_physical_origin_supports_2x_retina_and_negative_secondary_monitor() {
        // 2× Retina 主屏：主窗客户区在 (200, 120) 物理像素，槽位位于主窗左下 (12, 600) 尺寸 220×132
        let slot = MascotSpawnAnchorDto {
            slot_x: 12.0,
            slot_y: 600.0,
            slot_width: 220.0,
            slot_height: 132.0,
            reduced_motion: false,
        };
        let (px, py) = compute_spawn_physical_origin((200, 120), 2.0, slot, MASCOT_WINDOW_SIZE);
        // slot center x = 122, mascot origin x = 122 - 130 = -8 => 200 + (-16) = 184
        // slot bottom y = 732, mascot origin y = 732 - 280 = 452 => 120 + 904 = 1024
        assert_eq!(px, 184);
        assert_eq!(py, 1024);

        // 左侧负坐标副屏（x = -1920, 1× DPI）
        let (neg_x, neg_y) =
            compute_spawn_physical_origin((-1920, 80), 1.0, slot, MASCOT_WINDOW_SIZE);
        assert_eq!(neg_x, -1928);
        assert_eq!(neg_y, 532);
    }

    #[test]
    fn compute_popover_dock_pose_covers_all_four_edges_accurately() {
        let work_area = MascotLogicalRectDto {
            x: 0.0,
            y: 25.0,
            width: 1440.0,
            height: 875.0,
        };

        // 1. Windows 底部任务栏 / 低位浮窗：顶部留白充足（y=360 - 25 = 335 >= 112）-> TopPeek
        let low_popover = WindowAnchorRectDto {
            visible: true,
            logical_x: 1020.0,
            logical_y: 360.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 1.0,
        };
        let top_pose = compute_popover_dock_pose(low_popover, work_area, MASCOT_WINDOW_SIZE);
        assert_eq!(top_pose.edge, MascotDockEdge::TopPeek);
        assert_eq!(top_pose.facing, "right");
        assert!(top_pose.logical_y < low_popover.logical_y);

        // 2. macOS 顶部菜单栏贴顶（y=32, clearance=7 < 112），左侧宽裕 -> LeftPeek
        let mac_top_popover = WindowAnchorRectDto {
            visible: true,
            logical_x: 1060.0,
            logical_y: 32.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 2.0,
        };
        let left_pose = compute_popover_dock_pose(mac_top_popover, work_area, MASCOT_WINDOW_SIZE);
        assert_eq!(left_pose.edge, MascotDockEdge::LeftPeek);
        assert_eq!(left_pose.facing, "right");
        assert!(left_pose.logical_x < mac_top_popover.logical_x);

        // 3. 贴左上角（顶部与左侧均空间不足，右侧充裕）-> RightPeek 面向左
        let top_left_popover = WindowAnchorRectDto {
            visible: true,
            logical_x: 20.0,
            logical_y: 32.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 1.0,
        };
        let right_pose = compute_popover_dock_pose(top_left_popover, work_area, MASCOT_WINDOW_SIZE);
        assert_eq!(right_pose.edge, MascotDockEdge::RightPeek);
        assert_eq!(right_pose.facing, "left");
        assert!(right_pose.logical_x > top_left_popover.logical_x);

        // 4. 极端窄屏（顶部/左侧/右侧均不足）-> BottomPeek 兜底且钳位在工作区内
        let tiny_area = MascotLogicalRectDto {
            x: 0.0,
            y: 25.0,
            width: 440.0,
            height: 760.0,
        };
        let tight_popover = WindowAnchorRectDto {
            visible: true,
            logical_x: 40.0,
            logical_y: 32.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 1.0,
        };
        let bottom_pose = compute_popover_dock_pose(tight_popover, tiny_area, MASCOT_WINDOW_SIZE);
        assert_eq!(bottom_pose.edge, MascotDockEdge::BottomPeek);
        assert!(bottom_pose.logical_x >= tiny_area.x);
        assert!(bottom_pose.logical_x + MASCOT_WINDOW_SIZE.0 <= tiny_area.x + tiny_area.width);
    }

    #[test]
    fn popover_magnet_respects_72px_distance_threshold() {
        let popover = WindowAnchorRectDto {
            visible: true,
            logical_x: 1000.0,
            logical_y: 100.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 2.0,
        };
        let near = MascotLogicalRectDto {
            x: 680.0, // right edge 940 => dx = 60 <= 72
            y: 150.0,
            width: 260.0,
            height: 280.0,
        };
        let far = MascotLogicalRectDto {
            x: 600.0, // right edge 860 => dx = 140 > 72
            y: 150.0,
            width: 260.0,
            height: 280.0,
        };
        assert!(is_within_popover_magnet(
            near,
            popover,
            POPOVER_MAGNET_DISTANCE_PX
        ));
        assert!(!is_within_popover_magnet(
            far,
            popover,
            POPOVER_MAGNET_DISTANCE_PX
        ));

        let hidden_popover = WindowAnchorRectDto {
            visible: false,
            ..popover
        };
        assert!(!is_within_popover_magnet(
            near,
            hidden_popover,
            POPOVER_MAGNET_DISTANCE_PX
        ));
    }

    #[test]
    fn hit_region_detection_is_accurate_at_edges_and_rejects_transparent_void() {
        let regions = default_hit_regions();
        // 角色主体中心命中
        assert!(point_in_hit_regions(130.0, 180.0, &regions));
        // 边界刚好命中
        assert!(point_in_hit_regions(46.0, 102.0, &regions));
        assert!(point_in_hit_regions(214.0, 276.0, &regions));
        // 头顶透明气泡空白区穿透（未命中）
        assert!(!point_in_hit_regions(130.0, 40.0, &regions));
        // 左侧空白穿透
        assert!(!point_in_hit_regions(12.0, 180.0, &regions));
        // NaN 安全拒绝
        assert!(!point_in_hit_regions(f64::NAN, 180.0, &regions));
    }

    #[test]
    fn manager_reset_for_destroy_clears_active_dock_and_stops_poller() {
        let mgr = MascotWindowManager::default();
        let stop_flag = Arc::new(AtomicBool::new(false));
        {
            let mut guard = mgr
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.active = true;
            guard.ready = true;
            guard.docked_to_popover = true;
            guard.dock_edge = Some(MascotDockEdge::LeftPeek);
            guard.poller_stop = Some(Arc::clone(&stop_flag));
        }

        let after = mgr.reset_for_destroy();
        assert!(!after.active);
        assert!(!after.ready);
        assert!(!after.docked_to_popover);
        assert_eq!(after.dock_edge, None);
        assert!(stop_flag.load(Ordering::SeqCst));
    }

    #[test]
    fn interaction_guard_protects_popover_focus_window() {
        let mgr = MascotWindowManager::default();
        let t0 = Instant::now();
        assert!(!mgr.is_within_interaction_guard(t0));
        mgr.mark_interaction_guard(t0);
        assert!(mgr.is_within_interaction_guard(t0 + Duration::from_millis(120)));
        assert!(!mgr.is_within_interaction_guard(t0 + Duration::from_millis(300)));
    }

    #[test]
    fn parabolic_arc_trajectory_lifts_at_midpoint_and_lands_precisely() {
        let start = (100.0, 500.0);
        let end = (900.0, 540.0);
        let p0 = compute_parabolic_arc_point(start, end, 0.0, PARABOLIC_ARC_LIFT_PX);
        let p_mid = compute_parabolic_arc_point(start, end, 0.5, PARABOLIC_ARC_LIFT_PX);
        let p1 = compute_parabolic_arc_point(start, end, 1.0, PARABOLIC_ARC_LIFT_PX);

        assert!((p0.0 - start.0).abs() < 1e-6);
        assert!((p0.1 - start.1).abs() < 1e-6);
        assert!((p1.0 - end.0).abs() < 1e-6);
        assert!((p1.1 - end.1).abs() < 1e-6);
        // easeOutCubic(0.5) = 0.875，中点必先上拱抬升（y 更小）
        let linear_mid_y = (end.1 - start.1).mul_add(0.875, start.1);
        assert!((p_mid.1 - (linear_mid_y - PARABOLIC_ARC_LIFT_PX)).abs() < 1e-6);
        assert!(p_mid.0 > start.0 + (end.0 - start.0) * 0.8);
    }

    #[test]
    fn home_slot_magnet_detects_110px_radius_and_ignores_hidden_main() {
        let main = WindowAnchorRectDto {
            visible: true,
            logical_x: 100.0,
            logical_y: 80.0,
            logical_width: 1220.0,
            logical_height: 780.0,
            scale_factor: 2.0,
        };
        let (slot_x, slot_y) = compute_main_home_slot_center(main).unwrap_or((0.0, 0.0));
        assert!((slot_x - 224.0).abs() < 1e-6);
        assert!((slot_y - 778.0).abs() < 1e-6);

        let near_mascot = MascotLogicalRectDto {
            x: slot_x - MASCOT_WINDOW_SIZE.0 * 0.5 + 45.0,
            y: slot_y - MASCOT_WINDOW_SIZE.1 * 0.5 - 30.0,
            width: MASCOT_WINDOW_SIZE.0,
            height: MASCOT_WINDOW_SIZE.1,
        };
        let far_mascot = MascotLogicalRectDto {
            x: slot_x - MASCOT_WINDOW_SIZE.0 * 0.5 + 160.0,
            y: slot_y - MASCOT_WINDOW_SIZE.1 * 0.5,
            width: MASCOT_WINDOW_SIZE.0,
            height: MASCOT_WINDOW_SIZE.1,
        };
        assert!(is_within_home_slot_magnet(
            near_mascot,
            main,
            HOME_SLOT_MAGNET_DISTANCE_PX
        ));
        assert!(!is_within_home_slot_magnet(
            far_mascot,
            main,
            HOME_SLOT_MAGNET_DISTANCE_PX
        ));

        let hidden_main = WindowAnchorRectDto {
            visible: false,
            ..main
        };
        assert!(!is_within_home_slot_magnet(
            near_mascot,
            hidden_main,
            HOME_SLOT_MAGNET_DISTANCE_PX
        ));
    }

    #[test]
    fn destroy_cancels_active_animation_token_and_clears_near_slot() {
        let mgr = MascotWindowManager::default();
        let token = {
            let mut guard = mgr
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.active = true;
            guard.near_home_slot = true;
            MascotWindowManager::replace_animation_token_locked(&mut guard)
        };
        assert!(!token.load(Ordering::SeqCst));
        let _ = mgr.reset_for_destroy();
        assert!(token.load(Ordering::SeqCst));
        let guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert!(!guard.near_home_slot);
    }
}
