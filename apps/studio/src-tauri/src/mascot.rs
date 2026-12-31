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

/// 角色舞台在 `260×280` 桌宠窗口内的布局尺寸与偏移（与 `MascotPetApp.svelte` `bottom-1 left-1/2 h-[184px] w-[184px]` 严格单源对齐）。
pub const CHAR_STAGE_SIZE_PX: f64 = 184.0;
pub const CHAR_STAGE_BOTTOM_INSET_PX: f64 = 4.0;
pub const CHAR_STAGE_LEFT_PX: f64 = (MASCOT_WINDOW_SIZE.0 - CHAR_STAGE_SIZE_PX) * 0.5;
pub const CHAR_STAGE_TOP_PX: f64 =
    MASCOT_WINDOW_SIZE.1 - CHAR_STAGE_BOTTOM_INSET_PX - CHAR_STAGE_SIZE_PX;
/// 米娅贴边精灵原图尺寸（420×420 WebP）与舞台逻辑缩放比。
pub const SPRITE_SOURCE_PX: f64 = 420.0;
pub const SPRITE_SCALE: f64 = CHAR_STAGE_SIZE_PX / SPRITE_SOURCE_PX;

/// `pet-dock-side.webp` 实测垂直贴墙切线（x=334 px，178 行贴齐）与最外侧弯指尖（x=345 px，自然搭沿 4.82 px）。
pub const SIDE_SPRITE_WALL_SEAM_PX: f64 = 334.0;
#[cfg(test)]
pub const SIDE_SPRITE_FINGERTIP_MAX_X_PX: f64 = 345.0;
/// `pet-dock-top.webp` 实测水平前臂托沿基线（y=365 px）与指尖底缘（y=368 px）。
pub const TOP_SPRITE_FOREARM_SEAM_PX: f64 = 365.0;
#[cfg(test)]
pub const TOP_SPRITE_FINGERTIP_MAX_Y_PX: f64 = 368.0;
/// `pet-sit-sleep.webp` 实测头顶像素行（y=28 px），用于 `BottomPeek` 避开底部橙色主按钮。
pub const BOTTOM_SPRITE_HEAD_TOP_PX: f64 = 28.0;

/// 贴边窗口内局部逻辑坐标（面向右未镜像）。
pub const SIDE_WALL_SEAM_LOCAL_X: f64 =
    CHAR_STAGE_LEFT_PX + SIDE_SPRITE_WALL_SEAM_PX * SPRITE_SCALE;
#[cfg(test)]
pub const SIDE_FINGERTIP_LOCAL_X: f64 =
    CHAR_STAGE_LEFT_PX + SIDE_SPRITE_FINGERTIP_MAX_X_PX * SPRITE_SCALE;
pub const TOP_FOREARM_SEAM_LOCAL_Y: f64 =
    CHAR_STAGE_TOP_PX + TOP_SPRITE_FOREARM_SEAM_PX * SPRITE_SCALE;
#[cfg(test)]
pub const TOP_FINGERTIP_LOCAL_Y: f64 =
    CHAR_STAGE_TOP_PX + TOP_SPRITE_FINGERTIP_MAX_Y_PX * SPRITE_SCALE;
pub const BOTTOM_HEAD_TOP_LOCAL_Y: f64 =
    CHAR_STAGE_TOP_PX + BOTTOM_SPRITE_HEAD_TOP_PX * SPRITE_SCALE;

/// 将正浮点逻辑坐标编译期取整到整像素，确保贴边定位在 1×/2× DPI 下零亚像素抖动。
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
const fn round_positive_px(value: f64) -> f64 {
    ((value + 0.5) as i64) as f64
}

const SIDE_SEAM_KISS_PX: f64 = 0.5;
const TOP_FOREARM_DRAPE_PX: f64 = 4.0;
const BOTTOM_HEAD_GAP_PX: f64 = 4.0;

/// 基于实测像素边界推导的 4 边停靠偏移常量（整数逻辑像素，避免亚像素抖动）：
/// - `LeftPeek`：`mascot.x = popover.x - 184.0`，切线贴齐外边（+0.32 px），指尖自然搭沿 +5.14 px；
/// - `RightPeek`：以 `260 px` 舞台中轴严格镜像，`mascot.x = popover_right - 76.0`；
/// - `TopPeek`：`mascot.y = popover.y - 248.0`，前臂搭顶边玻璃倒角 +3.90 px、指尖 +5.22 px；
/// - `BottomPeek`：`mascot.y = popover_bottom - 100.0`，头顶在底边下方 +4.27 px，零遮挡底部主按钮。
pub const LEFT_PEEK_HORIZONTAL_OFFSET_PX: f64 =
    round_positive_px(SIDE_WALL_SEAM_LOCAL_X - SIDE_SEAM_KISS_PX);
pub const RIGHT_PEEK_HORIZONTAL_OFFSET_PX: f64 =
    MASCOT_WINDOW_SIZE.0 - LEFT_PEEK_HORIZONTAL_OFFSET_PX;
pub const SIDE_PEEK_VERTICAL_OFFSET_PX: f64 = 18.0;
pub const TOP_PEEK_VERTICAL_OFFSET_PX: f64 =
    round_positive_px(TOP_FOREARM_SEAM_LOCAL_Y - TOP_FOREARM_DRAPE_PX);
pub const BOTTOM_PEEK_VERTICAL_OFFSET_PX: f64 =
    round_positive_px(BOTTOM_HEAD_TOP_LOCAL_Y - BOTTOM_HEAD_GAP_PX);

/// 净空阈值直接锚定实际停靠偏移，保证选中对应贴边后 `clamp_logical_to_work_area` 绝不把米娅挤回悬浮窗内部。
pub const TOP_PEEK_MIN_CLEARANCE_PX: f64 = TOP_PEEK_VERTICAL_OFFSET_PX;
pub const SIDE_PEEK_MIN_CLEARANCE_PX: f64 = LEFT_PEEK_HORIZONTAL_OFFSET_PX;

const MAIN_SIDEBAR_SLOT_CENTER_OFFSET_X: f64 = 124.0;
const MAIN_SIDEBAR_SLOT_CENTER_OFFSET_BOTTOM: f64 = 82.0;
const PARABOLIC_ARC_LIFT_PX: f64 = 28.0;
const HIT_TEST_POLL_INTERVAL: Duration = Duration::from_millis(33);
const POPOVER_FOLLOW_THROTTLE: Duration = Duration::from_millis(16);
const POPOVER_TRAILING_SYNC_DELAY: Duration = Duration::from_millis(20);
const INTERACTION_FOCUS_GUARD: Duration = Duration::from_millis(450);
const HOP_OUT_INITIAL_PAINT_DELAY: Duration = Duration::from_millis(32);
const HOP_OUT_ANIMATION_STEPS: u32 = 22;
const HOP_OUT_STEP_DURATION: Duration = Duration::from_millis(16);
const RECALL_PREP_DURATION: Duration = Duration::from_millis(100);
const RECALL_ANIMATION_STEPS: u32 = 16;
const RECALL_STEP_DURATION: Duration = Duration::from_millis(16);
/// 冷启动等待前端完成挂载与核心 WebP 解码的安全兜底超时，避免极端异常下永久不可见。
const MASCOT_READY_FALLBACK_DURATION: Duration = Duration::from_millis(1_800);
/// 主窗展示后在空闲期静默预热隐藏桌宠窗口的延迟，避免与主窗首屏抢占 `WebView` 初始化资源。
#[cfg(desktop)]
const MASCOT_PREWARM_DELAY: Duration = Duration::from_millis(1_500);
/// 显示器工作区几何缓存有效期，避免拖拽与漫步帧频繁同步查询系统显示器列表。
#[cfg(desktop)]
const WORK_AREA_CACHE_TTL: Duration = Duration::from_secs(2);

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

/// 多边自适应托盘悬浮窗停靠求解器（纯逻辑，支持 macOS 菜单栏贴顶、Windows 底部任务栏与负坐标副屏）。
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

    let top_offset = (mascot_size.1 - (MASCOT_WINDOW_SIZE.1 - TOP_PEEK_MIN_CLEARANCE_PX)).max(0.0);
    let left_offset = (mascot_size.0 - RIGHT_PEEK_HORIZONTAL_OFFSET_PX).max(0.0);
    let right_offset = mascot_size.0 - left_offset;
    let side_clearance_min = SIDE_PEEK_MIN_CLEARANCE_PX.min(left_offset);

    if top_clearance >= top_offset {
        // 策略 1：顶边趴窗探头（居中对齐并避开右上 Pin/Close 与左上标题，前臂精准搭在顶边玻璃倒角）
        let raw_x = popover.logical_x + (popover.logical_width - mascot_size.0) * 0.5;
        let raw_y = popover.logical_y - top_offset;
        let (x, y) =
            clamp_logical_to_work_area(raw_x, raw_y, mascot_size.0, mascot_size.1, work_area);
        return PopoverDockPoseDto {
            edge: MascotDockEdge::TopPeek,
            logical_x: x,
            logical_y: y,
            facing: "right",
        };
    }

    if left_clearance >= side_clearance_min {
        // 策略 2：左侧边扶窗探头（垂直切线贴齐左外边框，仅弯指尖搭沿 ~5 px，零遮挡内部按钮）
        let raw_x = popover.logical_x - left_offset;
        let raw_y = popover.logical_y + SIDE_PEEK_VERTICAL_OFFSET_PX;
        let (x, y) =
            clamp_logical_to_work_area(raw_x, raw_y, mascot_size.0, mascot_size.1, work_area);
        return PopoverDockPoseDto {
            edge: MascotDockEdge::LeftPeek,
            logical_x: x,
            logical_y: y,
            facing: "right",
        };
    }

    if right_clearance >= side_clearance_min {
        // 策略 3：右侧边扶窗探头（以 260 px 舞台中轴严格镜像，面向左探出半身）
        let raw_x = popover_right - right_offset;
        let raw_y = popover.logical_y + SIDE_PEEK_VERTICAL_OFFSET_PX;
        let (x, y) =
            clamp_logical_to_work_area(raw_x, raw_y, mascot_size.0, mascot_size.1, work_area);
        return PopoverDockPoseDto {
            edge: MascotDockEdge::RightPeek,
            logical_x: x,
            logical_y: y,
            facing: "left",
        };
    }

    // 策略 4：窄屏或极端边缘兜底，贴近悬浮窗底部正下方（避开橙色「打开主控台」按钮）并严格钳位
    let raw_x = popover.logical_x + (popover.logical_width - mascot_size.0) * 0.5;
    let raw_y = popover.logical_y + popover.logical_height - BOTTOM_PEEK_VERTICAL_OFFSET_PX;
    let (x, y) = clamp_logical_to_work_area(raw_x, raw_y, mascot_size.0, mascot_size.1, work_area);
    PopoverDockPoseDto {
        edge: MascotDockEdge::BottomPeek,
        logical_x: x,
        logical_y: y,
        facing: "right",
    }
}

/// 推算桌宠窗口内实际角色主体矩形（184×184 舞台，扣除上方 92 px 气泡与左右 38 px 透明留白）。
pub fn character_body_rect(mascot_rect: MascotLogicalRectDto) -> MascotLogicalRectDto {
    let inset_x = ((mascot_rect.width - CHAR_STAGE_SIZE_PX) * 0.5).max(0.0);
    let inset_top = (mascot_rect.height - CHAR_STAGE_BOTTOM_INSET_PX - CHAR_STAGE_SIZE_PX).max(0.0);
    MascotLogicalRectDto {
        x: mascot_rect.x + inset_x,
        y: mascot_rect.y + inset_top,
        width: mascot_rect.width.min(CHAR_STAGE_SIZE_PX),
        height: mascot_rect.height.min(CHAR_STAGE_SIZE_PX),
    }
}

/// 仅在已真实停靠悬浮窗时广播推荐停靠位姿，避免用户拖离悬浮窗后被 `DragSettled` 误切回 `dock_side`。
pub fn resolve_anchor_recommended_dock(
    popover: WindowAnchorRectDto,
    work_area: MascotLogicalRectDto,
    dock_popover_enabled: bool,
    docked_to_popover: bool,
) -> Option<PopoverDockPoseDto> {
    if popover.visible && dock_popover_enabled && docked_to_popover {
        Some(compute_popover_dock_pose(
            popover,
            work_area,
            MASCOT_WINDOW_SIZE,
        ))
    } else {
        None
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

/// 判定松手位置是否落入 `popover` 有效磁吸半径（默认 72 px）内：
/// 基于角色 184×184 实体包围盒测距，排除外围透明气泡留白导致的误吸附或难脱离。
pub fn is_within_popover_magnet(
    mascot_rect: MascotLogicalRectDto,
    popover: WindowAnchorRectDto,
    threshold_px: f64,
) -> bool {
    if !popover.visible || popover.logical_width <= 0.0 || popover.logical_height <= 0.0 {
        return false;
    }
    let body = character_body_rect(mascot_rect);
    let body_right = body.x + body.width;
    let body_bottom = body.y + body.height;
    let pop_right = popover.logical_x + popover.logical_width;
    let pop_bottom = popover.logical_y + popover.logical_height;

    let dx = if body_right < popover.logical_x {
        popover.logical_x - body_right
    } else if body.x > pop_right {
        body.x - pop_right
    } else {
        0.0
    };
    let dy = if body_bottom < popover.logical_y {
        popover.logical_y - body_bottom
    } else if body.y > pop_bottom {
        body.y - pop_bottom
    } else {
        0.0
    };
    dx.hypot(dy) <= threshold_px
}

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

/// 待执行的桌面跃出计划：冷启动首次召唤在前端完成挂载与核心 WebP 解码前暂存，
/// 收到 `notify_mascot_ready` 握手（或超时兜底）后再统一显窗并启动抛物线跃出，杜绝隐藏期空播动画。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingSummonPlan {
    pub start_logical_x: f64,
    pub start_logical_y: f64,
    pub target_logical_x: f64,
    pub target_logical_y: f64,
    pub reduced_motion: bool,
    pub generation: u64,
}

/// 召唤请求在状态机内的调度结果：热窗口立即显窗起飞，冷窗口等待前端就绪握手。
#[derive(Debug)]
pub enum SummonDispatch {
    LaunchNow {
        plan: PendingSummonPlan,
        cancel_token: Arc<AtomicBool>,
        state: MascotDesktopStateDto,
    },
    WaitForReady {
        generation: u64,
        state: MascotDesktopStateDto,
    },
}

/// 从已采集的显示器工作区矩形列表中匹配目标坐标所在屏幕，空列表时回退默认工作区。
pub fn resolve_work_area_from_rects(
    rects: &[MascotLogicalRectDto],
    target_x: f64,
    target_y: f64,
) -> MascotLogicalRectDto {
    if target_x.is_finite() && target_y.is_finite() {
        for rect in rects {
            if target_x >= rect.x
                && target_x <= rect.x + rect.width
                && target_y >= rect.y
                && target_y <= rect.y + rect.height
            {
                return *rect;
            }
        }
    }
    if let Some(first) = rects.first() {
        return *first;
    }
    MascotLogicalRectDto {
        x: 0.0,
        y: 0.0,
        width: 1440.0,
        height: 900.0,
    }
}

/// `popover` 隐藏后的 650 ms 挥手告别延迟复位计划（携带代际号支持拖拽/重开时精准取消）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingPopoverRestore {
    pub logical_x: f64,
    pub logical_y: f64,
    pub generation: u64,
}

/// `popover` 移动/缩放事件在 16 ms 节流窗口内的尾沿同步调度决策。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopoverSyncPlan {
    Ignore,
    SyncNow,
    ScheduleTrailing { generation: u64 },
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
    summon_gen: u64,
    popover_sync_gen: u64,
    popover_trailing_sync_pending: bool,
    restore_gen: u64,
    pending_summon: Option<PendingSummonPlan>,
    last_popover_sync_at: Option<Instant>,
    interaction_guard_until: Option<Instant>,
    poller_stop: Option<Arc<AtomicBool>>,
    anim_cancel: Option<Arc<AtomicBool>>,
    near_home_slot: bool,
    last_spawn_origin: Option<(f64, f64)>,
    work_area_cache: Option<(Instant, Vec<MascotLogicalRectDto>)>,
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
            summon_gen: 0,
            popover_sync_gen: 0,
            popover_trailing_sync_pending: false,
            restore_gen: 0,
            pending_summon: None,
            last_popover_sync_at: None,
            interaction_guard_until: None,
            poller_stop: None,
            anim_cancel: None,
            near_home_slot: false,
            last_spawn_origin: None,
            work_area_cache: None,
        }
    }
}

/// 桌面端独立透明桌宠托管管理器。
#[derive(Debug, Default)]
pub struct MascotWindowManager {
    inner: Mutex<MascotInnerState>,
}

impl MascotWindowManager {
    fn dto_from_locked(guard: &MascotInnerState) -> MascotDesktopStateDto {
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

    pub fn snapshot_state(&self) -> MascotDesktopStateDto {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Self::dto_from_locked(&guard)
    }

    /// 登记一次召唤请求：若前端已就绪则立即返回起飞计划，否则暂存待握手计划等待 `notify_mascot_ready`。
    #[allow(clippy::too_many_arguments)]
    pub fn begin_summon_request(
        &self,
        start_logical: (f64, f64),
        target_logical: (f64, f64),
        docked_to_popover: bool,
        dock_edge: Option<MascotDockEdge>,
        reduced_motion: bool,
    ) -> SummonDispatch {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Self::stop_poller_locked(&mut guard);
        let cancel_token = Self::replace_animation_token_locked(&mut guard);
        guard.summon_gen = guard.summon_gen.saturating_add(1);
        guard.restore_gen = guard.restore_gen.saturating_add(1);
        guard.popover_trailing_sync_pending = false;
        let generation = guard.summon_gen;
        guard.active = true;
        guard.docked_to_popover = docked_to_popover;
        guard.dock_edge = dock_edge;
        guard.logical_x = Some(target_logical.0);
        guard.logical_y = Some(target_logical.1);
        guard.pre_dock_pos = Some(target_logical);
        guard.ignore_cursor_active = false;
        guard.near_home_slot = false;
        guard.last_spawn_origin = Some(start_logical);

        let plan = PendingSummonPlan {
            start_logical_x: start_logical.0,
            start_logical_y: start_logical.1,
            target_logical_x: target_logical.0,
            target_logical_y: target_logical.1,
            reduced_motion,
            generation,
        };
        let state = Self::dto_from_locked(&guard);

        if guard.ready {
            guard.pending_summon = None;
            SummonDispatch::LaunchNow {
                plan,
                cancel_token,
                state,
            }
        } else {
            guard.pending_summon = Some(plan);
            SummonDispatch::WaitForReady { generation, state }
        }
    }

    /// 记录前端挂载与核心 WebP 解码完成；若存在待起飞召唤则原子认领计划并签发新的动画取消令牌。
    pub fn mark_ready_and_take_pending(
        &self,
    ) -> (
        MascotDesktopStateDto,
        Option<(PendingSummonPlan, Arc<AtomicBool>)>,
    ) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.ready = true;
        let launched = if guard.active {
            guard.pending_summon.take().map(|plan| {
                let cancel_token = Self::replace_animation_token_locked(&mut guard);
                (plan, cancel_token)
            })
        } else {
            guard.pending_summon = None;
            None
        };
        let snapshot = Self::dto_from_locked(&guard);
        (snapshot, launched)
    }

    /// 超时兜底认领：仅当本次召唤代际尚未被正常握手消费且仍处于激活态时放行显窗起飞。
    pub fn claim_ready_fallback(
        &self,
        generation: u64,
    ) -> Option<(PendingSummonPlan, Arc<AtomicBool>, MascotDesktopStateDto)> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !guard.active {
            return None;
        }
        let matches = guard
            .pending_summon
            .is_some_and(|plan| plan.generation == generation);
        if !matches {
            return None;
        }
        let plan = guard.pending_summon.take()?;
        let cancel_token = Self::replace_animation_token_locked(&mut guard);
        let state = Self::dto_from_locked(&guard);
        Some((plan, cancel_token, state))
    }

    /// 召回桌宠前原子清理待握手召唤计划、停止命中轮询并递增代际，防止滞后回调反向拉起窗口。
    pub fn begin_recall(&self) -> (MascotDesktopStateDto, Arc<AtomicBool>) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Self::stop_poller_locked(&mut guard);
        let cancel_token = Self::replace_animation_token_locked(&mut guard);
        guard.summon_gen = guard.summon_gen.saturating_add(1);
        guard.restore_gen = guard.restore_gen.saturating_add(1);
        guard.popover_trailing_sync_pending = false;
        guard.pending_summon = None;
        guard.active = false;
        guard.docked_to_popover = false;
        guard.dock_edge = None;
        guard.dragging = false;
        guard.near_home_slot = false;
        (Self::dto_from_locked(&guard), cancel_token)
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

    pub fn hit_regions_snapshot(&self) -> Vec<MascotHitRectDto> {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.hit_regions.clone()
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
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if cursor_in_hit_regions {
            guard.interaction_guard_until = Some(now + INTERACTION_FOCUS_GUARD);
            return true;
        }
        guard
            .interaction_guard_until
            .is_some_and(|until| now < until)
    }

    /// 规划 `popover` 几何变化同步：超过 16 ms 立即直写，节流窗内合并调度单次 20 ms 尾沿补齐，杜绝拖拽末帧丢失。
    pub fn plan_popover_geometry_sync(&self, now: Instant) -> PopoverSyncPlan {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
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
    }

    /// 认领已排队的尾沿同步任务；若已被更新的前沿同步、拖拽或隐藏取消则返回 `false`。
    pub fn claim_trailing_popover_sync(&self, now: Instant) -> bool {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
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
    }

    /// 在 `popover` 隐藏时生成带代际号的 650 ms 复位计划（期间保留当前物理坐标，避免挥手期拖拽瞬移）。
    pub fn plan_popover_hidden_restore(
        &self,
    ) -> (Option<PendingPopoverRestore>, MascotDesktopStateDto) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let was_docked = guard.docked_to_popover;
        guard.docked_to_popover = false;
        guard.dock_edge = None;
        guard.popover_trailing_sync_pending = false;
        guard.restore_gen = guard.restore_gen.saturating_add(1);
        let restore = if was_docked {
            guard.pre_dock_pos.map(|(x, y)| PendingPopoverRestore {
                logical_x: x,
                logical_y: y,
                generation: guard.restore_gen,
            })
        } else {
            None
        };
        (restore, Self::dto_from_locked(&guard))
    }

    /// 650 ms 挥手告别到期后校验代际号，仅当期间未被抓取、移动、重开悬浮窗或召回时放行复位并更新坐标。
    pub fn claim_popover_hidden_restore(
        &self,
        plan: PendingPopoverRestore,
    ) -> Option<MascotDesktopStateDto> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.restore_gen != plan.generation
            || !guard.active
            || guard.docked_to_popover
            || guard.dragging
        {
            return None;
        }
        guard.logical_x = Some(plan.logical_x);
        guard.logical_y = Some(plan.logical_y);
        Some(Self::dto_from_locked(&guard))
    }

    /// 显式使挂起的 `PopoverHidden` 延迟复位任务失效。
    #[cfg(test)]
    pub fn cancel_pending_restore(&self) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.restore_gen = guard.restore_gen.saturating_add(1);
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
        guard.summon_gen = guard.summon_gen.saturating_add(1);
        guard.restore_gen = guard.restore_gen.saturating_add(1);
        guard.popover_trailing_sync_pending = false;
        guard.pending_summon = None;
        guard.active = false;
        guard.ready = false;
        guard.docked_to_popover = false;
        guard.dock_edge = None;
        guard.dragging = false;
        guard.ignore_cursor_active = false;
        guard.near_home_slot = false;
        guard.pre_dock_pos = None;
        guard.interaction_guard_until = None;
        guard.work_area_cache = None;
        Self::dto_from_locked(&guard)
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
    resolve_work_area_for_point_inner(app, target_x, target_y, false)
}

#[cfg(desktop)]
fn resolve_work_area_for_point_inner(
    app: &AppHandle,
    target_x: f64,
    target_y: f64,
    force_refresh: bool,
) -> MascotLogicalRectDto {
    let now = Instant::now();
    if !force_refresh && let Some(mgr) = app.try_state::<MascotWindowManager>() {
        let guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((cached_at, rects)) = &guard.work_area_cache
            && now.saturating_duration_since(*cached_at) < WORK_AREA_CACHE_TTL
        {
            return resolve_work_area_from_rects(rects, target_x, target_y);
        }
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
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.work_area_cache = Some((now, rects.clone()));
    }

    resolve_work_area_from_rects(&rects, target_x, target_y)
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
        let dock = resolve_anchor_recommended_dock(
            popover,
            work_area,
            guard.dock_popover_enabled,
            guard.docked_to_popover,
        );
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

/// 主窗就绪后的后台非阻塞隐藏预热：在非纯净监听模式下静默创建隐藏的 `mascot` `WebView`，
/// 消除首次点击召唤时的 `WebView` 进程冷启延迟；隐藏态下前端保持零定时器休眠。
#[cfg(desktop)]
pub fn schedule_mascot_prewarm(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(MASCOT_PREWARM_DELAY).await;
        let is_pure_monitor = app
            .try_state::<StudioState>()
            .is_some_and(|st| st.snapshot().is_ok_and(|s| s.preferences.pure_monitor_mode));
        if is_pure_monitor || app.get_webview_window(MASCOT_WINDOW_LABEL).is_some() {
            return;
        }
        let app_for_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            let pure_now = app_for_main
                .try_state::<StudioState>()
                .is_some_and(|st| st.snapshot().is_ok_and(|s| s.preferences.pure_monitor_mode));
            if !pure_now
                && app_for_main
                    .get_webview_window(MASCOT_WINDOW_LABEL)
                    .is_none()
            {
                let _ = ensure_mascot_window(&app_for_main);
            }
        });
    });
}

/// 统一执行「显窗 -> 通知前端双 rAF 入场 -> 抛物线飞出 -> 落地启轮询」闭环，
/// 确保冷启动首次召唤与后续热召唤经历 100% 相同的帧时序，零闪现、零动画丢失。
#[cfg(desktop)]
fn begin_visible_summon_flight(
    app: &AppHandle,
    window: &WebviewWindow,
    plan: PendingSummonPlan,
    cancel: Arc<AtomicBool>,
    state: &MascotDesktopStateDto,
) {
    if is_wayland_session() || plan.reduced_motion {
        let _ = window.set_position(LogicalPosition::new(
            plan.target_logical_x,
            plan.target_logical_y,
        ));
    } else {
        let _ = window.set_position(LogicalPosition::new(
            plan.start_logical_x,
            plan.start_logical_y,
        ));
    }

    let _ = window.set_ignore_cursor_events(false);
    let _ = window.set_always_on_top(true);
    let _ = window.show();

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

    // 约 352 ms（60 Hz）平滑抛物线跃出动画（Wayland 或 reducedMotion 下直接温和显现）
    if !is_wayland_session() && !plan.reduced_motion {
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
    } else {
        start_cursor_hit_test_poller(app);
        emit_transition_phase(app, "landed", None, plan.reduced_motion);
    }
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

    // 召唤入口刷新一次显示器工作区缓存，后续高频拖拽/漫步复用该缓存避免同步系统调用。
    let work_area = resolve_work_area_for_point_inner(
        app,
        main_anchor.logical_x + main_anchor.logical_width * 0.5,
        main_anchor.logical_y + main_anchor.logical_height * 0.5,
        true,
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

    let Some(mgr) = app.try_state::<MascotWindowManager>() else {
        return Ok(MascotDesktopStateDto::default());
    };
    mgr.mark_interaction_guard(Instant::now());

    match mgr.begin_summon_request(
        (start_logical_x, start_logical_y),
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
            // 预先把隐藏窗口停泊在起跳坐标，待前端完成挂载与核心 WebP 解码后通过 notify_mascot_ready 显窗起飞。
            if is_wayland_session() || reduced_motion {
                let _ = window.set_position(LogicalPosition::new(target_x, target_y));
            } else {
                let _ = window.set_position(LogicalPosition::new(start_logical_x, start_logical_y));
            }
            emit_mascot_state(app, &state);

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

            Ok(state)
        }
    }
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

    let (next_state, anim_cancel) = app.try_state::<MascotWindowManager>().map_or(
        (MascotDesktopStateDto::default(), None),
        |mgr| {
            mgr.mark_interaction_guard(Instant::now());
            let (dto, token) = mgr.begin_recall();
            (dto, Some(token))
        },
    );

    emit_mascot_state(app, &next_state);

    if let Some(window) = app.get_webview_window(MASCOT_WINDOW_LABEL) {
        let is_currently_visible = window.is_visible().unwrap_or(false);
        let home_target =
            compute_home_slot_window_origin(main_anchor, MASCOT_WINDOW_SIZE).or(last_origin);
        if is_currently_visible
            && !is_wayland_session()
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

    // 预热态就绪：仅通知 ready=true，保持窗口隐藏零干扰
    emit_mascot_state(app, &state);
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
            guard.popover_trailing_sync_pending = false;
            guard.restore_gen = guard.restore_gen.saturating_add(1);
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
    mgr.mark_interaction_guard(Instant::now());
    let state = {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.dock_popover_enabled = dock_popover;
        if !dock_popover {
            guard.docked_to_popover = false;
            guard.dock_edge = None;
            guard.popover_trailing_sync_pending = false;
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
    } else {
        broadcast_anchor_event(app, MascotAnchorReason::Sync);
    }
    state
}

#[cfg(desktop)]
fn raise_mascot_above_popover(win: &WebviewWindow) {
    // 两个 always_on_top 窗口同处 macOS layer=5 时，后聚焦的 popover 会压住桌宠指尖；
    // 通过重申 always_on_top 仅提升 z-order 而不抢夺焦点，让米娅手指自然搭在玻璃边框之上。
    let _ = win.set_always_on_top(false);
    let _ = win.set_always_on_top(true);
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
                if !is_wayland_session()
                    && let Some(win) = app.get_webview_window(MASCOT_WINDOW_LABEL)
                {
                    let _ = win.set_position(LogicalPosition::new(pose.logical_x, pose.logical_y));
                    raise_mascot_above_popover(&win);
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
                tokio::time::sleep(Duration::from_millis(650)).await;
                if let Some(manager) = app_clone.try_state::<MascotWindowManager>()
                    && let Some(restored_state) = manager.claim_popover_hidden_restore(plan)
                {
                    let _ = win.set_position(LogicalPosition::new(plan.logical_x, plan.logical_y));
                    emit_mascot_state(&app_clone, &restored_state);
                }
            });
        }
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

    let updated_state = {
        let mut guard = mgr
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !guard.active || !guard.docked_to_popover || guard.dragging {
            return;
        }
        guard.dock_edge = Some(pose.edge);
        guard.logical_x = Some(pose.logical_x);
        guard.logical_y = Some(pose.logical_y);
        MascotWindowManager::dto_from_locked(&guard)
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
        PopoverSyncPlan::SyncNow => {
            sync_mascot_to_popover_now(app);
        }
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

/// 供 `tray.rs` 在 `popover` 收到 `Focused(false)` 时查询：
/// 若 `mascot` 已获焦点、处于 450 ms 交互保护窗内，或当前光标正落在可见 `mascot` 的命中区内，严禁误关 `popover`！
#[cfg(desktop)]
pub fn is_mascot_protecting_popover_focus(app: &AppHandle) -> bool {
    let now = Instant::now();
    let mascot_win = app.get_webview_window(MASCOT_WINDOW_LABEL);
    let mascot_focused = mascot_win
        .as_ref()
        .is_some_and(|w| w.is_focused().unwrap_or(false));
    if mascot_focused {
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

        // 1. Windows 底部任务栏 / 低位浮窗：顶部留白充足（y=360 - 25 = 335 >= 248）-> TopPeek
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
        assert!((top_pose.logical_x - (low_popover.logical_x + 50.0)).abs() < 1e-6);
        assert!(
            (top_pose.logical_y - (low_popover.logical_y - TOP_PEEK_VERTICAL_OFFSET_PX)).abs()
                < 1e-6
        );
        // 前臂基线落于顶边玻璃倒角 +3.90 px，指尖 +5.22 px，零遮挡 12 px 内标题栏与按钮
        let top_forearm_world_y = top_pose.logical_y + TOP_FOREARM_SEAM_LOCAL_Y;
        let top_fingertip_world_y = top_pose.logical_y + TOP_FINGERTIP_LOCAL_Y;
        assert!(top_forearm_world_y >= low_popover.logical_y);
        assert!(top_forearm_world_y - low_popover.logical_y <= 5.0);
        assert!(top_fingertip_world_y - low_popover.logical_y <= 6.0);

        // 2. macOS 顶部菜单栏贴顶（y=32, clearance=7 < 248），左侧宽裕 -> LeftPeek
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
        assert!(
            (left_pose.logical_x - (mac_top_popover.logical_x - LEFT_PEEK_HORIZONTAL_OFFSET_PX))
                .abs()
                < 1e-6
        );
        // 垂直贴墙切线紧贴 popover 左外边框（+0.32 px），指尖仅搭沿 +5.14 px（远小于 14 px 内边距）
        let left_seam_world_x = left_pose.logical_x + SIDE_WALL_SEAM_LOCAL_X;
        let left_tip_world_x = left_pose.logical_x + SIDE_FINGERTIP_LOCAL_X;
        assert!((left_seam_world_x - mac_top_popover.logical_x).abs() < 1.0);
        assert!(left_tip_world_x - mac_top_popover.logical_x >= 4.0);
        assert!(left_tip_world_x - mac_top_popover.logical_x <= 6.0);

        // 3. 贴左上角（顶部与左侧均空间不足，右侧充裕）-> RightPeek 面向左精确镜像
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
        let pop_right = top_left_popover.logical_x + top_left_popover.logical_width;
        assert!(
            (right_pose.logical_x - (pop_right - RIGHT_PEEK_HORIZONTAL_OFFSET_PX)).abs() < 1e-6
        );
        let mirrored_seam_local_x = MASCOT_WINDOW_SIZE.0 - SIDE_WALL_SEAM_LOCAL_X;
        let mirrored_tip_local_x = MASCOT_WINDOW_SIZE.0 - SIDE_FINGERTIP_LOCAL_X;
        let right_seam_world_x = right_pose.logical_x + mirrored_seam_local_x;
        let right_tip_world_x = right_pose.logical_x + mirrored_tip_local_x;
        assert!((pop_right - right_seam_world_x).abs() < 1.0);
        assert!(pop_right - right_tip_world_x >= 4.0);
        assert!(pop_right - right_tip_world_x <= 6.0);

        // 4. 极端窄屏（顶部/左侧/右侧均不足）-> BottomPeek 兜底，头顶位于底边下方，不遮挡橙色主按钮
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
        let pop_bottom = tight_popover.logical_y + tight_popover.logical_height;
        assert!(bottom_pose.logical_y + BOTTOM_HEAD_TOP_LOCAL_Y > pop_bottom);
    }

    #[test]
    fn dock_clearance_thresholds_fall_through_instead_of_clamping_onto_popover() {
        let work_area = MascotLogicalRectDto {
            x: 0.0,
            y: 25.0,
            width: 1440.0,
            height: 875.0,
        };
        // 顶部净空 200 px < 248 px：绝不选 TopPeek 后被 clamp 压到标题栏上，而是优雅降级到 LeftPeek
        let mid_top_popover = WindowAnchorRectDto {
            visible: true,
            logical_x: 600.0,
            logical_y: 225.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 2.0,
        };
        let pose1 = compute_popover_dock_pose(mid_top_popover, work_area, MASCOT_WINDOW_SIZE);
        assert_eq!(pose1.edge, MascotDockEdge::LeftPeek);
        assert!(
            (pose1.logical_x - (mid_top_popover.logical_x - LEFT_PEEK_HORIZONTAL_OFFSET_PX)).abs()
                < 1e-6
        );

        // 左侧净空 150 px < 184 px：绝不选 LeftPeek 后被 clamp 挤进副板内部，而是优雅切换到 RightPeek
        let near_left_popover = WindowAnchorRectDto {
            visible: true,
            logical_x: 150.0,
            logical_y: 40.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 2.0,
        };
        let pose2 = compute_popover_dock_pose(near_left_popover, work_area, MASCOT_WINDOW_SIZE);
        assert_eq!(pose2.edge, MascotDockEdge::RightPeek);
        assert!(
            (pose2.logical_x
                - (near_left_popover.logical_x + near_left_popover.logical_width
                    - RIGHT_PEEK_HORIZONTAL_OFFSET_PX))
                .abs()
                < 1e-6
        );

        // 负坐标副屏下左右对称停靠同样无偏移
        let neg_work_area = MascotLogicalRectDto {
            x: -1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        let neg_popover = WindowAnchorRectDto {
            visible: true,
            logical_x: -420.0,
            logical_y: 30.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 1.0,
        };
        let neg_pose = compute_popover_dock_pose(neg_popover, neg_work_area, MASCOT_WINDOW_SIZE);
        assert_eq!(neg_pose.edge, MascotDockEdge::LeftPeek);
        assert!(
            (neg_pose.logical_x - (neg_popover.logical_x - LEFT_PEEK_HORIZONTAL_OFFSET_PX)).abs()
                < 1e-6
        );
    }

    #[test]
    fn popover_magnet_uses_character_body_rect_and_respects_72px_threshold() {
        let popover = WindowAnchorRectDto {
            visible: true,
            logical_x: 1000.0,
            logical_y: 100.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 2.0,
        };
        // 角色实体右缘 = x + 38 + 184 = x + 222
        let near = MascotLogicalRectDto {
            x: 720.0, // body right = 942 => dx = 58 <= 72
            y: 150.0,
            width: 260.0,
            height: 280.0,
        };
        let far_only_window_padding_near = MascotLogicalRectDto {
            x: 680.0, // outer window right = 940 (dx=60), but body right = 902 => dx = 98 > 72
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
            far_only_window_padding_near,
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
    fn interaction_guard_protects_popover_focus_window_and_cursor_hit_race() {
        let mgr = MascotWindowManager::default();
        let t0 = Instant::now();
        assert!(!mgr.is_within_interaction_guard(t0));
        mgr.mark_interaction_guard(t0);
        assert!(mgr.is_within_interaction_guard(t0 + Duration::from_millis(400)));
        assert!(!mgr.is_within_interaction_guard(t0 + Duration::from_millis(500)));

        // 模拟 macOS AppKit 失焦竞态：mascot 尚未获焦，但物理光标已落在 mascot 命中区内（2× Retina）
        let regions = default_hit_regions();
        assert!(is_cursor_in_mascot_hit_regions(
            (2000.0 + 130.0 * 2.0, 400.0 + 180.0 * 2.0),
            (2000, 400),
            2.0,
            &regions,
        ));
        assert!(!is_cursor_in_mascot_hit_regions(
            (2000.0 + 240.0 * 2.0, 400.0 + 180.0 * 2.0),
            (2000, 400),
            2.0,
            &regions,
        ));

        let t1 = t0 + Duration::from_secs(2);
        assert!(!mgr.is_protecting_popover_focus(false, false, t1));
        assert!(mgr.is_protecting_popover_focus(false, true, t1));
        // 光标命中同时刷新了 450 ms 保护窗，紧随其后的二次失焦检查依然受保护
        assert!(mgr.is_protecting_popover_focus(false, false, t1 + Duration::from_millis(200)));
        assert!(!mgr.is_protecting_popover_focus(false, false, t1 + Duration::from_millis(500)));
    }

    #[test]
    fn anchor_recommended_dock_is_none_when_mascot_detached_from_visible_popover() {
        let work_area = MascotLogicalRectDto {
            x: 0.0,
            y: 25.0,
            width: 1440.0,
            height: 875.0,
        };
        let popover = WindowAnchorRectDto {
            visible: true,
            logical_x: 1060.0,
            logical_y: 32.0,
            logical_width: 360.0,
            logical_height: 520.0,
            scale_factor: 2.0,
        };
        // 拖离副板后 docked_to_popover=false，即使 popover 仍可见也绝不广播 recommended_dock
        assert!(resolve_anchor_recommended_dock(popover, work_area, true, false).is_none());
        // 仅当真实停靠且允许停靠时返回停靠位姿
        let docked = resolve_anchor_recommended_dock(popover, work_area, true, true);
        assert_eq!(docked.map(|p| p.edge), Some(MascotDockEdge::LeftPeek));
        assert!(resolve_anchor_recommended_dock(popover, work_area, false, true).is_none());
    }

    #[test]
    fn popover_geometry_sync_coalesces_trailing_edge_frames() {
        let mgr = MascotWindowManager::default();
        let t0 = Instant::now();
        {
            let mut guard = mgr
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.active = true;
            guard.docked_to_popover = true;
        }
        assert_eq!(mgr.plan_popover_geometry_sync(t0), PopoverSyncPlan::SyncNow);
        // 5 ms 后的快速移动落入 16 ms 节流窗 -> 调度单次尾沿同步
        assert!(matches!(
            mgr.plan_popover_geometry_sync(t0 + Duration::from_millis(5)),
            PopoverSyncPlan::ScheduleTrailing { .. }
        ));
        // 10 ms 后的再次移动已合并至同一个尾沿任务 -> 不重复派生任务
        assert_eq!(
            mgr.plan_popover_geometry_sync(t0 + Duration::from_millis(10)),
            PopoverSyncPlan::Ignore
        );
        // 尾沿任务到期认领一次并自动清零待办
        assert!(mgr.claim_trailing_popover_sync(t0 + Duration::from_millis(25)));
        assert!(!mgr.claim_trailing_popover_sync(t0 + Duration::from_millis(26)));
    }

    #[test]
    fn popover_hidden_restore_preserves_pos_during_goodbye_and_cancels_on_grab_or_reopen() {
        let mgr = MascotWindowManager::default();
        {
            let mut guard = mgr
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.active = true;
            guard.docked_to_popover = true;
            guard.dock_edge = Some(MascotDockEdge::LeftPeek);
            guard.pre_dock_pos = Some((120.0, 560.0));
            guard.logical_x = Some(876.0);
            guard.logical_y = Some(50.0);
        }

        // 隐藏副板瞬间保留当前物理坐标 (876, 50)，避免 650 ms 挥手期内拖拽瞬移
        let (plan, state_after_hide) = mgr.plan_popover_hidden_restore();
        assert!(!state_after_hide.docked_to_popover);
        assert_eq!(state_after_hide.logical_x, Some(876.0));
        assert_eq!(state_after_hide.logical_y, Some(50.0));
        let restore_plan = plan.expect("停靠态隐藏应生成延迟复位计划");
        assert!((restore_plan.logical_x - 120.0).abs() < 1e-6);
        assert!((restore_plan.logical_y - 560.0).abs() < 1e-6);

        // 若期间发生拖拽 / 重开 / 显式移动（递增 restore_gen），滞后复位必须静默取消
        mgr.cancel_pending_restore();
        assert!(mgr.claim_popover_hidden_restore(restore_plan).is_none());

        // 未被打断时正常放行复位并写回目标坐标
        {
            let mut guard = mgr
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.docked_to_popover = true;
            guard.logical_x = Some(876.0);
            guard.logical_y = Some(50.0);
        }
        let (plan2, _) = mgr.plan_popover_hidden_restore();
        let restore_plan2 = plan2.expect("第二次停靠隐藏应生成新代际复位计划");
        let restored = mgr
            .claim_popover_hidden_restore(restore_plan2)
            .expect("未被打断的延迟复位应放行");
        assert_eq!(restored.logical_x, Some(120.0));
        assert_eq!(restored.logical_y, Some(560.0));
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

    #[test]
    fn cold_start_summon_waits_for_ready_handshake_and_disarms_stale_fallback() {
        let mgr = MascotWindowManager::default();

        // 首次冷启动召唤（ready=false）：必须暂存计划等待前端就绪，绝不提前起飞
        let dispatch = mgr.begin_summon_request((120.0, 520.0), (880.0, 620.0), false, None, false);
        let generation = match dispatch {
            SummonDispatch::WaitForReady { generation, state } => {
                assert!(state.active);
                assert!(!state.ready);
                generation
            }
            SummonDispatch::LaunchNow { .. } => {
                panic!("冷启动未就绪前不应立即起飞");
            }
        };

        // 前端完成挂载与核心 WebP 解码后回报 notify_mascot_ready -> 原子认领待起飞计划
        let (ready_state, launched) = mgr.mark_ready_and_take_pending();
        assert!(ready_state.active);
        assert!(ready_state.ready);
        let (plan, cancel_token) = launched.expect("冷启动握手应原子释放待起飞计划");
        assert_eq!(plan.generation, generation);
        assert!((plan.start_logical_x - 120.0).abs() < 1e-6);
        assert!((plan.target_logical_x - 880.0).abs() < 1e-6);
        assert!(!cancel_token.load(Ordering::SeqCst));

        // 兜底定时器滞后唤醒时发现已被正常握手消费，绝不重复触发显窗与动画
        assert!(mgr.claim_ready_fallback(generation).is_none());

        // 召回后再次召唤（热窗口 ready=true）直接进入与冷启动一致的起飞路径
        let (recalled, _) = mgr.begin_recall();
        assert!(!recalled.active);
        assert!(recalled.ready);
        assert!(cancel_token.load(Ordering::SeqCst));

        let second = mgr.begin_summon_request((140.0, 540.0), (900.0, 620.0), false, None, false);
        assert!(matches!(second, SummonDispatch::LaunchNow { .. }));
    }

    #[test]
    fn recall_before_ready_cancels_pending_summon_and_prevents_ghost_show() {
        let mgr = MascotWindowManager::default();
        let generation =
            match mgr.begin_summon_request((100.0, 500.0), (860.0, 620.0), false, None, false) {
                SummonDispatch::WaitForReady { generation, .. } => generation,
                SummonDispatch::LaunchNow { .. } => panic!("未就绪时必须等待握手"),
            };

        // 用户在 WebView 加载完成前主动召回 -> 清理待起飞计划
        let (recalled, _) = mgr.begin_recall();
        assert!(!recalled.active);

        // 滞后的前端 ready 回调仅标记 ready=true，绝不弹出窗口
        let (after_ready, launched) = mgr.mark_ready_and_take_pending();
        assert!(after_ready.ready);
        assert!(!after_ready.active);
        assert!(launched.is_none());

        // 兜底定时器同样失效
        assert!(mgr.claim_ready_fallback(generation).is_none());
    }

    #[test]
    fn prewarmed_hidden_window_marks_ready_without_launching_and_accelerates_first_summon() {
        let mgr = MascotWindowManager::default();

        // 隐藏预热窗口就绪时 active=false，仅置 ready=true 不触发显窗起飞
        let (prewarm_state, launched) = mgr.mark_ready_and_take_pending();
        assert!(prewarm_state.ready);
        assert!(!prewarm_state.active);
        assert!(launched.is_none());

        // 首次点击召唤即命中热窗口路径，零冷启等待
        let first_click =
            mgr.begin_summon_request((120.0, 520.0), (880.0, 620.0), false, None, false);
        match first_click {
            SummonDispatch::LaunchNow { plan, state, .. } => {
                assert!(state.active);
                assert!(state.ready);
                assert!((plan.target_logical_x - 880.0).abs() < 1e-6);
            }
            SummonDispatch::WaitForReady { .. } => {
                panic!("已预热窗口首次召唤不应再次进入等待态");
            }
        }
    }

    #[test]
    fn ready_fallback_claims_pending_plan_once_when_frontend_handshake_times_out() {
        let mgr = MascotWindowManager::default();
        let generation =
            match mgr.begin_summon_request((100.0, 500.0), (860.0, 620.0), false, None, true) {
                SummonDispatch::WaitForReady { generation, .. } => generation,
                SummonDispatch::LaunchNow { .. } => panic!("未就绪时必须等待握手"),
            };

        // 过期代际不命中
        assert!(mgr.claim_ready_fallback(generation + 99).is_none());

        // 匹配代际可且仅可认领一次
        let (plan, _, state) = mgr
            .claim_ready_fallback(generation)
            .expect("匹配代际兜底应放行显窗");
        assert!(plan.reduced_motion);
        assert!(state.active);
        assert!(mgr.claim_ready_fallback(generation).is_none());

        // 兜底之后迟到的 notify_mascot_ready 不重复起飞
        let (late_state, late_launch) = mgr.mark_ready_and_take_pending();
        assert!(late_state.ready);
        assert!(late_launch.is_none());
    }

    #[test]
    fn resolve_work_area_from_rects_matches_secondary_negative_display_and_fallback() {
        let primary = MascotLogicalRectDto {
            x: 0.0,
            y: 25.0,
            width: 1440.0,
            height: 875.0,
        };
        let left_secondary = MascotLogicalRectDto {
            x: -1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        let rects = [primary, left_secondary];

        assert_eq!(
            resolve_work_area_from_rects(&rects, -500.0, 400.0),
            left_secondary
        );
        assert_eq!(resolve_work_area_from_rects(&rects, 720.0, 400.0), primary);
        // 越界坐标回退到主屏
        assert_eq!(
            resolve_work_area_from_rects(&rects, 9999.0, 9999.0),
            primary
        );
        // 空列表回退默认安全尺寸
        let fallback = resolve_work_area_from_rects(&[], 0.0, 0.0);
        assert!((fallback.width - 1440.0).abs() < 1e-6);
        assert!((fallback.height - 900.0).abs() < 1e-6);
    }
}
