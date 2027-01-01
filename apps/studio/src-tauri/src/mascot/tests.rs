use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::*;

const WORK_AREA: MascotLogicalRectDto = MascotLogicalRectDto {
    x: 0.0,
    y: 25.0,
    width: 1440.0,
    height: 875.0,
};

fn popover_at(x: f64, y: f64, scale_factor: f64) -> WindowAnchorRectDto {
    WindowAnchorRectDto {
        visible: true,
        logical_x: x,
        logical_y: y,
        logical_width: 360.0,
        logical_height: 520.0,
        scale_factor,
    }
}

#[test]
fn spawn_physical_origin_supports_2x_retina_and_negative_secondary_monitor() {
    let slot = MascotSpawnAnchorDto {
        slot_x: 12.0,
        slot_y: 600.0,
        slot_width: 220.0,
        slot_height: 132.0,
        reduced_motion: false,
    };
    assert_eq!(
        compute_spawn_physical_origin((200, 120), 2.0, slot, MASCOT_WINDOW_SIZE),
        (184, 1024)
    );
    assert_eq!(
        compute_spawn_physical_origin((-1920, 80), 1.0, slot, MASCOT_WINDOW_SIZE),
        (-1928, 532)
    );
}

#[test]
fn compute_popover_dock_pose_covers_all_four_edges_accurately() {
    let low_popover = popover_at(1020.0, 360.0, 1.0);
    let top_pose = compute_popover_dock_pose(low_popover, WORK_AREA, MASCOT_WINDOW_SIZE);
    assert_eq!(top_pose.edge, MascotDockEdge::TopPeek);
    assert_eq!(top_pose.facing, "right");
    assert!((top_pose.logical_x - (low_popover.logical_x + 50.0)).abs() < 1e-6);
    assert!(
        (top_pose.logical_y - (low_popover.logical_y - TOP_PEEK_VERTICAL_OFFSET_PX)).abs() < 1e-6
    );
    let top_forearm_world_y = top_pose.logical_y + TOP_FOREARM_SEAM_LOCAL_Y;
    let top_fingertip_world_y = top_pose.logical_y + TOP_FINGERTIP_LOCAL_Y;
    assert!(top_forearm_world_y >= low_popover.logical_y);
    assert!(top_forearm_world_y - low_popover.logical_y <= 5.0);
    assert!(top_fingertip_world_y - low_popover.logical_y <= 6.0);

    let mac_top = popover_at(1060.0, 32.0, 2.0);
    let left_pose = compute_popover_dock_pose(mac_top, WORK_AREA, MASCOT_WINDOW_SIZE);
    assert_eq!(left_pose.edge, MascotDockEdge::LeftPeek);
    assert_eq!(left_pose.facing, "right");
    assert!(
        (left_pose.logical_x - (mac_top.logical_x - LEFT_PEEK_HORIZONTAL_OFFSET_PX)).abs() < 1e-6
    );
    let left_seam_x = left_pose.logical_x + SIDE_WALL_SEAM_LOCAL_X;
    let left_tip_x = left_pose.logical_x + SIDE_FINGERTIP_LOCAL_X;
    assert!((left_seam_x - mac_top.logical_x).abs() < 1.0);
    assert!((4.0..=6.0).contains(&(left_tip_x - mac_top.logical_x)));

    let top_left = popover_at(20.0, 32.0, 1.0);
    let right_pose = compute_popover_dock_pose(top_left, WORK_AREA, MASCOT_WINDOW_SIZE);
    assert_eq!(right_pose.edge, MascotDockEdge::RightPeek);
    assert_eq!(right_pose.facing, "left");
    let pop_right = top_left.logical_x + top_left.logical_width;
    assert!((right_pose.logical_x - (pop_right - RIGHT_PEEK_HORIZONTAL_OFFSET_PX)).abs() < 1e-6);
    let right_seam_x = right_pose.logical_x + (MASCOT_WINDOW_SIZE.0 - SIDE_WALL_SEAM_LOCAL_X);
    let right_tip_x = right_pose.logical_x + (MASCOT_WINDOW_SIZE.0 - SIDE_FINGERTIP_LOCAL_X);
    assert!((pop_right - right_seam_x).abs() < 1.0);
    assert!((4.0..=6.0).contains(&(pop_right - right_tip_x)));

    let tiny_area = MascotLogicalRectDto {
        x: 0.0,
        y: 25.0,
        width: 440.0,
        height: 760.0,
    };
    let tight = popover_at(40.0, 32.0, 1.0);
    let bottom_pose = compute_popover_dock_pose(tight, tiny_area, MASCOT_WINDOW_SIZE);
    assert_eq!(bottom_pose.edge, MascotDockEdge::BottomPeek);
    assert!(bottom_pose.logical_x >= tiny_area.x);
    assert!(bottom_pose.logical_x + MASCOT_WINDOW_SIZE.0 <= tiny_area.x + tiny_area.width);
    assert!(
        bottom_pose.logical_y + BOTTOM_HEAD_TOP_LOCAL_Y > tight.logical_y + tight.logical_height
    );
}

#[test]
fn dock_clearance_thresholds_fall_through_instead_of_clamping_onto_popover() {
    let mid_top = popover_at(600.0, 225.0, 2.0);
    let pose1 = compute_popover_dock_pose(mid_top, WORK_AREA, MASCOT_WINDOW_SIZE);
    assert_eq!(pose1.edge, MascotDockEdge::LeftPeek);
    assert!((pose1.logical_x - (mid_top.logical_x - LEFT_PEEK_HORIZONTAL_OFFSET_PX)).abs() < 1e-6);

    let near_left = popover_at(150.0, 40.0, 2.0);
    let pose2 = compute_popover_dock_pose(near_left, WORK_AREA, MASCOT_WINDOW_SIZE);
    assert_eq!(pose2.edge, MascotDockEdge::RightPeek);
    let expected_right_x =
        near_left.logical_x + near_left.logical_width - RIGHT_PEEK_HORIZONTAL_OFFSET_PX;
    assert!((pose2.logical_x - expected_right_x).abs() < 1e-6);

    let neg_area = MascotLogicalRectDto {
        x: -1920.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
    let neg_popover = popover_at(-420.0, 30.0, 1.0);
    let neg_pose = compute_popover_dock_pose(neg_popover, neg_area, MASCOT_WINDOW_SIZE);
    assert_eq!(neg_pose.edge, MascotDockEdge::LeftPeek);
    assert!(
        (neg_pose.logical_x - (neg_popover.logical_x - LEFT_PEEK_HORIZONTAL_OFFSET_PX)).abs()
            < 1e-6
    );
}

#[test]
fn popover_magnet_uses_character_body_rect_and_respects_72px_threshold() {
    let popover = popover_at(1000.0, 100.0, 2.0);
    let near = MascotLogicalRectDto {
        x: 720.0,
        y: 150.0,
        width: 260.0,
        height: 280.0,
    };
    let far_padding = MascotLogicalRectDto {
        x: 680.0,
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
        far_padding,
        popover,
        POPOVER_MAGNET_DISTANCE_PX
    ));
    assert!(!is_within_popover_magnet(
        near,
        WindowAnchorRectDto {
            visible: false,
            ..popover
        },
        POPOVER_MAGNET_DISTANCE_PX
    ));
}

#[test]
fn hit_region_detection_is_accurate_at_edges_and_rejects_transparent_void() {
    let regions = default_hit_regions();
    assert!(point_in_hit_regions(130.0, 180.0, &regions));
    assert!(point_in_hit_regions(46.0, 102.0, &regions));
    assert!(point_in_hit_regions(214.0, 276.0, &regions));
    assert!(!point_in_hit_regions(130.0, 40.0, &regions));
    assert!(!point_in_hit_regions(12.0, 180.0, &regions));
    assert!(!point_in_hit_regions(f64::NAN, 180.0, &regions));
}

#[test]
fn manager_reset_for_destroy_clears_active_dock_and_stops_poller() {
    let mgr = MascotWindowManager::default();
    let stop_flag = Arc::new(AtomicBool::new(false));
    mgr.with_inner(|guard| {
        guard.active = true;
        guard.ready = true;
        guard.docked_to_popover = true;
        guard.dock_edge = Some(MascotDockEdge::LeftPeek);
        guard.poller_stop = Some(Arc::clone(&stop_flag));
    });

    let after = mgr.reset_for_destroy();
    assert!(!after.active && !after.ready && !after.docked_to_popover);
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
    assert!(mgr.is_protecting_popover_focus(false, false, t1 + Duration::from_millis(200)));
    assert!(!mgr.is_protecting_popover_focus(false, false, t1 + Duration::from_millis(500)));
}

#[test]
fn anchor_recommended_dock_is_none_when_mascot_detached_from_visible_popover() {
    let popover = popover_at(1060.0, 32.0, 2.0);
    assert!(resolve_anchor_recommended_dock(popover, WORK_AREA, true, false).is_none());
    let docked = resolve_anchor_recommended_dock(popover, WORK_AREA, true, true);
    assert_eq!(docked.map(|p| p.edge), Some(MascotDockEdge::LeftPeek));
    assert!(resolve_anchor_recommended_dock(popover, WORK_AREA, false, true).is_none());
}

#[test]
fn popover_geometry_sync_coalesces_trailing_edge_frames() {
    let mgr = MascotWindowManager::default();
    let t0 = Instant::now();
    mgr.with_inner(|guard| {
        guard.active = true;
        guard.docked_to_popover = true;
    });
    assert_eq!(mgr.plan_popover_geometry_sync(t0), PopoverSyncPlan::SyncNow);
    assert!(matches!(
        mgr.plan_popover_geometry_sync(t0 + Duration::from_millis(5)),
        PopoverSyncPlan::ScheduleTrailing { .. }
    ));
    assert_eq!(
        mgr.plan_popover_geometry_sync(t0 + Duration::from_millis(10)),
        PopoverSyncPlan::Ignore
    );
    assert!(mgr.claim_trailing_popover_sync(t0 + Duration::from_millis(25)));
    assert!(!mgr.claim_trailing_popover_sync(t0 + Duration::from_millis(26)));
}

#[test]
fn popover_hidden_restore_preserves_pos_during_goodbye_and_cancels_on_grab_or_reopen() {
    let mgr = MascotWindowManager::default();
    mgr.with_inner(|guard| {
        guard.active = true;
        guard.docked_to_popover = true;
        guard.dock_edge = Some(MascotDockEdge::LeftPeek);
        guard.pre_dock_pos = Some((120.0, 560.0));
        guard.logical_x = Some(876.0);
        guard.logical_y = Some(50.0);
    });

    let (plan, after_hide) = mgr.plan_popover_hidden_restore();
    assert!(!after_hide.docked_to_popover);
    assert_eq!(after_hide.logical_x, Some(876.0));
    assert_eq!(after_hide.logical_y, Some(50.0));
    let restore_plan = plan.expect("停靠态隐藏应生成延迟复位计划");
    assert!((restore_plan.logical_x - 120.0).abs() < 1e-6);
    assert!((restore_plan.logical_y - 560.0).abs() < 1e-6);

    mgr.cancel_pending_restore();
    assert!(mgr.claim_popover_hidden_restore(restore_plan).is_none());

    mgr.with_inner(|guard| {
        guard.docked_to_popover = true;
        guard.logical_x = Some(876.0);
        guard.logical_y = Some(50.0);
    });
    let (plan2, _) = mgr.plan_popover_hidden_restore();
    let restored = mgr
        .claim_popover_hidden_restore(plan2.expect("第二次停靠隐藏应生成新代际复位计划"))
        .expect("未被打断的延迟复位应放行");
    assert_eq!(restored.logical_x, Some(120.0));
    assert_eq!(restored.logical_y, Some(560.0));
}

#[test]
fn parabolic_arc_trajectory_lifts_at_midpoint_and_lands_precisely() {
    let start = (100.0, 500.0);
    let end = (900.0, 540.0);
    let lift = 28.0;
    let p0 = compute_parabolic_arc_point(start, end, 0.0, lift);
    let p_mid = compute_parabolic_arc_point(start, end, 0.5, lift);
    let p1 = compute_parabolic_arc_point(start, end, 1.0, lift);

    assert!((p0.0 - start.0).abs() < 1e-6 && (p0.1 - start.1).abs() < 1e-6);
    assert!((p1.0 - end.0).abs() < 1e-6 && (p1.1 - end.1).abs() < 1e-6);
    let linear_mid_y = (end.1 - start.1).mul_add(0.875, start.1);
    assert!((p_mid.1 - (linear_mid_y - lift)).abs() < 1e-6);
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

    let near = MascotLogicalRectDto {
        x: slot_x - MASCOT_WINDOW_SIZE.0 * 0.5 + 45.0,
        y: slot_y - MASCOT_WINDOW_SIZE.1 * 0.5 - 30.0,
        width: MASCOT_WINDOW_SIZE.0,
        height: MASCOT_WINDOW_SIZE.1,
    };
    let far = MascotLogicalRectDto {
        x: slot_x - MASCOT_WINDOW_SIZE.0 * 0.5 + 160.0,
        y: slot_y - MASCOT_WINDOW_SIZE.1 * 0.5,
        width: MASCOT_WINDOW_SIZE.0,
        height: MASCOT_WINDOW_SIZE.1,
    };
    assert!(is_within_home_slot_magnet(
        near,
        main,
        HOME_SLOT_MAGNET_DISTANCE_PX
    ));
    assert!(!is_within_home_slot_magnet(
        far,
        main,
        HOME_SLOT_MAGNET_DISTANCE_PX
    ));
    assert!(!is_within_home_slot_magnet(
        near,
        WindowAnchorRectDto {
            visible: false,
            ..main
        },
        HOME_SLOT_MAGNET_DISTANCE_PX
    ));
}

#[test]
fn destroy_cancels_active_animation_token_and_clears_near_slot() {
    let mgr = MascotWindowManager::default();
    let token = mgr.with_inner(|guard| {
        guard.active = true;
        guard.near_home_slot = true;
        MascotWindowManager::replace_animation_token_locked(guard)
    });
    assert!(!token.load(Ordering::SeqCst));
    let _ = mgr.reset_for_destroy();
    assert!(token.load(Ordering::SeqCst));
    assert!(!mgr.with_inner(|guard| guard.near_home_slot));
}

#[test]
fn cold_start_summon_waits_for_ready_handshake_and_disarms_stale_fallback() {
    let mgr = MascotWindowManager::default();
    let SummonDispatch::WaitForReady { generation, state } =
        mgr.begin_summon_request((120.0, 520.0), (880.0, 620.0), false, None, false)
    else {
        panic!("冷启动未就绪前不应立即起飞");
    };
    assert!(state.active && !state.ready);

    let (ready_state, launched) = mgr.mark_ready_and_take_pending();
    assert!(ready_state.active && ready_state.ready);
    let (plan, cancel_token) = launched.expect("冷启动握手应原子释放待起飞计划");
    assert_eq!(plan.generation, generation);
    assert!((plan.start_logical_x - 120.0).abs() < 1e-6);
    assert!((plan.target_logical_x - 880.0).abs() < 1e-6);
    assert!(!cancel_token.load(Ordering::SeqCst));
    assert!(mgr.claim_ready_fallback(generation).is_none());

    let (recalled, _) = mgr.begin_recall();
    assert!(!recalled.active && recalled.ready);
    assert!(cancel_token.load(Ordering::SeqCst));

    let second = mgr.begin_summon_request((140.0, 540.0), (900.0, 620.0), false, None, false);
    assert!(matches!(second, SummonDispatch::LaunchNow { .. }));
}

#[test]
fn recall_before_ready_cancels_pending_summon_and_prevents_ghost_show() {
    let mgr = MascotWindowManager::default();
    let SummonDispatch::WaitForReady { generation, .. } =
        mgr.begin_summon_request((100.0, 500.0), (860.0, 620.0), false, None, false)
    else {
        panic!("未就绪时必须等待握手");
    };
    let (recalled, _) = mgr.begin_recall();
    assert!(!recalled.active);
    let (after_ready, launched) = mgr.mark_ready_and_take_pending();
    assert!(after_ready.ready && !after_ready.active);
    assert!(launched.is_none());
    assert!(mgr.claim_ready_fallback(generation).is_none());
}

#[test]
fn prewarmed_hidden_window_marks_ready_without_launching_and_accelerates_first_summon() {
    let mgr = MascotWindowManager::default();
    let (prewarm_state, launched) = mgr.mark_ready_and_take_pending();
    assert!(prewarm_state.ready && !prewarm_state.active && launched.is_none());

    let SummonDispatch::LaunchNow { plan, state, .. } =
        mgr.begin_summon_request((120.0, 520.0), (880.0, 620.0), false, None, false)
    else {
        panic!("已预热窗口首次召唤不应再次进入等待态");
    };
    assert!(state.active && state.ready);
    assert!((plan.target_logical_x - 880.0).abs() < 1e-6);
}

#[test]
fn ready_fallback_claims_pending_plan_once_when_frontend_handshake_times_out() {
    let mgr = MascotWindowManager::default();
    let SummonDispatch::WaitForReady { generation, .. } =
        mgr.begin_summon_request((100.0, 500.0), (860.0, 620.0), false, None, true)
    else {
        panic!("未就绪时必须等待握手");
    };
    assert!(mgr.claim_ready_fallback(generation + 99).is_none());
    let (plan, _, state) = mgr
        .claim_ready_fallback(generation)
        .expect("匹配代际兜底应放行显窗");
    assert!(plan.reduced_motion && state.active);
    assert!(mgr.claim_ready_fallback(generation).is_none());

    let (late_state, late_launch) = mgr.mark_ready_and_take_pending();
    assert!(late_state.ready && late_launch.is_none());
}

#[test]
fn resolve_work_area_from_rects_matches_secondary_negative_display_and_fallback() {
    let left_secondary = MascotLogicalRectDto {
        x: -1920.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
    let rects = [WORK_AREA, left_secondary];
    assert_eq!(
        resolve_work_area_from_rects(&rects, -500.0, 400.0),
        left_secondary
    );
    assert_eq!(
        resolve_work_area_from_rects(&rects, 720.0, 400.0),
        WORK_AREA
    );
    assert_eq!(
        resolve_work_area_from_rects(&rects, 9999.0, 9999.0),
        WORK_AREA
    );
    let fallback = resolve_work_area_from_rects(&[], 0.0, 0.0);
    assert!((fallback.width - 1440.0).abs() < 1e-6);
    assert!((fallback.height - 900.0).abs() < 1e-6);
}
