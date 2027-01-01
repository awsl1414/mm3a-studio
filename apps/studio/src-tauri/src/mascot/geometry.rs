//! 桌面桌宠纯几何计算：精灵切线常量、四边停靠求解器、抛物线轨迹、工作区钳位与磁吸判定。

use super::{
    MASCOT_WINDOW_SIZE, MascotDockEdge, MascotLogicalRectDto, MascotSpawnAnchorDto,
    PopoverDockPoseDto, WindowAnchorRectDto,
};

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

    let (edge, raw_x, raw_y, facing) = if top_clearance >= top_offset {
        (
            MascotDockEdge::TopPeek,
            popover.logical_x + (popover.logical_width - mascot_size.0) * 0.5,
            popover.logical_y - top_offset,
            "right",
        )
    } else if left_clearance >= side_clearance_min {
        (
            MascotDockEdge::LeftPeek,
            popover.logical_x - left_offset,
            popover.logical_y + SIDE_PEEK_VERTICAL_OFFSET_PX,
            "right",
        )
    } else if right_clearance >= side_clearance_min {
        (
            MascotDockEdge::RightPeek,
            popover_right - right_offset,
            popover.logical_y + SIDE_PEEK_VERTICAL_OFFSET_PX,
            "left",
        )
    } else {
        (
            MascotDockEdge::BottomPeek,
            popover.logical_x + (popover.logical_width - mascot_size.0) * 0.5,
            popover.logical_y + popover.logical_height - BOTTOM_PEEK_VERTICAL_OFFSET_PX,
            "right",
        )
    };
    let (logical_x, logical_y) =
        clamp_logical_to_work_area(raw_x, raw_y, mascot_size.0, mascot_size.1, work_area);
    PopoverDockPoseDto {
        edge,
        logical_x,
        logical_y,
        facing,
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

    let dx = (popover.logical_x - body_right)
        .max(body.x - pop_right)
        .max(0.0);
    let dy = (popover.logical_y - body_bottom)
        .max(body.y - pop_bottom)
        .max(0.0);
    dx.hypot(dy) <= threshold_px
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
    rects.first().copied().unwrap_or(MascotLogicalRectDto {
        x: 0.0,
        y: 0.0,
        width: 1440.0,
        height: 900.0,
    })
}
