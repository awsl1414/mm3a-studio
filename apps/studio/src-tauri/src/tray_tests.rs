use super::*;

#[test]
fn popover_never_hides_on_blur_by_default_or_when_pinned() {
    let t0 = Instant::now();
    let after_debounce = t0 + Duration::from_millis(600);

    // 默认策略（auto_hide_on_blur = false, pinned = true）：绝不因失焦隐藏。
    let mut tracker = PopoverToggleTracker::default();
    tracker.mark_shown(t0);
    assert!(!decide_popover_blur_hide(
        false,
        true,
        &mut tracker,
        after_debounce
    ));

    // 即使取消置顶但未开启自动收起（auto_hide_on_blur = false, pinned = false）：仍不隐藏。
    assert!(!decide_popover_blur_hide(
        false,
        false,
        &mut tracker,
        after_debounce
    ));

    // 开启自动收起但仍处于钉住状态（auto_hide_on_blur = true, pinned = true）：仍不隐藏。
    assert!(!decide_popover_blur_hide(
        true,
        true,
        &mut tracker,
        after_debounce
    ));
}

#[test]
fn popover_auto_hides_on_blur_only_when_enabled_unpinned_and_past_debounce() {
    let t0 = Instant::now();
    let mut tracker = PopoverToggleTracker::with_debounce(POPOVER_BLUR_DEBOUNCE);
    tracker.mark_shown(t0);

    // 防抖窗内（50 ms < 180 ms）拒绝误隐藏。
    assert!(!decide_popover_blur_hide(
        true,
        false,
        &mut tracker,
        t0 + Duration::from_millis(50)
    ));

    // 超出防抖窗且未置顶 + 已开启自动收起 -> 允许隐藏。
    assert!(decide_popover_blur_hide(
        true,
        false,
        &mut tracker,
        t0 + Duration::from_millis(250)
    ));
}

#[test]
fn main_window_ready_state_is_idempotent_and_resets_on_rebuild() {
    let ready = MainWindowReadyState::default();
    assert!(!ready.is_main_window_shown());

    // 冷启动首次认领返回 Some(false)（展示但不强抢焦点），二次认领为 None（严格幂等）。
    assert_eq!(ready.claim_initial_show(), Some(false));
    assert!(ready.is_main_window_shown());
    assert_eq!(ready.claim_initial_show(), None);
    assert_eq!(ready.claim_initial_show(), None);

    // 窗口销毁重建后重置门控并标记需要聚焦。
    ready.reset_for_new_window(true);
    assert!(!ready.is_main_window_shown());
    assert_eq!(ready.claim_initial_show(), Some(true));
    assert!(ready.is_main_window_shown());
    assert_eq!(ready.claim_initial_show(), None);

    // 若用户在就绪前已通过托盘或单实例显式拉起窗口，mark_shown 阻止兜底定时器重复触发。
    ready.reset_for_new_window(false);
    assert!(!ready.is_main_window_shown());
    ready.mark_shown();
    assert!(ready.is_main_window_shown());
    assert_eq!(ready.claim_initial_show(), None);
}

#[test]
fn popover_prewarm_gate_claims_once() {
    let runtime = ManagedPopoverRuntime::new(false);
    assert!(runtime.claim_post_ready_prewarm());
    assert!(!runtime.claim_post_ready_prewarm());
    const {
        assert!(MAIN_WINDOW_READY_FALLBACK_MS >= 2_500);
        assert!(POPOVER_PREWARM_DELAY_MS == 600);
    }
}

#[test]
fn early_focus_main_window_still_allows_single_idempotent_prewarm_claim() {
    let ready = MainWindowReadyState::default();
    let runtime = ManagedPopoverRuntime::new(false);

    // 模拟前端首帧就绪前即触发 `focus_main_window`：`mark_shown()` 先行置位，预热闸门同步认领一次。
    ready.mark_shown();
    assert!(ready.is_main_window_shown());
    assert!(runtime.claim_post_ready_prewarm());

    // 后续 `notify_main_window_ready` 与兜底定时器抵达时均不重复显窗、不重复派生预热任务。
    assert_eq!(ready.claim_initial_show(), None);
    assert!(!runtime.claim_post_ready_prewarm());
}

#[test]
fn desktop_window_capabilities_grant_start_dragging_and_keep_default_mobile_safe() {
    fn parse_cap(raw: &str, name: &str) -> serde_json::Value {
        serde_json::from_str(raw)
            .unwrap_or_else(|err| panic!("解析 capability `{name}` 失败：{err}"))
    }

    fn string_list<'a>(cap: &'a serde_json::Value, field: &str) -> Vec<&'a str> {
        cap.get(field)
            .and_then(serde_json::Value::as_array)
            .map_or_default(|items| {
                items
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .collect::<Vec<_>>()
            })
    }

    let default_cap = parse_cap(include_str!("../capabilities/default.json"), "default.json");
    let desktop_main_cap = parse_cap(
        include_str!("../capabilities/desktop-main.json"),
        "desktop-main.json",
    );
    let tray_cap = parse_cap(include_str!("../capabilities/tray.json"), "tray.json");
    let mascot_cap = parse_cap(include_str!("../capabilities/mascot.json"), "mascot.json");

    // 所有桌面窗口（main / popover / mascot）必须显式授予窗口拖拽权限，且限定在桌面平台。
    let desktop_caps = [
        ("desktop-main.json", MAIN_WINDOW_LABEL, &desktop_main_cap),
        ("tray.json", POPOVER_WINDOW_LABEL, &tray_cap),
        ("mascot.json", "mascot", &mascot_cap),
    ];
    for (file, expected_window, cap) in desktop_caps {
        let windows = string_list(cap, "windows");
        let platforms = string_list(cap, "platforms");
        let permissions = string_list(cap, "permissions");

        assert!(
            windows.contains(&expected_window),
            "{file} 的 windows 必须包含 `{expected_window}`"
        );
        assert!(
            permissions.contains(&"core:window:allow-start-dragging"),
            "{file} 必须授予 `core:window:allow-start-dragging`"
        );
        assert!(
            !platforms.is_empty()
                && platforms
                    .iter()
                    .all(|p| matches!(*p, "linux" | "macOS" | "windows")),
            "{file} 必须限定在桌面平台（linux/macOS/windows），实际为：{platforms:?}"
        );
    }

    // default.json 同时覆盖桌面与移动端，严禁混入仅桌面端可用的窗口权限。
    let default_windows = string_list(&default_cap, "windows");
    let default_permissions = string_list(&default_cap, "permissions");
    assert!(default_windows.contains(&MAIN_WINDOW_LABEL));
    assert!(default_permissions.contains(&"core:default"));
    assert!(
        !default_permissions.contains(&"core:window:allow-start-dragging"),
        "default.json 供移动端共用，禁止混入桌面专属 `core:window:allow-start-dragging`"
    );
    assert!(
        !default_permissions.contains(&"core:window:allow-toggle-maximize"),
        "default.json 供移动端共用，禁止混入桌面专属 `core:window:allow-toggle-maximize`"
    );
    assert!(
        !default_permissions.contains(&"core:window:allow-set-ignore-cursor-events"),
        "default.json 供移动端共用，禁止混入桌面专属 `core:window:allow-set-ignore-cursor-events`"
    );
}

#[test]
fn silent_launch_args_control_focus_on_ready() {
    assert!(!is_silent_launch_args(["mm3a-studio"]));
    assert!(!is_silent_launch_args(["mm3a-studio", "--profile", "dev"]));
    assert!(is_silent_launch_args(["mm3a-studio", "--silent"]));
    assert!(is_silent_launch_args(["mm3a-studio", "--SILENT"]));

    // 正常用户主动冷启：focus_on_ready = true（首帧就绪时聚焦主窗防 macOS 遮挡空白）
    let ready = MainWindowReadyState::default();
    ready.reset_for_new_window(!is_silent_launch_args(["mm3a-studio"]));
    assert_eq!(ready.claim_initial_show(), Some(true));

    // 静默自启（--silent）：focus_on_ready = false
    ready.reset_for_new_window(!is_silent_launch_args(["mm3a-studio", "--silent"]));
    assert_eq!(ready.claim_initial_show(), Some(false));
}

#[test]
fn clamp_popover_outer_position_protects_macos_notch_menubar_and_right_edge() {
    // 14 寸 MacBook Pro 刘海屏（2x 缩放）：work_area.y = 74 避开顶部刘海菜单栏，底部留给 Dock。
    let work_area = PhysicalRect {
        x: 0,
        y: 74,
        width: 3_024,
        height: 1_810,
    };
    let (win_w, win_h) = (720, 1_040);
    // 8pt * 2.0 = 16px 安全边距 -> x ∈ [16, 2288], y ∈ [90, 828]。

    // 顶部被菜单栏或负坐标裁切 -> 强制拉回 90px（菜单栏下方 + 8pt 间距）。
    assert_eq!(
        clamp_popover_outer_position(1_200, -120, win_w, win_h, work_area, 2.0),
        (1_200, 90)
    );
    assert_eq!(
        clamp_popover_outer_position(1_200, 48, win_w, win_h, work_area, 2.0),
        (1_200, 90)
    );

    // 右上角托盘图标靠边导致浮窗右缘越出屏幕 -> 左移至 3024 - 720 - 16 = 2288。
    assert_eq!(
        clamp_popover_outer_position(2_650, 74, win_w, win_h, work_area, 2.0),
        (2_288, 90)
    );

    // 已在安全区内 -> 保持原坐标不变。
    assert_eq!(
        clamp_popover_outer_position(1_800, 110, win_w, win_h, work_area, 2.0),
        (1_800, 110)
    );
}

#[test]
fn clamp_popover_outer_position_protects_bottom_dock_and_negative_secondary_display() {
    // 左侧外接副屏（负 X 坐标，1x 缩放），底部存在 Dock/任务栏。
    let secondary_work = PhysicalRect {
        x: -1_920,
        y: 25,
        width: 1_920,
        height: 980,
    };
    let (win_w, win_h) = (360, 520);
    // margin = 8 -> x ∈ [-1912, -368], y ∈ [33, 477]。

    // 底部溢出 Dock / Windows 任务栏 -> 钳位至 25 + 980 - 520 - 8 = 477。
    assert_eq!(
        clamp_popover_outer_position(-500, 960, win_w, win_h, secondary_work, 1.0),
        (-500, 477)
    );
    // 左缘与右缘均越界 -> 分别收敛至安全边界。
    assert_eq!(
        clamp_popover_outer_position(-2_100, 200, win_w, win_h, secondary_work, 1.0),
        (-1_912, 200)
    );
    assert_eq!(
        clamp_popover_outer_position(-100, 200, win_w, win_h, secondary_work, 1.0),
        (-368, 200)
    );
}

#[test]
fn clamp_popover_outer_position_handles_small_screens_and_invalid_scale() {
    // 极端小屏：工作区高度小于浮窗高度 -> 顶部锚定在 work_area.y，确保标题栏恒可见。
    let tiny_work = PhysicalRect {
        x: 0,
        y: 38,
        width: 340,
        height: 480,
    };
    assert_eq!(
        clamp_popover_outer_position(50, -20, 360, 520, tiny_work, 1.0),
        (0, 38)
    );
    assert_eq!(
        clamp_popover_outer_position(-50, 200, 360, 520, tiny_work, 1.0),
        (0, 38)
    );

    // 紧贴屏：工作区刚好略大于浮窗但容不下双倍边距 -> 在 [work.y, work.y + slack] 内钳位。
    let tight_work = PhysicalRect {
        x: 0,
        y: 30,
        width: 368,
        height: 528,
    };
    assert_eq!(
        clamp_popover_outer_position(20, 10, 360, 520, tight_work, 1.0),
        (8, 30)
    );

    // 非法 scale_factor（0 / 负数 / NaN）安全回退至 1.0（margin = 8px）。
    let standard_work = PhysicalRect {
        x: 0,
        y: 24,
        width: 1_440,
        height: 850,
    };
    assert_eq!(
        clamp_popover_outer_position(1_300, 0, 360, 520, standard_work, 0.0),
        (1_072, 32)
    );
    assert_eq!(
        clamp_popover_outer_position(1_300, 0, 360, 520, standard_work, f64::NAN),
        (1_072, 32)
    );
}
