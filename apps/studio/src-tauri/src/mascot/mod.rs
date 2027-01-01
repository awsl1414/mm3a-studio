//! 桌面端第 3 独立透明桌宠窗口（`mascot`）生命周期、零 `unsafe` 透明区穿透与托盘悬浮窗停靠联动。
//!
//! 关键不变量：
//! 1. 严禁对 `mascot` 窗口施加 macOS `liquid_glass`（`NSGlassEffectView`），保持纯 Alpha 透明且 `shadow(false)`；
//! 2. 全模块零 `unsafe`、零 `unwrap()`/`expect()`；透明区穿透依赖前端上报 `HitRect` + 30 Hz 光标命中边缘翻转；
//! 3. `pureMonitorMode == true`、主窗 `AllowClose`、托盘 `ExitApp` 与应用退出时均显式销毁 `mascot` 窗口并停任务，杜绝僵尸进程；
//! 4. `popover` 移动时在 Rust 侧以 16 ms 节流直写 `mascot` 坐标，零 JS 往返延迟；点击 `mascot` 时保护 `popover` 不被失焦误关。

mod anchor;
#[cfg(desktop)]
mod drag;
mod geometry;
mod hit_test;
#[cfg(desktop)]
mod lifecycle;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[cfg(desktop)]
pub use anchor::{on_popover_focused, on_popover_geometry_changed, on_popover_visibility_changed};
#[cfg(desktop)]
pub use drag::{move_desktop_mascot, set_mascot_dock_preference, set_mascot_drag_state};
#[cfg(test)]
pub use geometry::{
    BOTTOM_HEAD_TOP_LOCAL_Y, HOME_SLOT_MAGNET_DISTANCE_PX, LEFT_PEEK_HORIZONTAL_OFFSET_PX,
    POPOVER_MAGNET_DISTANCE_PX, RIGHT_PEEK_HORIZONTAL_OFFSET_PX, SIDE_FINGERTIP_LOCAL_X,
    SIDE_WALL_SEAM_LOCAL_X, TOP_FINGERTIP_LOCAL_Y, TOP_FOREARM_SEAM_LOCAL_Y,
    TOP_PEEK_VERTICAL_OFFSET_PX, compute_main_home_slot_center, compute_parabolic_arc_point,
    compute_popover_dock_pose, compute_spawn_physical_origin, is_within_home_slot_magnet,
    is_within_popover_magnet, resolve_anchor_recommended_dock, resolve_work_area_from_rects,
};
pub use hit_test::default_hit_regions;
#[cfg(test)]
pub use hit_test::{is_cursor_in_mascot_hit_regions, point_in_hit_regions};
#[cfg(desktop)]
pub use hit_test::{is_mascot_protecting_popover_focus, set_mascot_hit_regions};
#[cfg(desktop)]
pub use lifecycle::{
    destroy_mascot_window, get_desktop_mascot_state, notify_mascot_ready, recall_desktop_mascot,
    schedule_mascot_prewarm, summon_desktop_mascot, sync_mascot_window_locale,
};

#[cfg(desktop)]
use crate::tray::is_wayland_session;

#[cfg(not(desktop))]
pub(super) fn is_wayland_session() -> bool {
    false
}

pub const MASCOT_WINDOW_LABEL: &str = "mascot";
pub const MASCOT_WINDOW_SIZE: (f64, f64) = (260.0, 280.0);
#[cfg(desktop)]
pub const MASCOT_COMPACT_WAYLAND_SIZE: (f64, f64) = (176.0, 196.0);

pub const MASCOT_ANCHOR_EVENT: &str = "mm3a://mascot-anchor";
pub const MASCOT_COMMAND_EVENT: &str = "mm3a://mascot-command";
pub const MASCOT_STATE_EVENT: &str = "mm3a://mascot-state";
pub const MASCOT_TRANSITION_PHASE_EVENT: &str = "mascot://transition-phase";
pub const MASCOT_NEAR_HOME_SLOT_EVENT: &str = "mascot://near-home-slot";

pub(super) const INTERACTION_FOCUS_GUARD: Duration = Duration::from_millis(450);

/// macOS/Windows/Linux X11 透明桌宠窗口开关；Wayland 下保留紧致无框模式以规避无合成器黑底。
#[cfg(desktop)]
pub const fn mascot_window_transparent() -> bool {
    !cfg!(target_os = "linux")
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MascotLogicalRectDto {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MascotHitRectDto {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[allow(clippy::enum_variant_names)]
pub enum MascotDockEdge {
    TopPeek,
    LeftPeek,
    RightPeek,
    BottomPeek,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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

#[cfg(feature = "dto-schema")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PopoverDockFacing {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PopoverDockPoseDto {
    pub edge: MascotDockEdge,
    pub logical_x: f64,
    pub logical_y: f64,
    #[cfg_attr(feature = "dto-schema", schemars(with = "PopoverDockFacing"))]
    pub facing: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MascotAnchorEventDto {
    pub seq: u64,
    pub reason: MascotAnchorReason,
    pub popover: WindowAnchorRectDto,
    pub main: WindowAnchorRectDto,
    pub work_area: MascotLogicalRectDto,
    pub recommended_dock: Option<PopoverDockPoseDto>,
}

#[cfg(feature = "dto-schema")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MascotCommandAction {
    HopOut,
    ReturnHome,
    SyncPose,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MascotCommandEventDto {
    #[cfg_attr(feature = "dto-schema", schemars(with = "MascotCommandAction"))]
    pub action: &'static str,
    pub target_logical_x: Option<f64>,
    pub target_logical_y: Option<f64>,
    pub reduced_motion: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MascotTransitionPhaseEventDto {
    pub phase: &'static str,
    pub reason: Option<&'static str>,
    pub reduced_motion: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MascotNearHomeSlotEventDto {
    pub near: bool,
    pub distance_px: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
pub(super) struct MascotInnerState {
    pub(super) active: bool,
    pub(super) ready: bool,
    pub(super) docked_to_popover: bool,
    pub(super) dock_edge: Option<MascotDockEdge>,
    pub(super) dock_popover_enabled: bool,
    pub(super) dragging: bool,
    pub(super) ignore_cursor_active: bool,
    pub(super) logical_x: Option<f64>,
    pub(super) logical_y: Option<f64>,
    pub(super) pre_dock_pos: Option<(f64, f64)>,
    pub(super) hit_regions: Vec<MascotHitRectDto>,
    pub(super) anchor_seq: u64,
    pub(super) summon_gen: u64,
    pub(super) popover_sync_gen: u64,
    pub(super) popover_trailing_sync_pending: bool,
    pub(super) restore_gen: u64,
    pub(super) pending_summon: Option<PendingSummonPlan>,
    pub(super) last_popover_sync_at: Option<Instant>,
    pub(super) interaction_guard_until: Option<Instant>,
    pub(super) poller_stop: Option<Arc<AtomicBool>>,
    pub(super) anim_cancel: Option<Arc<AtomicBool>>,
    pub(super) near_home_slot: bool,
    pub(super) last_spawn_origin: Option<(f64, f64)>,
    pub(super) work_area_cache: Option<(Instant, Vec<MascotLogicalRectDto>)>,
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
    pub(super) inner: Mutex<MascotInnerState>,
}

impl MascotWindowManager {
    pub(super) fn dto_from_locked(guard: &MascotInnerState) -> MascotDesktopStateDto {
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

    pub(super) fn with_inner<R>(&self, f: impl FnOnce(&mut MascotInnerState) -> R) -> R {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut guard)
    }

    pub(super) fn mutate_and_snapshot(
        &self,
        f: impl FnOnce(&mut MascotInnerState),
    ) -> MascotDesktopStateDto {
        self.with_inner(|guard| {
            f(guard);
            Self::dto_from_locked(guard)
        })
    }

    pub fn snapshot_state(&self) -> MascotDesktopStateDto {
        self.with_inner(|guard| Self::dto_from_locked(guard))
    }

    pub(super) fn stop_poller_locked(guard: &mut MascotInnerState) {
        if let Some(flag) = guard.poller_stop.take() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    pub(super) fn cancel_animation_locked(guard: &mut MascotInnerState) {
        if let Some(flag) = guard.anim_cancel.take() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    pub(super) fn replace_animation_token_locked(guard: &mut MascotInnerState) -> Arc<AtomicBool> {
        Self::cancel_animation_locked(guard);
        let token = Arc::new(AtomicBool::new(false));
        guard.anim_cancel = Some(Arc::clone(&token));
        token
    }

    /// 登记一次召唤请求：若前端已就绪则立即返回起飞计划，否则暂存待握手计划等待 `notify_mascot_ready`。
    pub fn begin_summon_request(
        &self,
        start_logical: (f64, f64),
        target_logical: (f64, f64),
        docked_to_popover: bool,
        dock_edge: Option<MascotDockEdge>,
        reduced_motion: bool,
    ) -> SummonDispatch {
        self.with_inner(|guard| {
            Self::stop_poller_locked(guard);
            let cancel_token = Self::replace_animation_token_locked(guard);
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
            let state = Self::dto_from_locked(guard);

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
        })
    }

    /// 记录前端挂载与核心 WebP 解码完成；若存在待起飞召唤则原子认领计划并签发新的动画取消令牌。
    pub fn mark_ready_and_take_pending(
        &self,
    ) -> (
        MascotDesktopStateDto,
        Option<(PendingSummonPlan, Arc<AtomicBool>)>,
    ) {
        self.with_inner(|guard| {
            guard.ready = true;
            let launched = if guard.active {
                guard.pending_summon.take().map(|plan| {
                    let cancel_token = Self::replace_animation_token_locked(guard);
                    (plan, cancel_token)
                })
            } else {
                guard.pending_summon = None;
                None
            };
            (Self::dto_from_locked(guard), launched)
        })
    }

    /// 超时兜底认领：仅当本次召唤代际尚未被正常握手消费且仍处于激活态时放行显窗起飞。
    pub fn claim_ready_fallback(
        &self,
        generation: u64,
    ) -> Option<(PendingSummonPlan, Arc<AtomicBool>, MascotDesktopStateDto)> {
        self.with_inner(|guard| {
            if !guard.active
                || guard
                    .pending_summon
                    .is_none_or(|plan| plan.generation != generation)
            {
                return None;
            }
            let plan = guard.pending_summon.take()?;
            let cancel_token = Self::replace_animation_token_locked(guard);
            Some((plan, cancel_token, Self::dto_from_locked(guard)))
        })
    }

    /// 召回桌宠前原子清理待握手召唤计划、停止命中轮询并递增代际，防止滞后回调反向拉起窗口。
    pub fn begin_recall(&self) -> (MascotDesktopStateDto, Arc<AtomicBool>) {
        self.with_inner(|guard| {
            Self::stop_poller_locked(guard);
            let cancel_token = Self::replace_animation_token_locked(guard);
            guard.summon_gen = guard.summon_gen.saturating_add(1);
            guard.restore_gen = guard.restore_gen.saturating_add(1);
            guard.popover_trailing_sync_pending = false;
            guard.pending_summon = None;
            guard.active = false;
            guard.docked_to_popover = false;
            guard.dock_edge = None;
            guard.dragging = false;
            guard.near_home_slot = false;
            (Self::dto_from_locked(guard), cancel_token)
        })
    }

    pub fn reset_for_destroy(&self) -> MascotDesktopStateDto {
        self.mutate_and_snapshot(|guard| {
            Self::stop_poller_locked(guard);
            Self::cancel_animation_locked(guard);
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
        })
    }
}
