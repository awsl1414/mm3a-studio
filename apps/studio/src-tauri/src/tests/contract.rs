#![allow(unused_imports)]
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mm3a_core::{
    AmbientEffectIntensity, AmbientVisualEffect, CoreError, NotificationCategoryPreferences,
    NotificationPreferences, OtaError, StudioLocale, StudioTheme,
};
use mm3a_fot::FotError;
use mm3a_protocol::{
    DebugRingLog, DeviceCapabilities, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig,
    LedMode, PeqBand, ProtocolError, SleepConfig,
};
use serde::{Deserialize, Serialize};

use super::fixtures::*;
use super::harness::*;
use crate::dto::{
    AiStatusDto, CommunityRegionDto, CommunityRegisterResultDto, DebugRamSnapshotDto,
    DebugRingEventDto, MaintenanceReportDto, NotificationCategoryDto, NotificationPermissionDto,
    NotificationSkipReasonDto, PlatformCapabilities, PlatformFormFactor,
    SendSystemNotificationRequest,
};
use crate::error::{CommandError, ErrorCode};
use crate::notifications::{
    DEVICE_CONNECTION_COOLDOWN_MS, NotificationRuntimeState, TRAY_MINIMIZE_HINT_DEDUPE_KEY,
    evaluate_dispatch_gate,
};
use crate::prefs_store::FilePreferenceStore;
use crate::state::{
    StorageMaintenanceState, StudioSnapshotDto, StudioState, VisualPreferencesDto,
    default_peq_bands, require_daemon_rpc_bool, require_daemon_rpc_u8, require_daemon_rpc_u16,
    volume_step_to_db,
};
use crate::switch_policy::{SwitchPolicyEntry, switch_policy_table_for_track};
#[cfg(desktop)]
use crate::tray::{
    CloseOrQuitDecision, POPOVER_BLUR_DEBOUNCE, POPOVER_BLUR_DEBOUNCE_WAYLAND, POPOVER_WINDOW_SIZE,
    PopoverAction, PopoverToggleTracker, decide_close_or_quit, popover_blur_debounce, tray_strings,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StudioContractFixture {
    schema_version: String,
    sample_snapshot: StudioSnapshotDto,
    mobile_ios_platform: PlatformCapabilities,
    mobile_android_platform: PlatformCapabilities,
    stock_capabilities: DeviceCapabilities,
    v2_lite_capabilities: DeviceCapabilities,
    v2_full_capabilities: DeviceCapabilities,
    v2_debug_capabilities: DeviceCapabilities,
    stock_switch_policies: Vec<SwitchPolicyEntry>,
    v2_lite_switch_policies: Vec<SwitchPolicyEntry>,
    v2_full_switch_policies: Vec<SwitchPolicyEntry>,
    v2_debug_switch_policies: Vec<SwitchPolicyEntry>,
    sample_errors: Vec<CommandError>,
    sample_preferences: VisualPreferencesDto,
    community_auth_commands: Vec<String>,
    sample_community_register_result: CommunityRegisterResultDto,
    sample_debug_ram_snapshot: DebugRamSnapshotDto,
    sample_ai_status: AiStatusDto,
    sample_maintenance_report: MaintenanceReportDto,
}

fn sample_debug_ram_fixture() -> DebugRamSnapshotDto {
    DebugRamSnapshotDto {
        captured_at: "2026-01-01T00:00:00Z".to_owned(),
        firmware_track: FirmwareTrack::V2Debug,
        nvram_page0_hex: "56 32 01 3A B0 04 A8 F8 FA FC 01 00 00 00 00 4D".to_owned(),
        v2_cfg_crc8_hex: "0x4D".to_owned(),
        v2_flags_hex: "0x3A".to_owned(),
        active_source_code: 1,
        bt_state_code: Some(0),
        bt_codec_code: Some(1),
        bt_latency_ms: Some(60),
        bt_link_count: Some(1),
        sample_rate_hz: Some(96_000),
        registers: Vec::new(),
        ring_log_head: Some(2),
        ring_log_hex: Some("02 E1 D1 00 00 00".to_owned()),
        ring_log_events: Some(
            DebugRingLog {
                head: 2,
                entries: [0xE1, 0xD1, 0x00, 0x00, 0x00],
            }
            .chronological_entries()
            .into_iter()
            .map(|(slot, raw_byte, evt)| DebugRingEventDto {
                slot: u8::try_from(slot).unwrap_or(0),
                raw_byte,
                raw_hex: format!("0x{raw_byte:02X}"),
                category: evt.category().to_owned(),
                name: evt.code_name().to_owned(),
            })
            .collect(),
        ),
        regions_raw_hex: Some(BTreeMap::from([
            ("ring_log".to_owned(), "02 E1 D1 00 00 00".to_owned()),
            (
                "v2_cfg_ram".to_owned(),
                "56 32 01 3A B0 04 A8 F8 FA FC 01 00 00 00 00 4D".to_owned(),
            ),
        ])),
        debug_agent_armed: None,
    }
}

fn sample_ai_and_maintenance_fixtures() -> (AiStatusDto, MaintenanceReportDto) {
    let mut status = mm3a_ai::AiConfig {
        enabled: true,
        active_profile_id: Some("ai-openai-main".to_owned()),
        profiles: vec![mm3a_ai::AiModelProfile {
            id: "ai-openai-main".to_owned(),
            name: "OpenAI Main".to_owned(),
            provider_kind: mm3a_ai::AiProviderKind::OpenAiResponses,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-5-mini".to_owned(),
            available_models: vec!["gpt-5-mini".to_owned(), "gpt-4.1-mini".to_owned()],
            api_key: mm3a_ai::AiSecretKey::new("sk-contract-sample-9876"),
            timeout_ms: mm3a_ai::DEFAULT_AI_TIMEOUT_MS,
            last_test_ok: Some(true),
            last_latency_ms: Some(42),
        }],
        ..mm3a_ai::AiConfig::default()
    }
    .to_status_summary();
    status.secret_storage_backend = mm3a_ai::AiSecretStorageBackend::OsKeyring;
    let report = MaintenanceReportDto {
        ran_at_ms: 1_767_225_600_000,
        previous_app_version: Some("0.1.0".to_owned()),
        current_app_version: "0.1.0".to_owned(),
        schema_version: mm3a_storage::LATEST_SCHEMA_VERSION,
        db_integrity_ok: true,
        corrupt_db_recovered: false,
        upgrade_hooks_ran: Vec::new(),
        orphaned_blobs_removed: 1,
        stale_cache_files_removed: 2,
        stale_backups_pruned: 1,
        bytes_freed: 16_384,
        wal_checkpointed: true,
        storage_stats: mm3a_storage::StorageStats {
            peq_profiles: 4,
            custom_target_curves: 2,
            room_measurements: 1,
            community_favorites_cache: 3,
            ai_conversations: 2,
            ai_messages: 8,
            app_kv_state: 6,
            asset_blobs: 1,
            db_bytes: 98_304,
            blobs_bytes: 49_152,
            cache_bytes: 12_288,
        },
    };
    (status, report)
}

fn canonical_contract_fixture() -> StudioContractFixture {
    let (sample_ai_status, sample_maintenance_report) = sample_ai_and_maintenance_fixtures();
    StudioContractFixture {
        schema_version: "1.0.0".to_owned(),
        sample_snapshot: StudioSnapshotDto::canonical_contract_sample(),
        mobile_ios_platform: PlatformCapabilities::for_os("ios"),
        mobile_android_platform: PlatformCapabilities::for_os("android"),
        stock_capabilities: DeviceCapabilities::for_track(FirmwareTrack::Stock125),
        v2_lite_capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Lite),
        v2_full_capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Full),
        v2_debug_capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Debug),
        stock_switch_policies: switch_policy_table_for_track(FirmwareTrack::Stock125),
        v2_lite_switch_policies: switch_policy_table_for_track(FirmwareTrack::V2Lite),
        v2_full_switch_policies: switch_policy_table_for_track(FirmwareTrack::V2Full),
        v2_debug_switch_policies: switch_policy_table_for_track(FirmwareTrack::V2Debug),
        sample_errors: vec![
            CommandError::flash_protection_blocked(
                "set_master_volume",
                "原厂 1.2.5 下高频音量写入会擦写不可更换的内部 SPI NOR Flash（ADR-002）；已硬锁止，请升级至 v2-lite/v2-full",
            ),
            CommandError::unsupported_capability(
                "auto_sleep",
                FirmwareTrack::V2Full,
                FirmwareTrack::V2Lite,
            ),
            CommandError::invalid_args(
                "PRE_GAIN 必须严格限制在 [-128, 0] dB 内（严禁正增益防削波，E-07），实际为 3 dB",
                Some(
                    serde_json::json!({ "reason": "pre_gain_out_of_range", "preGainDb": 3.0, "minDb": -128.0, "maxDb": 0.0 }),
                ),
            ),
            CommandError::from(mm3a_community::CommunityError::PhonePasswordUnsupported),
        ],
        sample_preferences: VisualPreferencesDto {
            theme: StudioTheme::SakuraSky,
            locale: StudioLocale::ZhCn,
            overdrive_unlocked: false,
            pure_monitor_mode: false,
            minimize_to_tray: true,
            launch_at_login: false,
            auto_reconnect_on_wake: true,
            app_update: mm3a_core::AppUpdatePreferences {
                auto_check_on_startup: true,
                include_prereleases: false,
                skipped_version: None,
            },
            ..VisualPreferencesDto::default()
        },
        community_auth_commands: vec![
            "community_send_email_code".to_owned(),
            "community_register".to_owned(),
            "open_community_web".to_owned(),
        ],
        sample_community_register_result: CommunityRegisterResultDto {
            region: CommunityRegionDto::Cn,
            username: "demo_listener".to_owned(),
            email_hint: "us***@example.invalid".to_owned(),
        },
        sample_debug_ram_snapshot: sample_debug_ram_fixture(),
        sample_ai_status,
        sample_maintenance_report,
    }
}

#[test]
fn contract_fixture_matches_rust_dto_serialization_exactly() {
    let raw = include_str!("../../../src/lib/__fixtures__/studio-contract.fixture.json");
    let parsed_json: serde_json::Value =
        serde_json::from_str(raw).expect("契约夹具 JSON 格式必须合法");
    let expected = canonical_contract_fixture();
    let expected_json = serde_json::to_value(&expected).expect("序列化权威 Rust DTO 失败");
    assert_eq!(
        parsed_json, expected_json,
        "studio-contract.fixture.json 与 Rust StudioSnapshotDto/CommandError 发生漂移，请同步更新"
    );

    let roundtrip: StudioContractFixture =
        serde_json::from_str(raw).expect("契约夹具必须可完整反序列化为 Rust 强类型 DTO");
    assert_eq!(roundtrip, expected);
}

#[test]
fn platform_capabilities_five_platform_truth_table_is_exact() {
    let macos = PlatformCapabilities::for_os("macos");
    assert_eq!(macos.os, "macos");
    assert_eq!(macos.form_factor, PlatformFormFactor::Desktop);
    assert!(!macos.is_mobile);
    assert!(macos.supports_usb_hid);
    assert!(macos.supports_ble);
    assert!(macos.supports_tray);
    assert!(macos.supports_desktop_mascot);
    assert!(macos.supports_global_shortcuts);
    assert!(macos.supports_daemon_cli);
    assert!(macos.supports_native_glass);
    assert!(macos.supports_ambient_particles);
    assert!(macos.supports_debug_workbench);
    assert!(macos.supports_offline_firmware_build);

    for os in ["windows", "linux"] {
        let caps = PlatformCapabilities::for_os(os);
        assert_eq!(caps.os, os);
        assert_eq!(caps.form_factor, PlatformFormFactor::Desktop);
        assert!(!caps.is_mobile);
        assert!(caps.supports_usb_hid);
        assert!(caps.supports_ble);
        assert!(caps.supports_tray);
        assert!(caps.supports_desktop_mascot);
        assert!(caps.supports_global_shortcuts);
        assert!(caps.supports_daemon_cli);
        assert!(!caps.supports_native_glass);
        assert!(caps.supports_ambient_particles);
        assert!(caps.supports_debug_workbench);
        assert!(caps.supports_offline_firmware_build);
    }

    let android = PlatformCapabilities::for_os("android");
    assert_eq!(android.os, "android");
    assert_eq!(android.form_factor, PlatformFormFactor::Mobile);
    assert!(android.is_mobile);
    assert!(!android.supports_usb_hid);
    assert!(android.supports_ble);
    assert!(!android.supports_tray);
    assert!(!android.supports_desktop_mascot);
    assert!(!android.supports_global_shortcuts);
    assert!(!android.supports_daemon_cli);
    assert!(!android.supports_native_glass);
    assert!(!android.supports_ambient_particles);
    assert!(!android.supports_debug_workbench);
    assert!(!android.supports_offline_firmware_build);

    let ios = PlatformCapabilities::for_os("ios");
    assert_eq!(ios.os, "ios");
    assert_eq!(ios.form_factor, PlatformFormFactor::Mobile);
    assert!(ios.is_mobile);
    assert!(!ios.supports_usb_hid);
    assert!(ios.supports_ble);
    assert!(!ios.supports_tray);
    assert!(!ios.supports_desktop_mascot);
    assert!(!ios.supports_global_shortcuts);
    assert!(!ios.supports_daemon_cli);
    assert!(!ios.supports_native_glass);
    assert!(!ios.supports_ambient_particles);
    assert!(!ios.supports_debug_workbench);
    assert!(!ios.supports_offline_firmware_build);

    for os in ["macos", "windows", "linux", "android", "ios"] {
        let caps = PlatformCapabilities::for_os(os);
        assert_eq!(
            caps.is_mobile,
            caps.form_factor == PlatformFormFactor::Mobile
        );
        let serialized = serde_json::to_value(&caps).expect("serialize PlatformCapabilities");
        let obj = serialized
            .as_object()
            .expect("PlatformCapabilities must serialize as JSON object");
        assert_eq!(obj.len(), 13);
        let reparsed: PlatformCapabilities =
            serde_json::from_value(serialized).expect("deserialize PlatformCapabilities");
        assert_eq!(reparsed, caps);
    }

    let current = PlatformCapabilities::current();
    assert_eq!(current, PlatformCapabilities::for_os(std::env::consts::OS));

    let mobile_err = CommandError::unsupported_platform_capability(
        "offline_firmware_build",
        "unsupported_platform",
        "当前移动平台不支持离线固件构建",
    );
    assert_eq!(mobile_err.code, ErrorCode::UnsupportedCapability);
    assert_eq!(error_reason(&mobile_err), Some("unsupported_platform"));
}

#[test]
fn revision_increments_monotonically_and_stays_unchanged_on_error() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let initial = state.snapshot().unwrap();
    assert_eq!(initial.revision, 1);
    assert_eq!(initial.master_volume_max, 100);
    assert_eq!(initial.master_volume, 75);

    let after_vol = state.set_master_volume(88).unwrap();
    assert_eq!(after_vol.revision, 2);
    assert_eq!(after_vol.master_volume, 88);
    assert!(
        (after_vol.volume_db - crate::snapshot::model::volume_step_to_db_for_max(88, 100)).abs()
            < f32::EPSILON
    );

    let err = state.set_master_volume(101).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&err), Some("master_volume_out_of_range"));
    assert_eq!(state.snapshot().unwrap().revision, 2);

    let after_src = state.set_input_source(InputSource::Optical).unwrap();
    assert_eq!(after_src.revision, 3);
    assert_eq!(after_src.input_source, InputSource::Optical);
    assert_eq!(after_src.stream.transport, "OPT");
}

#[test]
fn stock125_enforces_flash_protection_and_capability_guards() {
    let state = StudioState::with_track(FirmwareTrack::Stock125);
    let snap = state.snapshot().unwrap();
    assert!(snap.capabilities.has_stock_pre_gain_flash_wear_bug);
    assert!(!snap.capabilities.supports_hid_input_switch);
    assert!(!snap.capabilities.supports_hid_auto_sleep);

    let vol_err = state.set_master_volume(10).unwrap_err();
    assert_eq!(vol_err.code, ErrorCode::FlashProtectionBlocked);
    assert_eq!(error_reason(&vol_err), Some("flash_wear_guard"));
    assert!(vol_err.recoverable);

    let mute_err = state.set_mute(true).unwrap_err();
    assert_eq!(mute_err.code, ErrorCode::FlashProtectionBlocked);

    let input_err = state.set_input_source(InputSource::Aux).unwrap_err();
    assert_eq!(input_err.code, ErrorCode::UnsupportedCapability);
    assert_eq!(error_reason(&input_err), Some("unsupported_capability"));

    let sleep_err = state
        .set_auto_sleep(SleepConfig {
            auto_sleep_enabled: false,
            timeout_sec: 0,
            off_timer_enabled: false,
            off_timer_minutes: 0,
        })
        .unwrap_err();
    assert_eq!(sleep_err.code, ErrorCode::UnsupportedCapability);

    let rgb_err = state
        .set_led_state(LedConfig::from_mode(
            LedMode::CustomRgb,
            120,
            [255, 100, 50],
            true,
        ))
        .unwrap_err();
    assert_eq!(rgb_err.code, ErrorCode::UnsupportedCapability);

    // 原厂 1.2.5 支持简单 LED 熄屏（HID 0x28）与 BLE F30 左右互换。
    let blackout_ok = state
        .set_led_state(LedConfig::from_mode(
            LedMode::Stock,
            0,
            [255, 255, 255],
            false,
        ))
        .unwrap();
    assert_eq!(blackout_ok.led.brightness, 0);

    let lr_ok = state.set_lr_reverse(true).unwrap();
    assert!(lr_ok.lr_reverse);
}

#[test]
fn v2_lite_and_v2_debug_capabilities_match_protocol_ssot() {
    let lite = StudioState::with_track(FirmwareTrack::V2Lite);
    assert!(
        !lite
            .snapshot()
            .unwrap()
            .capabilities
            .has_stock_pre_gain_flash_wear_bug
    );
    assert!(lite.set_input_source(InputSource::Bluetooth).is_ok());
    // V2Lite 使用 UAC1 FU2 系统音量，不含 HID 0x24 / F31 主音量与静音通道。
    assert_eq!(
        lite.set_master_volume(8).unwrap_err().code,
        ErrorCode::UnsupportedCapability
    );
    assert_eq!(
        lite.set_mute(true).unwrap_err().code,
        ErrorCode::UnsupportedCapability
    );
    // V2Lite USB 下支持纯 RAM 倒计时关机（HID 0x2E），不依赖 v2-full auto_sleep。
    let lite_off = lite.set_off_timer(true, 30).unwrap();
    assert!(lite_off.sleep.off_timer_enabled);
    assert_eq!(lite_off.sleep.off_timer_minutes, 30);
    assert_eq!(
        lite.set_boot_default_input(Some(InputSource::Usb))
            .unwrap_err()
            .code,
        ErrorCode::UnsupportedCapability
    );
    assert_eq!(
        lite.set_lr_balance(0.5).unwrap_err().code,
        ErrorCode::UnsupportedCapability
    );

    let debug = StudioState::with_track(FirmwareTrack::V2Debug);
    let snap = debug.snapshot().unwrap();
    assert_eq!(snap.firmware_track, FirmwareTrack::V2Debug);
    let mut expected_debug_caps = DeviceCapabilities::for_track(FirmwareTrack::V2Debug);
    expected_debug_caps.master_vol_max = mm3a_protocol::constants::MASTER_VOL_MAX_FINE;
    expected_debug_caps.firmware_build_rev = Some(mm3a_fot::bundled_v2_build_revision());
    assert_eq!(snap.capabilities, expected_debug_caps);
    assert_eq!(snap.master_volume_max, 100);
    assert!(
        debug
            .set_boot_default_input(Some(InputSource::Coax))
            .is_ok()
    );
    assert!(debug.set_mono_downmix(true).is_ok());
}

#[cfg(desktop)]
#[test]
fn tray_strings_cover_zh_cn_and_en_us_without_cjk_leak_in_english() {
    let zh = tray_strings(StudioLocale::ZhCn);
    let en = tray_strings(StudioLocale::EnUs);

    for text in [
        zh.open_popover_label,
        zh.open_main_label,
        zh.quit_label,
        zh.tooltip,
        zh.main_window_title,
        zh.popover_window_title,
    ] {
        assert_ne!(text.trim(), "");
    }

    for text in [
        en.open_popover_label,
        en.open_main_label,
        en.quit_label,
        en.tooltip,
        en.main_window_title,
        en.popover_window_title,
    ] {
        assert_ne!(text.trim(), "");
        assert!(
            !text
                .chars()
                .any(|ch| ('\u{4E00}'..='\u{9FFF}').contains(&ch)),
            "英文托盘/窗口标题不得残留中文字符：{text}"
        );
    }
}

#[cfg(desktop)]
#[test]
fn popover_debounce_prevents_blur_then_tray_click_reopen_race() {
    let mut tracker = PopoverToggleTracker::default();
    let t0 = Instant::now();

    // 首次点击托盘：正常展开浮窗。
    assert_eq!(tracker.decide_on_tray_click(false, t0), PopoverAction::Show);

    // 展开后 40 ms 内收到瞬态 Focused(false)：应忽略，防止刚打开就闪烁关闭。
    assert!(!tracker.should_hide_on_blur(t0 + Duration::from_millis(40)));

    // 稳定展示 500 ms 后点击托盘图标，系统先发 Focused(false) 隐藏，随后 30 ms 发 TrayIconEvent::Click。
    let t_blur = t0 + Duration::from_millis(500);
    assert!(tracker.should_hide_on_blur(t_blur));
    assert_eq!(
        tracker.decide_on_tray_click(false, t_blur + Duration::from_millis(30)),
        PopoverAction::Ignore
    );

    // 超过防抖窗口（>= 180 ms）再次点击托盘：恢复正常展开。
    assert_eq!(
        tracker.decide_on_tray_click(
            false,
            t_blur + POPOVER_BLUR_DEBOUNCE + Duration::from_millis(20)
        ),
        PopoverAction::Show
    );
}

#[test]
fn firmware_update_status_covers_all_four_states_and_disconnected_bundled_metadata() {
    use crate::snapshot::{FirmwareUpdateState, FirmwareUpdateStatusDto};

    let bundled_rev = mm3a_fot::bundled_v2_build_revision();
    let bundled_tag = mm3a_fot::bundled_v2_release_tag();
    let bundled_at = mm3a_fot::bundled_v2_released_at();
    assert!(bundled_rev >= 3, "当前内嵌自定义固件构建号应 >= 3");
    assert_eq!(bundled_tag, "v2-r3");
    assert_ne!(bundled_at, "");

    // 1. Disconnected snapshot 依然完整暴露本机内置固件修订信息，不误报 update_available。
    let disconnected = StudioSnapshotDto::disconnected(PlatformCapabilities::for_os("macos"));
    assert_eq!(
        disconnected.firmware_update.state,
        FirmwareUpdateState::UnknownDisconnected
    );
    assert!(!disconnected.firmware_update.update_available);
    assert_eq!(disconnected.firmware_update.installed_build_rev, None);
    assert_eq!(disconnected.firmware_update.bundled_build_rev, bundled_rev);
    assert_eq!(
        disconnected.firmware_update.bundled_release_tag,
        bundled_tag
    );
    assert_eq!(disconnected.firmware_update.bundled_released_at, bundled_at);

    // 2. Stock125 已连接：StockOptionalUpgrade，绝不置位 update_available 骚扰原厂用户。
    let stock = FirmwareUpdateStatusDto::evaluate(true, FirmwareTrack::Stock125, None);
    assert_eq!(stock.state, FirmwareUpdateState::StockOptionalUpgrade);
    assert!(!stock.update_available);
    assert_eq!(stock.installed_build_rev, None);

    // 3. 旧版自定义 v2（Some(0) 早期无自报、Some(1) r1 与 Some(2) r2）均触发 UpdateAvailable。
    for track in [
        FirmwareTrack::V2Lite,
        FirmwareTrack::V2Full,
        FirmwareTrack::V2Debug,
    ] {
        for old_rev in [Some(0), Some(1), Some(2)] {
            let status = FirmwareUpdateStatusDto::evaluate(true, track, old_rev);
            assert_eq!(status.state, FirmwareUpdateState::UpdateAvailable);
            assert!(status.update_available);
            assert_eq!(status.installed_build_rev, old_rev);
            assert_eq!(status.bundled_build_rev, bundled_rev);
            assert_eq!(status.bundled_release_tag, bundled_tag);
        }

        // 4. 已升级至最新内置修订号（Some(2)）收敛为 UpToDate，关闭全部更新角标。
        let latest = FirmwareUpdateStatusDto::evaluate(true, track, Some(bundled_rev));
        assert_eq!(latest.state, FirmwareUpdateState::UpToDate);
        assert!(!latest.update_available);
        assert_eq!(latest.installed_build_rev, Some(bundled_rev));

        // 5. 纯 BLE 非蓝牙背景态跳过 F23 op 0x03 时 installed_build_rev == None：
        //    诚实标记为 UnverifiedInBackground，绝不对已是最新 r2 的设备误报 update_available == true，亦不伪造 UpToDate。
        let deferred = FirmwareUpdateStatusDto::evaluate(true, track, None);
        assert_eq!(deferred.state, FirmwareUpdateState::UnverifiedInBackground);
        assert!(!deferred.update_available);
        assert_eq!(deferred.installed_build_rev, None);
        assert_eq!(deferred.bundled_build_rev, bundled_rev);
        assert_eq!(deferred.bundled_release_tag, bundled_tag);
    }
}
