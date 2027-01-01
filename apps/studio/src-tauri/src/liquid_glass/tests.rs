use mm3a_core::{AppearanceMode, StudioPreferences, StudioTheme};
use serde_json::json;

use super::params::{DEFAULT_LIGHT_RGB, MAIN_WINDOW_LABEL_STR, POPOVER_WINDOW_LABEL_STR};
use super::*;
use crate::error::ErrorCode;

fn sample_req(mode: &str) -> LiquidGlassApplyRequest {
    LiquidGlassApplyRequest {
        enabled: mode != "off",
        mode: mode.to_owned(),
        intensity: None,
        color_scheme: None,
        tint_hex: None,
        corner_radius: Some(DEFAULT_POPOVER_CORNER_RADIUS_PX),
        follow_system: false,
    }
}

fn validate_apply_request(req: &LiquidGlassApplyRequest) -> Result<&str, CommandError> {
    let _ = normalize_apply_request(req)?;
    Ok(req.mode.trim())
}

fn resolve_window_glass_params(
    label: &str,
    req: &LiquidGlassApplyRequest,
) -> Result<ResolvedWindowGlassParams, CommandError> {
    resolve_window_glass_params_with_system_scheme(label, req, system_color_scheme_str())
}

#[test]
fn liquid_glass_dtos_serialize_with_camel_case_contract_and_backward_compat() {
    let caps = LiquidGlassCapabilitiesDto {
        native_supported: true,
        active: true,
        backend: BACKEND_MACOS_NS_GLASS.to_owned(),
        platform: "macos".to_owned(),
    };
    let encoded = serde_json::to_value(&caps).expect("capabilities DTO 序列化必须成功");
    assert_eq!(encoded["nativeSupported"], true);
    assert_eq!(encoded["active"], true);
    assert_eq!(encoded["backend"], BACKEND_MACOS_NS_GLASS);
    assert_eq!(encoded["platform"], "macos");

    let decoded: LiquidGlassCapabilitiesDto =
        serde_json::from_value(encoded).expect("capabilities DTO 反序列化必须成功");
    assert_eq!(decoded, caps);

    // 旧版 3 字段请求向后兼容
    let legacy_json = json!({
        "enabled": true,
        "mode": "liquid",
        "cornerRadius": 16.0
    });
    let legacy_req: LiquidGlassApplyRequest =
        serde_json::from_value(legacy_json).expect("旧版 apply request 必须向后兼容");
    assert!(legacy_req.enabled);
    assert_eq!(legacy_req.mode, "liquid");
    assert_eq!(legacy_req.intensity, None);
    assert_eq!(legacy_req.color_scheme, None);
    assert_eq!(legacy_req.tint_hex, None);
    assert_eq!(legacy_req.corner_radius, Some(16.0));
    assert!(!legacy_req.follow_system);

    // 新版全字段请求反序列化
    let full_json = json!({
        "enabled": true,
        "mode": "liquid",
        "intensity": "vivid",
        "colorScheme": "light",
        "tintHex": "#F5F7FD",
        "cornerRadius": 26.0,
        "followSystem": true
    });
    let full_req: LiquidGlassApplyRequest =
        serde_json::from_value(full_json).expect("扩展 apply request 反序列化必须成功");
    assert_eq!(full_req.intensity.as_deref(), Some("vivid"));
    assert_eq!(full_req.color_scheme.as_deref(), Some("light"));
    assert_eq!(full_req.tint_hex.as_deref(), Some("#F5F7FD"));
    assert_eq!(full_req.corner_radius, Some(26.0));
    assert!(full_req.follow_system);
}

#[test]
fn runtime_state_tracks_active_flag_and_macos_backend_constants() {
    let state = LiquidGlassRuntimeState::default();
    assert!(!state.is_active());
    state.set_active(true);
    assert!(state.is_active());
    state.set_active(false);
    assert!(!state.is_active());

    let fallback = LiquidGlassCapabilitiesDto {
        native_supported: true,
        active: true,
        backend: BACKEND_MACOS_VISUAL_EFFECT_FALLBACK.to_owned(),
        platform: "macos".to_owned(),
    };
    assert_eq!(fallback.backend, "macos-visual-effect-fallback");
}

#[test]
fn non_macos_fallback_reports_web_liquid_glass_backend() {
    let linux_caps = LiquidGlassCapabilitiesDto::non_macos_for_platform("linux");
    assert!(!linux_caps.native_supported);
    assert!(!linux_caps.active);
    assert_eq!(linux_caps.backend, BACKEND_WEB_LIQUID_GLASS);
    assert_eq!(linux_caps.platform, "linux");

    let win_caps = LiquidGlassCapabilitiesDto::non_macos_for_platform("windows");
    assert!(!win_caps.native_supported);
    assert_eq!(win_caps.backend, BACKEND_WEB_LIQUID_GLASS);
    assert_eq!(win_caps.platform, "windows");

    #[cfg(not(target_os = "macos"))]
    {
        let current = LiquidGlassCapabilitiesDto::non_macos();
        assert!(!current.native_supported);
        assert!(!current.active);
        assert_eq!(current.backend, BACKEND_WEB_LIQUID_GLASS);
    }
}

#[test]
fn validate_apply_request_accepts_known_inputs_and_rejects_invalid_fields() {
    for mode in ["off", "frosted", "liquid"] {
        let req = sample_req(mode);
        assert_eq!(
            validate_apply_request(&req).expect("合法模式必须放行"),
            mode
        );
    }

    let cases: [(&str, LiquidGlassApplyRequest); 6] = [
        (
            "未知材质模式",
            LiquidGlassApplyRequest {
                mode: "acrylic".to_owned(),
                ..sample_req("liquid")
            },
        ),
        (
            "未知光感强度",
            LiquidGlassApplyRequest {
                intensity: Some("ultra".to_owned()),
                ..sample_req("liquid")
            },
        ),
        (
            "未知明暗外观",
            LiquidGlassApplyRequest {
                color_scheme: Some("sepia".to_owned()),
                ..sample_req("liquid")
            },
        ),
        (
            "非法十六进制着色",
            LiquidGlassApplyRequest {
                tint_hex: Some("not-a-color".to_owned()),
                ..sample_req("liquid")
            },
        ),
        (
            "越界圆角",
            LiquidGlassApplyRequest {
                corner_radius: Some(120.0),
                ..sample_req("liquid")
            },
        ),
        (
            "NaN 圆角",
            LiquidGlassApplyRequest {
                corner_radius: Some(f64::NAN),
                ..sample_req("liquid")
            },
        ),
    ];
    for (label, req) in cases {
        assert_eq!(
            validate_apply_request(&req)
                .expect_err(&format!("{label}必须拒绝"))
                .code,
            ErrorCode::InvalidArgs
        );
    }
}

#[test]
fn intensity_gradient_produces_strictly_decreasing_tint_alpha_and_expected_styles() {
    for scheme in ["dark", "light"] {
        for label in ["main", "popover"] {
            let resolve = |intensity: &str| {
                resolve_window_glass_params(
                    label,
                    &LiquidGlassApplyRequest {
                        intensity: Some(intensity.to_owned()),
                        color_scheme: Some(scheme.to_owned()),
                        ..sample_req("liquid")
                    },
                )
                .expect("liquid 解析必须成功")
            };
            let subtle = resolve("subtle");
            let balanced = resolve("balanced");
            let vivid = resolve("vivid");

            let a_subtle = subtle.tint.expect("liquid 必须带 tint").a;
            let a_balanced = balanced.tint.expect("liquid 必须带 tint").a;
            let a_vivid = vivid.tint.expect("liquid 必须带 tint").a;
            assert!(
                a_subtle > a_balanced && a_balanced > a_vivid,
                "{scheme}/{label} 透明度阶梯必须严格递减：{a_subtle} > {a_balanced} > {a_vivid}"
            );
            assert!(
                (a_subtle - a_balanced) >= 0.14 && (a_balanced - a_vivid) >= 0.14,
                "{scheme}/{label} 相邻档位视觉阶梯应足够明显"
            );
            assert!(
                a_subtle >= 0.75 && a_vivid >= 0.38,
                "{scheme}/{label} 必须保持防直透着色下限，防止廉价透明透字"
            );

            // 全档位一律采用 Regular，彻底禁用整窗 Clear 透字风格。
            assert_eq!(subtle.style, ResolvedGlassStyle::Regular);
            assert_eq!(balanced.style, ResolvedGlassStyle::Regular);
            assert_eq!(vivid.style, ResolvedGlassStyle::Regular);
            assert_eq!(balanced.interactive, label == "popover");
        }
    }
}

#[test]
fn runtime_state_remembers_last_valid_request_and_ignores_invalid_updates() {
    let state = LiquidGlassRuntimeState::default();
    assert_eq!(state.current_request(), None);
    assert_eq!(
        state.effective_request(),
        LiquidGlassApplyRequest::default_native()
    );

    let frosted = LiquidGlassApplyRequest {
        enabled: true,
        mode: "  frosted ".to_owned(),
        intensity: Some(" vivid ".to_owned()),
        color_scheme: Some(" light ".to_owned()),
        tint_hex: Some(" #ABCDEF ".to_owned()),
        corner_radius: Some(24.0),
        follow_system: false,
    };
    let saved = state
        .record_request(&frosted)
        .expect("合法 frosted 请求必须被记忆");
    assert_eq!(saved.mode, "frosted");
    assert_eq!(saved.intensity.as_deref(), Some("vivid"));
    assert_eq!(saved.color_scheme.as_deref(), Some("light"));
    assert_eq!(saved.tint_hex.as_deref(), Some("#abcdef"));
    assert_eq!(saved.corner_radius, Some(24.0));
    assert!(!saved.follow_system);
    assert_eq!(state.current_request(), Some(saved.clone()));
    assert_eq!(state.effective_request(), saved);

    // 非法更新不得污染之前记忆的合法配置。
    let invalid = LiquidGlassApplyRequest {
        enabled: true,
        mode: "mica".to_owned(),
        intensity: None,
        color_scheme: None,
        tint_hex: None,
        corner_radius: Some(12.0),
        follow_system: true,
    };
    let err = state
        .record_request(&invalid)
        .expect_err("非法模式更新必须被拒绝");
    assert_eq!(err.code, ErrorCode::InvalidArgs);
    assert_eq!(state.effective_request(), saved);

    // 显式关闭（off）必须被记住，避免主窗口关闭重建后错误地恢复默认 liquid。
    let off = LiquidGlassApplyRequest {
        enabled: false,
        mode: "off".to_owned(),
        intensity: Some("balanced".to_owned()),
        color_scheme: Some("dark".to_owned()),
        tint_hex: None,
        corner_radius: None,
        follow_system: false,
    };
    state.record_request(&off).expect("off 请求必须被记忆");
    assert_eq!(state.effective_request(), off);
}

#[test]
fn resolve_window_glass_params_enforces_allowlist_and_excludes_mascot_window() {
    #[cfg(desktop)]
    {
        assert_eq!(MAIN_WINDOW_LABEL_STR, crate::tray::MAIN_WINDOW_LABEL);
        assert_eq!(POPOVER_WINDOW_LABEL_STR, crate::tray::POPOVER_WINDOW_LABEL);
    }

    let liquid_req = sample_req("liquid");
    let main_params =
        resolve_window_glass_params("main", &liquid_req).expect("主窗口重放参数解析必须成功");
    assert!(main_params.eligible);
    assert!(main_params.enabled);
    assert_eq!(main_params.mode, "liquid");
    assert!((main_params.corner_radius - 0.0).abs() < f64::EPSILON);
    assert!(!main_params.is_popover);
    assert!(!main_params.interactive);

    let popover_params =
        resolve_window_glass_params("popover", &liquid_req).expect("托盘浮窗重放参数解析必须成功");
    assert!(popover_params.eligible);
    assert!(popover_params.enabled);
    assert_eq!(popover_params.mode, "liquid");
    assert!((popover_params.corner_radius - 26.0).abs() < f64::EPSILON);
    assert!(popover_params.is_popover);
    assert!(popover_params.interactive);

    // mascot 窗口必须被安全白名单显式排除，禁止挂载原生玻璃。
    let mascot_params = resolve_window_glass_params("mascot", &liquid_req)
        .expect("mascot 窗口解析不应报错而应静默标记为不适用");
    assert!(!mascot_params.eligible);
    assert!(!mascot_params.enabled);
    assert!(mascot_params.tint.is_none());
    assert!(!mascot_params.interactive);

    let no_radius = LiquidGlassApplyRequest {
        corner_radius: None,
        ..sample_req("frosted")
    };
    let popover_default =
        resolve_window_glass_params("popover", &no_radius).expect("缺省圆角重放参数解析必须成功");
    assert!(
        (popover_default.corner_radius - DEFAULT_POPOVER_CORNER_RADIUS_PX).abs() < f64::EPSILON
    );

    let off_req = LiquidGlassApplyRequest {
        enabled: true,
        mode: "off".to_owned(),
        ..sample_req("off")
    };
    let main_off =
        resolve_window_glass_params("main", &off_req).expect("off 模式重放参数解析必须成功");
    assert!(!main_off.enabled);
    assert!(main_off.tint.is_none());

    let empty_label_err =
        resolve_window_glass_params("   ", &liquid_req).expect_err("空白窗口标签必须拒绝");
    assert_eq!(empty_label_err.code, ErrorCode::InvalidArgs);
}

#[test]
fn follow_system_releases_window_theme_and_uses_real_os_scheme() {
    assert_eq!(resolve_window_tauri_theme(true, "dark"), None);
    assert_eq!(resolve_window_tauri_theme(true, "light"), None);
    assert_eq!(
        resolve_window_tauri_theme(false, "dark"),
        Some(tauri::Theme::Dark)
    );
    assert_eq!(
        resolve_window_tauri_theme(false, "light"),
        Some(tauri::Theme::Light)
    );

    let polluted_req = LiquidGlassApplyRequest {
        enabled: true,
        mode: "liquid".to_owned(),
        intensity: Some("balanced".to_owned()),
        color_scheme: Some("dark".to_owned()),
        tint_hex: Some("#090c13".to_owned()),
        corner_radius: Some(26.0),
        follow_system: true,
    };
    let light_params =
        resolve_window_glass_params_with_system_scheme("main", &polluted_req, "light")
            .expect("跟随系统（明亮 OS）参数解析必须成功");
    assert!(light_params.follow_system);
    assert_eq!(light_params.window_theme, None);
    assert_eq!(light_params.color_scheme, "light");
    let light_tint = light_params.tint.expect("liquid 必须带 tint");
    assert!((light_tint.r - DEFAULT_LIGHT_RGB.0).abs() < 1e-6);
    assert!((light_tint.g - DEFAULT_LIGHT_RGB.1).abs() < 1e-6);
    assert!((light_tint.b - DEFAULT_LIGHT_RGB.2).abs() < 1e-6);

    let manual_dark = LiquidGlassApplyRequest {
        follow_system: false,
        ..polluted_req
    };
    let dark_params = resolve_window_glass_params_with_system_scheme("main", &manual_dark, "light")
        .expect("手动暗色参数解析必须成功");
    assert!(!dark_params.follow_system);
    assert_eq!(dark_params.window_theme, Some(tauri::Theme::Dark));
    assert_eq!(dark_params.color_scheme, "dark");
}

#[test]
fn persisted_preferences_seed_initial_color_scheme_for_startup() {
    let default_prefs = StudioPreferences::default();
    assert_eq!(default_prefs.theme, StudioTheme::SakuraSky);
    assert_eq!(default_prefs.appearance_mode, AppearanceMode::System);

    for (system_scheme, expected_scheme) in [("light", "light"), ("dark", "dark"), ("", "light")] {
        let req = LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(
            &default_prefs,
            system_scheme,
        );
        assert!(req.follow_system);
        assert_eq!(req.color_scheme.as_deref(), Some(expected_scheme));
        let params = resolve_window_glass_params_with_system_scheme("main", &req, system_scheme)
            .expect("默认启动参数解析必须成功");
        assert_eq!(params.window_theme, None);
        assert_eq!(params.color_scheme, expected_scheme);
    }

    let cases = [
        (
            AppearanceMode::Dark,
            StudioTheme::SakuraSky,
            "light",
            false,
            "dark",
        ),
        (
            AppearanceMode::Light,
            StudioTheme::StarlightMonitor,
            "dark",
            false,
            "light",
        ),
        (
            AppearanceMode::System,
            StudioTheme::VdsfOverdrive,
            "light",
            true,
            "light",
        ),
    ];
    for (appearance_mode, theme, sys, expect_follow, expect_scheme) in cases {
        let prefs = StudioPreferences {
            appearance_mode,
            theme,
            ..StudioPreferences::default()
        };
        let req =
            LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(&prefs, sys);
        assert_eq!(req.follow_system, expect_follow);
        assert_eq!(req.color_scheme.as_deref(), Some(expect_scheme));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_system_prefers_dark_matches_os_global_defaults() {
    let output = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .expect("调用 macOS defaults 命令必须成功");
    let expected_dark =
        output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "Dark";
    assert_eq!(
        system_prefers_dark(),
        expected_dark,
        "system_prefers_dark() 必须与 macOS AppleInterfaceStyle 真实系统设置完全一致"
    );
    assert_eq!(
        system_color_scheme_str(),
        if expected_dark { "dark" } else { "light" }
    );
}

#[test]
fn redundant_native_apply_is_skipped_when_resolved_window_params_match() {
    let runtime = LiquidGlassRuntimeState::default();
    let startup_req = LiquidGlassApplyRequest {
        enabled: true,
        mode: "liquid".to_owned(),
        intensity: Some("balanced".to_owned()),
        color_scheme: Some("dark".to_owned()),
        tint_hex: None,
        corner_radius: Some(DEFAULT_POPOVER_CORNER_RADIUS_PX),
        follow_system: true,
    };
    runtime
        .record_request(&startup_req)
        .expect("记录冷启动配置必须成功");
    runtime.set_active(true);

    let hydrated_req = LiquidGlassApplyRequest {
        tint_hex: Some("#090c13".to_owned()),
        ..startup_req.clone()
    };
    let main_same =
        resolve_window_glass_params_with_system_scheme("main", &hydrated_req, "dark").unwrap();
    let popover_same =
        resolve_window_glass_params_with_system_scheme("popover", &hydrated_req, "dark").unwrap();
    assert!(should_skip_redundant_native_apply(
        &runtime,
        &main_same,
        &popover_same,
        "dark"
    ));

    let vivid_req = LiquidGlassApplyRequest {
        intensity: Some("vivid".to_owned()),
        ..startup_req
    };
    let main_vivid =
        resolve_window_glass_params_with_system_scheme("main", &vivid_req, "dark").unwrap();
    let popover_vivid =
        resolve_window_glass_params_with_system_scheme("popover", &vivid_req, "dark").unwrap();
    assert!(!should_skip_redundant_native_apply(
        &runtime,
        &main_vivid,
        &popover_vivid,
        "dark"
    ));
}

#[test]
fn macos_config_override_enables_private_api_transparent_and_overlay_titlebar() {
    let base_raw = include_str!("../../tauri.conf.json");
    let base_parsed: serde_json::Value =
        serde_json::from_str(base_raw).expect("tauri.conf.json 必须是合法 JSON");
    let base_main = base_parsed["app"]["windows"]
        .as_array()
        .expect("tauri.conf.json 必须包含 app.windows 数组")
        .iter()
        .find(|w| w["label"] == "main")
        .expect("tauri.conf.json 必须声明 main 窗口");
    assert_eq!(base_main["visible"], false);
    assert_eq!(base_parsed["app"]["macOSPrivateApi"], true);

    let raw = include_str!("../../tauri.macos.conf.json");
    let parsed: serde_json::Value =
        serde_json::from_str(raw).expect("tauri.macos.conf.json 必须是合法 JSON");
    assert!(
        parsed["app"].get("macOSPrivateApi").is_none(),
        "tauri.macos.conf.json 不得重复声明基础配置已有的 app.macOSPrivateApi"
    );
    let windows = parsed["app"]["windows"]
        .as_array()
        .expect("tauri.macos.conf.json 必须包含 app.windows 数组");
    let main = windows
        .iter()
        .find(|w| w["label"] == "main")
        .expect("tauri.macos.conf.json 必须声明 main 窗口");
    assert_eq!(main["visible"], false);
    assert_eq!(main["transparent"], true);
    assert_eq!(main["titleBarStyle"], "Overlay");
    assert_eq!(main["hiddenTitle"], true);
    assert_eq!(main["url"], "index.html");
    assert_eq!(main["width"], 1220);
    assert_eq!(main["height"], 780);

    let macos_bundle = &parsed["bundle"]["macOS"];
    assert_eq!(
        macos_bundle["entitlements"],
        "../../../packaging/macos/Entitlements.plist"
    );
    assert_eq!(macos_bundle["infoPlist"], "Info.macos.plist");
    assert_eq!(macos_bundle["minimumSystemVersion"], "14.0");

    let macos_plist = include_str!("../../Info.macos.plist");
    assert!(macos_plist.contains("<key>NSBluetoothAlwaysUsageDescription</key>"));
    assert!(macos_plist.contains("<key>NSMicrophoneUsageDescription</key>"));
    assert!(!macos_plist.contains("UIBackgroundModes"));
    assert!(!macos_plist.contains("UISupportedExternalAccessoryProtocols"));
}

#[test]
fn applying_guard_tracks_nested_depth_without_premature_clear() {
    let state = LiquidGlassRuntimeState::default();
    assert!(!state.is_applying());

    let outer = state.enter_applying();
    assert!(state.is_applying());

    {
        let inner = state.enter_applying();
        assert!(state.is_applying());
        drop(inner);
        assert!(
            state.is_applying(),
            "释放内层 ApplyingGuard 后外层仍持有时必须保持 applying=true"
        );
    }

    assert!(state.is_applying());
    drop(outer);
    assert!(
        !state.is_applying(),
        "全部嵌套 ApplyingGuard 释放后才应回到 applying=false"
    );
}
