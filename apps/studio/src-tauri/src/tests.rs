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

#[allow(clippy::too_many_lines)]
fn canonical_contract_fixture() -> StudioContractFixture {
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
                Some(serde_json::json!({
                    "reason": "pre_gain_out_of_range",
                    "preGainDb": 3.0,
                    "minDb": -128.0,
                    "maxDb": 0.0,
                })),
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
        sample_debug_ram_snapshot: DebugRamSnapshotDto {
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
        },
        sample_ai_status: {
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
            status
        },
        sample_maintenance_report: MaintenanceReportDto {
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
        },
    }
}

fn error_reason(err: &CommandError) -> Option<&str> {
    err.details.as_ref()?.get("reason")?.as_str()
}

#[test]
fn contract_fixture_matches_rust_dto_serialization_exactly() {
    let raw = include_str!("../../src/lib/__fixtures__/studio-contract.fixture.json");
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
    assert!(android.supports_usb_hid);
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

    let after_vol = state.set_master_volume(14).unwrap();
    assert_eq!(after_vol.revision, 2);
    assert_eq!(after_vol.master_volume, 14);
    assert!((after_vol.volume_db - volume_step_to_db(14)).abs() < f32::EPSILON);

    let err = state.set_master_volume(99).unwrap_err();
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
    assert_eq!(
        snap.capabilities,
        DeviceCapabilities::for_track(FirmwareTrack::V2Debug)
    );
    assert!(
        debug
            .set_boot_default_input(Some(InputSource::Coax))
            .is_ok()
    );
    assert!(debug.set_mono_downmix(true).is_ok());
}

#[test]
fn apply_peq_bands_validates_atomically_and_blocks_positive_pre_gain() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let mut bands = default_peq_bands();
    bands[1] = PeqBand {
        index: 1,
        freq_hz: 125,
        q: 2.0,
        gain_db: -3.2,
        filter_type: FilterType::Peaking,
    };
    bands[4] = PeqBand {
        index: 4,
        freq_hz: 1000,
        q: 1.2,
        gain_db: 2.5,
        filter_type: FilterType::HighShelf,
    };

    // 正值 pre_gain_db 必须拒绝（勘误 E-07）。
    let pos_err = state.apply_peq_bands(bands.clone(), 0.5, true).unwrap_err();
    assert_eq!(pos_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&pos_err), Some("pre_gain_out_of_range"));

    // 空频段列表或超出设备能力上限（V2Full 为 18 段，V2Lite 为 8 段）必须拒绝。
    let empty_err = state.apply_peq_bands(vec![], -2.5, true).unwrap_err();
    assert_eq!(empty_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&empty_err), Some("peq_band_count_invalid"));

    let lite = StudioState::with_track(FirmwareTrack::V2Lite);
    let mut nine_bands = bands.clone();
    nine_bands.push(PeqBand::flat(8, 16_000));
    let overflow_lite_err = lite.apply_peq_bands(nine_bands, -2.5, true).unwrap_err();
    assert_eq!(overflow_lite_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&overflow_lite_err),
        Some("peq_band_count_invalid")
    );

    // 重复索引必须拒绝。
    let mut dup = bands.clone();
    dup[2].index = 1;
    let dup_err = state.apply_peq_bands(dup, -2.5, true).unwrap_err();
    assert_eq!(dup_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&dup_err), Some("peq_band_index_duplicate"));

    // 合法 8 段与合法 18 段 + 合法负余量原子生效。
    let ok = state.apply_peq_bands(bands, -2.5, true).unwrap();
    assert_eq!(ok.eq_preset, EqPreset::CustomPeq);
    assert!((ok.pre_gain_db - (-2.5)).abs() < 1e-4);
    assert_eq!(ok.peq_bands[4].filter_type, FilterType::HighShelf);

    let bands_18: Vec<PeqBand> = (0..18_u8)
        .map(|i| PeqBand {
            index: i,
            freq_hz: 30 + u16::from(i) * 150,
            q: 1.4,
            gain_db: if i == 17 { -2.0 } else { 0.0 },
            filter_type: FilterType::Peaking,
        })
        .collect();
    let ok_18 = state.apply_peq_bands(bands_18, -2.0, true).unwrap();
    assert_eq!(ok_18.peq_bands.len(), 18);
    assert_eq!(ok_18.capabilities.max_peq_bands, 18);
    assert!((ok_18.peq_bands[17].gain_db - (-2.0)).abs() < 1e-4);
}

#[test]
fn visual_preferences_and_minimize_to_tray_sync_cleanly() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    assert!(state.minimize_to_tray());
    assert_eq!(state.locale(), StudioLocale::ZhCn);

    let (snap1, prefs1) = state.set_minimize_to_tray(false).unwrap();
    assert!(!state.minimize_to_tray());
    assert!(!prefs1.minimize_to_tray);
    assert_eq!(snap1.revision, 2);

    let (snap2, prefs2) = state
        .set_visual_preferences(VisualPreferencesDto {
            theme: StudioTheme::VdsfOverdrive,
            locale: StudioLocale::EnUs,
            overdrive_unlocked: false,
            pure_monitor_mode: true,
            minimize_to_tray: true,
            launch_at_login: true,
            auto_reconnect_on_wake: true,
            ..VisualPreferencesDto::default()
        })
        .unwrap();
    assert_eq!(prefs2.theme, StudioTheme::VdsfOverdrive);
    assert_eq!(prefs2.locale, StudioLocale::EnUs);
    assert_eq!(state.locale(), StudioLocale::EnUs);
    assert!(prefs2.overdrive_unlocked);
    assert!(prefs2.pure_monitor_mode);
    assert!(state.minimize_to_tray());
    assert_eq!(snap2.revision, 3);
}

#[test]
fn file_preference_store_persists_locale_and_theme_across_restart() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "mm3a-studio-prefs-test-{}-{nanos}",
        std::process::id()
    ));
    let prefs_path = dir.join("preferences.json");

    {
        let store = Arc::new(FilePreferenceStore::new(prefs_path.clone()));
        let state = StudioState::with_track_and_store(FirmwareTrack::V2Full, store);
        assert_eq!(state.locale(), StudioLocale::ZhCn);

        let (_, saved) = state
            .set_visual_preferences(VisualPreferencesDto {
                theme: StudioTheme::StarlightMonitor,
                appearance_mode: mm3a_core::AppearanceMode::Dark,
                locale: StudioLocale::EnUs,
                overdrive_unlocked: false,
                pure_monitor_mode: true,
                minimize_to_tray: false,
                launch_at_login: true,
                auto_reconnect_on_wake: false,
                ambient_effect: AmbientVisualEffect::StarlightAurora,
                ambient_effect_intensity: AmbientEffectIntensity::Vivid,
                festive_easter_eggs_enabled: false,
                ..VisualPreferencesDto::default()
            })
            .unwrap();
        assert_eq!(saved.locale, StudioLocale::EnUs);
        assert_eq!(saved.theme, StudioTheme::StarlightMonitor);
        assert_eq!(saved.appearance_mode, mm3a_core::AppearanceMode::Dark);
        assert_eq!(saved.ambient_effect, AmbientVisualEffect::StarlightAurora);
        assert_eq!(
            saved.ambient_effect_intensity,
            AmbientEffectIntensity::Vivid
        );
        assert!(!saved.festive_easter_eggs_enabled);
    }

    // 模拟应用重启：新建 StudioState 挂载同一磁盘文件，应恢复 en-US 与 StarlightMonitor，而非被默认值覆盖。
    {
        let store = Arc::new(FilePreferenceStore::new(prefs_path.clone()));
        let reloaded = StudioState::with_track_and_store(FirmwareTrack::V2Full, store);
        let snap = reloaded.snapshot().unwrap();
        assert_eq!(reloaded.locale(), StudioLocale::EnUs);
        assert_eq!(snap.preferences.locale, StudioLocale::EnUs);
        assert_eq!(snap.preferences.theme, StudioTheme::StarlightMonitor);
        assert_eq!(
            snap.preferences.appearance_mode,
            mm3a_core::AppearanceMode::Dark
        );
        assert!(snap.preferences.pure_monitor_mode);
        assert!(!snap.preferences.minimize_to_tray);
        assert!(snap.preferences.launch_at_login);
        assert!(!snap.preferences.auto_reconnect_on_wake);
        assert_eq!(
            snap.preferences.ambient_effect,
            AmbientVisualEffect::StarlightAurora
        );
        assert_eq!(
            snap.preferences.ambient_effect_intensity,
            AmbientEffectIntensity::Vivid
        );
        assert!(!snap.preferences.festive_easter_eggs_enabled);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn visual_preferences_dto_defaults_locale_for_legacy_json() {
    let legacy = r#"{
        "theme": "sakura-sky",
        "overdriveUnlocked": false,
        "pureMonitorMode": true,
        "minimizeToTray": true,
        "launchAtLogin": false,
        "autoReconnectOnWake": true
    }"#;
    let parsed: VisualPreferencesDto = serde_json::from_str(legacy).unwrap();
    assert_eq!(parsed.locale, StudioLocale::ZhCn);
    assert_eq!(parsed.theme, StudioTheme::SakuraSky);
    assert_eq!(parsed.appearance_mode, mm3a_core::AppearanceMode::System);
    assert_eq!(parsed.notifications, NotificationPreferences::default());
    assert!(parsed.notifications.enabled);
    assert!(parsed.notifications.categories.care_greetings);
    assert!(!parsed.notifications.tray_minimize_hint_shown);
    assert_eq!(parsed.notifications.last_greeting_notice_key, None);
    assert_eq!(parsed.ambient_effect, AmbientVisualEffect::Off);
    assert_eq!(
        parsed.ambient_effect_intensity,
        AmbientEffectIntensity::Balanced
    );
    assert!(parsed.festive_easter_eggs_enabled);
}

#[test]
fn state_validation_errors_populate_machine_readable_reasons() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);

    assert_eq!(
        error_reason(
            &state
                .set_peq_band(PeqBand {
                    index: 18,
                    freq_hz: 1_000,
                    q: 1.0,
                    gain_db: 0.0,
                    filter_type: FilterType::Peaking,
                })
                .unwrap_err()
        ),
        Some("peq_band_index_out_of_range")
    );
    assert_eq!(
        error_reason(
            &state
                .set_peq_band(PeqBand {
                    index: 0,
                    freq_hz: 5,
                    q: 1.0,
                    gain_db: 0.0,
                    filter_type: FilterType::Peaking,
                })
                .unwrap_err()
        ),
        Some("peq_freq_out_of_range")
    );
    assert_eq!(
        error_reason(
            &state
                .set_peq_band(PeqBand {
                    index: 0,
                    freq_hz: 1_000,
                    q: 99.0,
                    gain_db: 0.0,
                    filter_type: FilterType::Peaking,
                })
                .unwrap_err()
        ),
        Some("peq_q_out_of_range")
    );
    assert_eq!(
        error_reason(
            &state
                .set_peq_band(PeqBand {
                    index: 0,
                    freq_hz: 1_000,
                    q: 1.0,
                    gain_db: 30.0,
                    filter_type: FilterType::Peaking,
                })
                .unwrap_err()
        ),
        Some("peq_gain_out_of_range")
    );
    assert_eq!(
        error_reason(
            &state
                .set_auto_sleep(SleepConfig {
                    auto_sleep_enabled: true,
                    timeout_sec: 10,
                    off_timer_enabled: false,
                    off_timer_minutes: 0,
                })
                .unwrap_err()
        ),
        Some("auto_sleep_timeout_out_of_range")
    );
    assert_eq!(
        error_reason(&state.set_lr_balance(12.0).unwrap_err()),
        Some("lr_balance_out_of_range")
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn crate_error_conversions_populate_machine_readable_reasons() {
    assert_eq!(
        error_reason(&CommandError::from(CoreError::HidNotConnected)),
        Some("hid_not_connected")
    );
    assert_eq!(
        error_reason(&CommandError::from(CoreError::BleNotConnected)),
        Some("ble_not_connected")
    );
    assert_eq!(
        error_reason(&CommandError::from(CoreError::NoTransportConnected)),
        Some("no_transport")
    );
    assert_eq!(
        error_reason(&CommandError::from(CoreError::StaleGeneration {
            expected: 1,
            current: 2,
        })),
        Some("stale_generation")
    );
    assert_eq!(
        error_reason(&CommandError::from(CoreError::HidCommandCollision {
            expected: 0x09,
            actual: 0x23,
        })),
        Some("hid_command_collision")
    );
    assert_eq!(
        error_reason(&CommandError::from(CoreError::ReadbackVerificationFailed {
            field: "pre_gain",
            expected: "-3.0".to_owned(),
            actual: "0.0".to_owned(),
        })),
        Some("readback_mismatch")
    );
    assert_eq!(
        error_reason(&CommandError::from(CoreError::BleResponseTimeout {
            operation: "F5_READ",
            timeout_ms: 3_000,
        })),
        Some("ble_timeout")
    );
    assert_eq!(
        error_reason(&CommandError::from(FotError::MislabeledQualcommImage {
            size: 1_701_412,
        })),
        Some("mislabeled_qualcomm_e10")
    );
    assert_eq!(
        error_reason(&CommandError::from(FotError::InvalidSize {
            actual: 128,
            expected: 857_088,
        })),
        Some("invalid_size")
    );
    assert_eq!(
        error_reason(&CommandError::from(FotError::InvalidMagic {
            actual: [0, 1, 2, 3],
        })),
        Some("invalid_magic")
    );
    assert_eq!(
        error_reason(&CommandError::from(FotError::InvalidProductId {
            actual: 0xDEAD_BEEF,
            expected: 0xC6A3_A868,
        })),
        Some("invalid_product_id")
    );
    assert_eq!(
        error_reason(&CommandError::from(FotError::HeaderCrcMismatch {
            stored: 1,
            calculated: 2,
        })),
        Some("crc_mismatch")
    );
    assert_eq!(
        error_reason(&CommandError::from(FotError::RejectedByManifest {
            version: "1.2.2".to_owned(),
            reason: "mislabeled".to_owned(),
        })),
        Some("manifest_rejected")
    );
    assert_eq!(
        error_reason(&CommandError::from(OtaError::UsbCableStillConnected)),
        Some("usb_still_connected")
    );
    assert_eq!(
        error_reason(&CommandError::from(OtaError::NotInBluetoothMode {
            actual: InputSource::Aux,
        })),
        Some("not_in_bluetooth_mode")
    );
    assert_eq!(
        error_reason(&CommandError::from(OtaError::AcPowerUnstable)),
        Some("ota_preflight_failed")
    );
    assert_eq!(
        error_reason(&CommandError::from(
            ProtocolError::PositivePreGainForbidden { db: 1.5 }
        )),
        Some("pre_gain_out_of_range")
    );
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

// ============================================================================
// 宿主 Fail-Closed、真实核心/社区/离线 `.fot` 与扩展 IPC 契约测试
// ============================================================================

fn unique_temp_dir(tag: &str) -> std::path::PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "mm3a-studio-m2-{tag}-{}-{id}-{nanos}",
        std::process::id()
    ))
}

/// 生成跨 Linux/macOS 安全的短 Unix Domain Socket 路径（< 40 B，远低于 macOS `sun_path` 104 B 上限）并在 Drop 时自动清理。
#[cfg(unix)]
struct ShortUdsPath(std::path::PathBuf);

#[cfg(unix)]
impl ShortUdsPath {
    fn new(tag: &str) -> Self {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::path::PathBuf::from("/tmp")
            .join(format!("m3s-{tag}-{}-{seq}.sock", std::process::id()));
        assert!(
            path.as_os_str().len() < 80,
            "UDS 路径必须远小于 macOS sun_path 104 B 上限：{path:?}"
        );
        Self(path)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

#[cfg(unix)]
impl Drop for ShortUdsPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[allow(clippy::cast_possible_truncation, clippy::too_many_lines)]
fn build_synthetic_stock_fot_for_tests() -> Vec<u8> {
    use mm3a_fot::{
        BOOT_HDR_CODE_OFF_OFFSET, BOOT_HDR_CODE_SIZE_OFFSET, BOOT_HDR_CRC_OFFSET,
        BOOT_HEADER_CRC_OFFSET, BOOT_HEADER_SIZE, BOOT_KEY, BOOT_LOADER_OFFSET, BOOT_LOADER_SIZE,
        BOOT_OFFSET, BOOT_SIZE, CODE_FLASH_ADDR, CODE_HEADER, CODE_HEADER_SIZE, CODE_SIZE,
        CODE_START, CRC16_INIT, FOT_BLOCK_SIZE, FOT_CRC_KEY_MULTIPLIER, FOT_HEADER_CRC_OFFSET,
        FOT_INFO_CRC_OFFSET, FOT_ROM_PRODUCT_ID_OFFSET, FOT_SIZE, FOT_TAG_HIGH_BIT, MIRROR_OFFSET,
        REGION_ENTRY_CRC_OFFSET, REGION_ENTRY_SIZE, REGION_TABLE_CRC_OFFSET, REGION_TABLE_KEY,
        REGION_TABLE_OFFSET, REGION_TABLE_SIZE, ROM_PRODUCT_ID, SECTION_HEADER_CRC_OFFSET,
        SECTION_HEADER_META_SIZE, XCOD_KEY, XRES_BASE_ADDR, XRES_DIR_HEADER_SIZE,
        XRES_ENTRY_ADDR_OFFSET, XRES_ENTRY_COUNT_OFFSET, XRES_ENTRY_NAME_LEN, XRES_ENTRY_SIZE,
        XRES_ENTRY_SIZE_OFFSET, XRES_FLASH_ADDR, XRES_HEADER, XRES_HEADER_SIZE, XRES_KEY,
        XRES_MAGIC, XRES_PAD_SIZE, XRES_SILENT_TARGET_FLASH_ADDR, XRES_SILENT_TARGET_NAME,
        XRES_SILENT_TARGET_SIZE, XRES_SIZE, XRES_START, baseline_manifest, crc16_ccitt_false,
        lfsr_crypt,
    };

    let write_u16_le = |buf: &mut [u8], off: usize, v: u16| {
        buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
    };

    let mut xcod_plain = vec![0x55_u8; CODE_SIZE];
    let manifest = baseline_manifest().unwrap();
    for cave in &manifest.code_caves {
        let (start, end) = cave.xcod_range().unwrap();
        xcod_plain[start..=end].fill(0);
    }
    let module_a_expect: &[(usize, &[u8])] = &[
        (0x0000_C58A, &[0x93, 0x07, 0x30, 0x03]),
        (0x0000_C59E, &[0xB7, 0xC5, 0x00, 0x10]),
        (0x0000_C5A2, &[0x55, 0x46]),
        (0x0000_C5A4, &[0x93, 0x85, 0x85, 0x79]),
        (0x0000_C5BA, &[0x13, 0x05, 0x54, 0x01]),
        (0x0000_C5C4, &[0xA3, 0x0B, 0x24, 0x01]),
        (0x0000_C5C8, &[0x23, 0x00, 0x24, 0x03]),
        (0x0000_C5CC, &[0x23, 0x0A, 0x24, 0x05]),
        (0x0000_C5D4, &[0x13, 0x04, 0x64, 0x08]),
        (0x0000_C62A, &[0xD5, 0x47]),
    ];
    for &(off, bytes) in module_a_expect {
        xcod_plain[off..off + bytes.len()].copy_from_slice(bytes);
    }

    let mut xres_plain = vec![0_u8; XRES_SIZE];
    xres_plain[..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
    xres_plain[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
        .copy_from_slice(&163_u32.to_le_bytes());
    let silent_off = (XRES_SILENT_TARGET_FLASH_ADDR - XRES_BASE_ADDR) as usize;
    xres_plain[silent_off..silent_off + XRES_SILENT_TARGET_SIZE as usize].fill(0xFE);
    let mut cursor = 0x0_4000_u32;
    for idx in 0..163_usize {
        let (name, flash_addr, size): (String, u32, u32) = match idx {
            6 => (
                XRES_SILENT_TARGET_NAME.to_owned(),
                XRES_SILENT_TARGET_FLASH_ADDR,
                XRES_SILENT_TARGET_SIZE,
            ),
            15 => ("en_connected.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            17 => ("en_disconnect.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            24 => ("en_max_vol.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            25 => (
                "en_mode_change.mp3".to_owned(),
                XRES_BASE_ADDR + cursor,
                256,
            ),
            37 => ("en_pairing.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            39 => ("en_poweroff.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            40 => ("en_poweron.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            161 => (
                "hifi4_iram.bin".to_owned(),
                XRES_BASE_ADDR + 0x1_BF60,
                1_568,
            ),
            162 => (
                "hifi4_sram.bin".to_owned(),
                XRES_BASE_ADDR + 0x1_C580,
                108_320,
            ),
            _ => (format!("res_{idx:03}.bin"), XRES_BASE_ADDR + 0x0_2000, 32),
        };
        if matches!(idx, 15 | 17 | 24 | 25 | 37 | 39 | 40) {
            cursor += 256;
        }
        let rec_start = XRES_DIR_HEADER_SIZE + idx * XRES_ENTRY_SIZE;
        let nb = name.as_bytes();
        let copy_len = nb.len().min(XRES_ENTRY_NAME_LEN);
        xres_plain[rec_start..rec_start + copy_len].copy_from_slice(&nb[..copy_len]);
        xres_plain[rec_start + XRES_ENTRY_ADDR_OFFSET..rec_start + XRES_ENTRY_ADDR_OFFSET + 4]
            .copy_from_slice(&flash_addr.to_le_bytes());
        xres_plain[rec_start + XRES_ENTRY_SIZE_OFFSET..rec_start + XRES_ENTRY_SIZE_OFFSET + 4]
            .copy_from_slice(&size.to_le_bytes());
    }

    let mut out = vec![0_u8; FOT_SIZE];
    out[..4].copy_from_slice(b"FOT\0");
    out[FOT_ROM_PRODUCT_ID_OFFSET..FOT_ROM_PRODUCT_ID_OFFSET + 4]
        .copy_from_slice(&ROM_PRODUCT_ID.to_le_bytes());

    let mut xcod_hdr = [0_u8; SECTION_HEADER_META_SIZE];
    xcod_hdr[0..4].copy_from_slice(&[
        b'X' | FOT_TAG_HIGH_BIT,
        b'C' | FOT_TAG_HIGH_BIT,
        b'O' | FOT_TAG_HIGH_BIT,
        b'D' | FOT_TAG_HIGH_BIT,
    ]);
    xcod_hdr[4..8].copy_from_slice(&(CODE_HEADER_SIZE as u32).to_le_bytes());
    xcod_hdr[8..12].copy_from_slice(&(CODE_SIZE as u32).to_le_bytes());
    xcod_hdr[12..14].copy_from_slice(&(SECTION_HEADER_META_SIZE as u16).to_le_bytes());
    let xcod_hdr_crc = crc16_ccitt_false(&xcod_hdr[..SECTION_HEADER_CRC_OFFSET], CRC16_INIT);
    xcod_hdr[SECTION_HEADER_CRC_OFFSET..SECTION_HEADER_META_SIZE]
        .copy_from_slice(&xcod_hdr_crc.to_le_bytes());
    out[CODE_HEADER..CODE_HEADER + SECTION_HEADER_META_SIZE].copy_from_slice(&xcod_hdr);

    for i in 0..(CODE_SIZE / FOT_BLOCK_SIZE) {
        let sec = &xcod_plain[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
        let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
        write_u16_le(
            &mut out,
            CODE_HEADER + SECTION_HEADER_META_SIZE + 2 * i,
            sec_crc,
        );
        let enc = lfsr_crypt(sec, XCOD_KEY ^ u32::from(sec_crc));
        let pos = CODE_START + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }

    let mut xres_hdr = [0_u8; SECTION_HEADER_META_SIZE];
    xres_hdr[0..4].copy_from_slice(&[
        b'X' | FOT_TAG_HIGH_BIT,
        b'R' | FOT_TAG_HIGH_BIT,
        b'E' | FOT_TAG_HIGH_BIT,
        b'S' | FOT_TAG_HIGH_BIT,
    ]);
    xres_hdr[4..8].copy_from_slice(&(XRES_HEADER_SIZE as u32).to_le_bytes());
    xres_hdr[8..12].copy_from_slice(&(XRES_SIZE as u32).to_le_bytes());
    xres_hdr[12..14].copy_from_slice(&(SECTION_HEADER_META_SIZE as u16).to_le_bytes());
    let xres_hdr_crc = crc16_ccitt_false(&xres_hdr[..SECTION_HEADER_CRC_OFFSET], CRC16_INIT);
    xres_hdr[SECTION_HEADER_CRC_OFFSET..SECTION_HEADER_META_SIZE]
        .copy_from_slice(&xres_hdr_crc.to_le_bytes());
    out[XRES_HEADER..XRES_HEADER + SECTION_HEADER_META_SIZE].copy_from_slice(&xres_hdr);

    for i in 0..(XRES_SIZE / FOT_BLOCK_SIZE) {
        let sec = &xres_plain[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
        let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
        write_u16_le(
            &mut out,
            XRES_HEADER + SECTION_HEADER_META_SIZE + 2 * i,
            sec_crc,
        );
        let enc = lfsr_crypt(sec, XRES_KEY ^ u32::from(sec_crc));
        let pos = XRES_START + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }
    let zero_sector = [0_u8; FOT_BLOCK_SIZE];
    for pad_idx in (XRES_SIZE / FOT_BLOCK_SIZE)..((XRES_SIZE + XRES_PAD_SIZE) / FOT_BLOCK_SIZE) {
        let enc = lfsr_crypt(&zero_sector, XRES_KEY);
        let pos = XRES_START + pad_idx * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }

    let mut boot_page = vec![0_u8; BOOT_SIZE];
    let loader_plain = vec![0x42_u8; BOOT_LOADER_SIZE];
    let boot_crc = crc16_ccitt_false(&loader_plain, CRC16_INIT);

    let mut boot_header = [0_u8; BOOT_HEADER_SIZE];
    boot_header[4..8].copy_from_slice(b"QUEN");
    boot_header[BOOT_HDR_CODE_OFF_OFFSET..BOOT_HDR_CODE_OFF_OFFSET + 4]
        .copy_from_slice(&(BOOT_LOADER_OFFSET as u32).to_le_bytes());
    boot_header[BOOT_HDR_CODE_SIZE_OFFSET..BOOT_HDR_CODE_SIZE_OFFSET + 4]
        .copy_from_slice(&(BOOT_LOADER_SIZE as u32).to_le_bytes());
    boot_header[BOOT_HDR_CRC_OFFSET..BOOT_HDR_CRC_OFFSET + 2]
        .copy_from_slice(&boot_crc.to_le_bytes());
    let bh_crc = crc16_ccitt_false(&boot_header[..BOOT_HEADER_CRC_OFFSET], CRC16_INIT);
    boot_header[BOOT_HEADER_CRC_OFFSET..BOOT_HEADER_SIZE].copy_from_slice(&bh_crc.to_le_bytes());
    boot_page[..BOOT_HEADER_SIZE].copy_from_slice(&lfsr_crypt(&boot_header, BOOT_KEY));

    let mut xres_padded = Vec::with_capacity(XRES_SIZE + XRES_PAD_SIZE);
    xres_padded.extend_from_slice(&xres_plain);
    xres_padded.resize(XRES_SIZE + XRES_PAD_SIZE, 0);

    let mut region_table = [0_u8; REGION_TABLE_SIZE];
    region_table[0..4].copy_from_slice(&CODE_FLASH_ADDR.to_le_bytes());
    region_table[4..8].copy_from_slice(&(CODE_SIZE as u32).to_le_bytes());
    write_u16_le(
        &mut region_table,
        REGION_ENTRY_CRC_OFFSET,
        crc16_ccitt_false(&xcod_plain, CRC16_INIT),
    );
    region_table[REGION_ENTRY_CRC_OFFSET + 2] = 0;
    region_table[REGION_ENTRY_CRC_OFFSET + 3] = 1;
    region_table[REGION_ENTRY_SIZE..REGION_ENTRY_SIZE + 4]
        .copy_from_slice(&XRES_FLASH_ADDR.to_le_bytes());
    region_table[REGION_ENTRY_SIZE + 4..REGION_ENTRY_SIZE + 8]
        .copy_from_slice(&(XRES_SIZE as u32).to_le_bytes());
    write_u16_le(
        &mut region_table,
        REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET,
        crc16_ccitt_false(&xres_padded, CRC16_INIT),
    );
    region_table[REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET + 2] = 1;
    region_table[REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET + 3] = 1;

    let table_crc = crc16_ccitt_false(&region_table, CRC16_INIT);
    let table_key = REGION_TABLE_KEY ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(table_crc)));
    boot_page[REGION_TABLE_OFFSET..REGION_TABLE_OFFSET + REGION_TABLE_SIZE]
        .copy_from_slice(&lfsr_crypt(&region_table, table_key));
    write_u16_le(&mut boot_page, REGION_TABLE_CRC_OFFSET, table_crc);

    for chunk_idx in 0..(BOOT_LOADER_SIZE / FOT_BLOCK_SIZE) {
        let off = BOOT_LOADER_OFFSET + chunk_idx * FOT_BLOCK_SIZE;
        let sector_key = BOOT_KEY
            ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(boot_crc)))
            ^ ((off / FOT_BLOCK_SIZE - 1) as u32);
        let enc = lfsr_crypt(
            &loader_plain[chunk_idx * FOT_BLOCK_SIZE..(chunk_idx + 1) * FOT_BLOCK_SIZE],
            sector_key,
        );
        boot_page[off..off + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }

    out[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE].copy_from_slice(&boot_page);
    write_u16_le(
        &mut out,
        FOT_INFO_CRC_OFFSET,
        crc16_ccitt_false(&boot_page[..FOT_BLOCK_SIZE], CRC16_INIT),
    );
    write_u16_le(
        &mut out,
        FOT_INFO_CRC_OFFSET + 2,
        crc16_ccitt_false(&boot_page[FOT_BLOCK_SIZE..BOOT_LOADER_OFFSET], CRC16_INIT),
    );
    let body_crc = crc16_ccitt_false(&out[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT);
    write_u16_le(&mut out, FOT_INFO_CRC_OFFSET + 4, body_crc);
    write_u16_le(
        &mut out,
        FOT_INFO_CRC_OFFSET + 6,
        crc16_ccitt_false(&boot_page, CRC16_INIT),
    );
    let hdr_crc = crc16_ccitt_false(&out[..FOT_HEADER_CRC_OFFSET], CRC16_INIT);
    write_u16_le(&mut out, FOT_HEADER_CRC_OFFSET, hdr_crc);

    let hdr = out[..FOT_BLOCK_SIZE].to_vec();
    out[MIRROR_OFFSET..BOOT_OFFSET].copy_from_slice(&hdr);
    out
}

#[tokio::test]
async fn production_default_is_fail_closed_disconnected_and_blocks_fake_writes() {
    let default_state = StudioState::default();
    let default_snap = default_state.snapshot().unwrap();
    assert!(!default_snap.connected);
    assert_eq!(default_snap.firmware_track, FirmwareTrack::Stock125);
    assert_eq!(
        default_snap.capabilities,
        DeviceCapabilities::for_track(FirmwareTrack::Stock125)
    );
    assert_eq!(default_snap.transport_mode, "disconnected");

    // 显式生产模式关闭 preview，硬件写命令绝不伪造成功。
    let prod_no_daemon = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        unique_temp_dir("prod-no-daemon"),
    );
    assert!(!prod_no_daemon.allow_preview());
    assert_eq!(
        prod_no_daemon
            .set_firmware_track_preview(FirmwareTrack::V2Full)
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgs
    );
    assert_eq!(
        prod_no_daemon
            .set_input_source_async(InputSource::Usb)
            .await
            .unwrap_err()
            .code,
        ErrorCode::DeviceNotFound
    );
    assert_eq!(
        prod_no_daemon
            .set_master_volume_async(8, false)
            .await
            .unwrap_err()
            .code,
        ErrorCode::DeviceNotFound
    );

    // 挂载不可达 daemon 端点时，硬件写命令返回 DAEMON_UNAVAILABLE，get_studio_snapshot 保持 Fail-Closed 离线态。
    #[cfg(unix)]
    let missing_sock = ShortUdsPath::new("miss");
    #[cfg(unix)]
    let missing_sock_path = missing_sock.path().to_path_buf();
    #[cfg(not(unix))]
    let missing_sock_path = unique_temp_dir("missing-sock").join("nonexistent.sock");

    let unreachable_daemon =
        mm3a_daemon::DaemonRpcBackend::new(missing_sock_path, "mm3a-studio-test");
    let prod_daemon = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(unreachable_daemon),
        unique_temp_dir("prod-daemon"),
    );
    let refreshed = prod_daemon.refresh_snapshot_async().await.unwrap();
    assert!(!refreshed.connected);
    assert_eq!(refreshed.transport_mode, "disconnected");
    assert_eq!(
        prod_daemon
            .set_input_source_async(InputSource::Optical)
            .await
            .unwrap_err()
            .code,
        ErrorCode::DaemonUnavailable
    );
}

#[tokio::test]
async fn real_controller_bridge_refreshes_v21_telemetry_and_dispatches_commands() {
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        unique_temp_dir("real-ctrl"),
    );

    let snap = state.refresh_snapshot_async().await.unwrap();
    assert!(snap.connected);
    assert_eq!(snap.firmware_track, FirmwareTrack::V2Full);
    assert_eq!(snap.transport_mode, "usb_hid+ble_gaia");
    assert!(snap.vu.is_some());

    let after_gm = state.set_bt_game_mode_async(true).await.unwrap();
    assert!(after_gm.bt_game_mode);

    let after_mp = state
        .set_multipoint_labs_async(true, true, true)
        .await
        .unwrap();
    assert!(after_mp.multipoint_enabled);
    assert!(!after_mp.ldac_enabled);

    assert!(state.bt_enter_pairing_async().await.is_ok());
    assert!(state.bt_clear_pdl_async().await.is_ok());

    // V2Full 不支持 read_debug_ram_snapshot -> 必须返回 UNSUPPORTED_CAPABILITY + feature="debug_ram_snapshot"。
    let ram_err = state.read_debug_ram_snapshot_async().await.unwrap_err();
    assert_eq!(ram_err.code, ErrorCode::UnsupportedCapability);
    assert_eq!(
        ram_err
            .details
            .as_ref()
            .and_then(|d| d.get("feature"))
            .and_then(serde_json::Value::as_str),
        Some("debug_ram_snapshot")
    );

    // 显式确认 HID 0x05 清配对并关机。
    let after_off = state.clear_bt_pair_and_power_off_async(true).await.unwrap();
    assert!(!after_off.connected);
    assert_eq!(after_off.transport_mode, "powered_off");
}

#[test]
fn solve_autoeq_validates_points_and_enforces_non_positive_pre_gain() {
    use crate::dto::{AutoEqSolveRequest, AutoEqTargetCurve};

    let state = StudioState::default();

    // 少于 2 个有效测量点 -> INVALID_ARGS + autoeq_insufficient_points
    let too_few = state
        .solve_autoeq(&AutoEqSolveRequest {
            measurement_text: "# comment\n1000, 80.0\n".to_owned(),
            target_curve: AutoEqTargetCurve::Monitor,
            max_boost_db: 6.0,
            sample_rate_hz: Some(48_000),
            custom_target_points: None,
            min_freq_hz: None,
            max_freq_hz: None,
            band_count: None,
        })
        .unwrap_err();
    assert_eq!(too_few.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&too_few), Some("autoeq_insufficient_points"));

    // 合法多点实测频响（含 80 Hz 驻波峰与 250 Hz 谷值）
    let measurement = [
        "# REW measurement export",
        "31.5, 76.0",
        "63, 81.5",
        "80, 87.2",
        "125, 83.4",
        "250, 74.5",
        "500, 79.8",
        "1000, 80.0",
        "2500, 78.6",
        "6000, 81.4",
        "12000, 79.1",
    ]
    .join("\n");

    let solved = state
        .solve_autoeq(&AutoEqSolveRequest {
            measurement_text: measurement.clone(),
            target_curve: AutoEqTargetCurve::Hifi,
            max_boost_db: 6.0,
            sample_rate_hz: Some(48_000),
            custom_target_points: None,
            min_freq_hz: None,
            max_freq_hz: None,
            band_count: None,
        })
        .unwrap();
    assert_eq!(solved.bands.len(), 8);
    assert_eq!(solved.point_count, 10);
    assert_eq!(solved.target_curve, AutoEqTargetCurve::Hifi);
    assert!(solved.recommended_pre_gain_db <= 0.0);
    assert!(solved.rms_error_after_db <= solved.rms_error_before_db);

    // 自定义目标点表求解（走 solve_autoeq_with_target_points）
    let custom_solved = state
        .solve_autoeq(&AutoEqSolveRequest {
            measurement_text: measurement.clone(),
            target_curve: AutoEqTargetCurve::Monitor,
            max_boost_db: 4.5,
            sample_rate_hz: Some(48_000),
            custom_target_points: Some(vec![
                crate::dto::FrPointDto {
                    freq_hz: 30.0,
                    spl_db: 82.0,
                },
                crate::dto::FrPointDto {
                    freq_hz: 200.0,
                    spl_db: 80.5,
                },
                crate::dto::FrPointDto {
                    freq_hz: 1000.0,
                    spl_db: 80.0,
                },
                crate::dto::FrPointDto {
                    freq_hz: 12000.0,
                    spl_db: 78.5,
                },
            ]),
            min_freq_hz: None,
            max_freq_hz: None,
            band_count: None,
        })
        .unwrap();
    assert_eq!(custom_solved.bands.len(), 8);
    assert!(custom_solved.recommended_pre_gain_db <= 0.0);
    assert!(custom_solved.rms_error_after_db <= custom_solved.rms_error_before_db);

    // 非法自定义目标点表（少于 2 点）-> INVALID_ARGS + autoeq_invalid_target_curve
    let bad_custom = state
        .solve_autoeq(&AutoEqSolveRequest {
            measurement_text: measurement,
            target_curve: AutoEqTargetCurve::Monitor,
            max_boost_db: 4.5,
            sample_rate_hz: Some(48_000),
            custom_target_points: Some(vec![crate::dto::FrPointDto {
                freq_hz: 1000.0,
                spl_db: 80.0,
            }]),
            min_freq_hz: None,
            max_freq_hz: None,
            band_count: None,
        })
        .unwrap_err();
    assert_eq!(bad_custom.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&bad_custom),
        Some("autoeq_invalid_target_curve")
    );
}

#[test]
fn solve_autoeq_enforces_optional_freq_range_and_legacy_deserialization() {
    use crate::dto::{AutoEqSolveRequest, AutoEqTargetCurve};

    let state = StudioState::default();
    let measurement = [
        "31.5, 76.0",
        "63, 81.5",
        "80, 87.2",
        "125, 83.4",
        "250, 74.5",
        "500, 79.8",
        "1000, 80.0",
        "6000, 84.5",
        "12000, 79.1",
    ]
    .join("\n");

    let bounded_solved = state
        .solve_autoeq(&AutoEqSolveRequest {
            measurement_text: measurement.clone(),
            target_curve: AutoEqTargetCurve::Monitor,
            max_boost_db: 6.0,
            sample_rate_hz: Some(48_000),
            custom_target_points: None,
            min_freq_hz: Some(20.0),
            max_freq_hz: Some(500.0),
            band_count: None,
        })
        .unwrap();
    assert_eq!(bounded_solved.bands.len(), 8);
    assert!(bounded_solved.recommended_pre_gain_db <= 0.0);
    let active_bounded: Vec<_> = bounded_solved
        .bands
        .iter()
        .filter(|b| b.filter_type != mm3a_protocol::FilterType::Off)
        .collect();
    assert_ne!(active_bounded.len(), 0);
    for band in active_bounded {
        assert!(
            (20..=500).contains(&band.freq_hz),
            "限频段求解启用段越界: {} Hz",
            band.freq_hz
        );
    }

    let bad_range = state
        .solve_autoeq(&AutoEqSolveRequest {
            measurement_text: measurement,
            target_curve: AutoEqTargetCurve::Monitor,
            max_boost_db: 6.0,
            sample_rate_hz: Some(48_000),
            custom_target_points: None,
            min_freq_hz: Some(800.0),
            max_freq_hz: Some(300.0),
            band_count: None,
        })
        .unwrap_err();
    assert_eq!(bad_range.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&bad_range), Some("autoeq_invalid_freq_range"));

    let legacy_req: AutoEqSolveRequest = serde_json::from_str(
        r#"{"measurementText":"60,80\n1000,80","targetCurve":"monitor","maxBoostDb":6.0}"#,
    )
    .unwrap();
    assert_eq!(legacy_req.min_freq_hz, None);
    assert_eq!(legacy_req.max_freq_hz, None);
}

#[test]
fn apo_import_and_export_roundtrip_clamps_positive_preamp_and_rejects_overflow() {
    let state = StudioState::default();

    // 空文本 -> apo_empty_document
    let empty_err = state.import_apo_text("   \n# only comment\n").unwrap_err();
    assert_eq!(empty_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&empty_err), Some("apo_empty_document"));

    // 超 8 段启用滤波器 -> 拒绝静默截断
    let mut nine_bands = String::from("Preamp: -2.0 dB\n");
    for i in 1..=9 {
        let _ = std::fmt::Write::write_fmt(
            &mut nine_bands,
            format_args!("Filter {i}: ON PK Fc {} Hz Gain 1.5 dB Q 1.40\n", i * 100),
        );
    }
    let overflow_err = state.import_apo_text(&nine_bands).unwrap_err();
    assert_eq!(overflow_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&overflow_err), Some("peq_band_count_invalid"));

    // 正值 Preamp (+3.5 dB) 必须钳位至 <= 0.0 dB (E-07)
    let positive_doc = "\
Preamp: +3.5 dB
Filter 1: ON PK Fc 80 Hz Gain -4.5 dB Q 2.20
Filter 2: ON HSC Fc 8000 Hz Gain 2.0 dB Q 0.71
";
    let imported = state.import_apo_text(positive_doc).unwrap();
    assert_eq!(imported.bands.len(), 8);
    assert_eq!(imported.active_band_count, 2);
    assert_eq!(imported.raw_preamp_db, Some(3.5));
    assert!(imported.clamped_positive_preamp);
    assert!(imported.safe_pre_gain_db <= 0.0);

    // 导出禁止正值 pre_gain_db，合法值可完整往返解析
    let pos_export_err = state.export_apo_text(&imported.bands, 1.5).unwrap_err();
    assert_eq!(pos_export_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&pos_export_err), Some("pre_gain_out_of_range"));

    let exported = state
        .export_apo_text(&imported.bands, imported.safe_pre_gain_db)
        .unwrap();
    let reparsed = state.import_apo_text(&exported).unwrap();
    assert_eq!(reparsed.active_band_count, 2);
    assert!(reparsed.safe_pre_gain_db <= 0.0);
    assert_eq!(reparsed.bands[0].freq_hz, 80);
    assert_eq!(reparsed.bands[1].filter_type, FilterType::HighShelf);

    // V2Full 具备 18 段硬件能力：支持导入 12 段 APO 并补齐至 18 段，同时支持导出 18 段。
    let v2full = StudioState::with_track(FirmwareTrack::V2Full);
    let mut twelve_bands = String::from("Preamp: -1.5 dB\n");
    for i in 1..=12 {
        let _ = std::fmt::Write::write_fmt(
            &mut twelve_bands,
            format_args!(
                "Filter {i}: ON PK Fc {} Hz Gain 1.0 dB Q 1.50\n",
                40 + i * 80
            ),
        );
    }
    let imp18 = v2full.import_apo_text(&twelve_bands).unwrap();
    assert_eq!(imp18.bands.len(), 18);
    assert_eq!(imp18.active_band_count, 12);
    let exp18 = v2full
        .export_apo_text(&imp18.bands, imp18.safe_pre_gain_db)
        .unwrap();
    assert!(exp18.contains("Filter 18: OFF None"));
}

#[tokio::test]
async fn community_guards_redact_secrets_and_enforce_auth_requirements() {
    use crate::dto::{
        CommunityAuthMode, CommunityLoginRequest, CommunityRegionDto, PublishPresetRequest,
    };

    let req = CommunityLoginRequest {
        region: CommunityRegionDto::Cn,
        auth_mode: CommunityAuthMode::Password,
        account: "user@example.com".to_owned(),
        secret: "SuperSecretPassword123!".to_owned(),
    };
    let debug_text = format!("{req:?}");
    assert!(!debug_text.contains("SuperSecretPassword123!"));
    assert!(debug_text.contains("[REDACTED]"));

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        "http://127.0.0.1:1".to_owned(),
    );

    let session = state.get_community_session().await.unwrap();
    assert!(!session.signed_in);

    // 空账号或密钥 -> community_credentials_required
    let empty_login = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "   ".to_owned(),
            secret: String::new(),
        })
        .await
        .unwrap_err();
    assert_eq!(empty_login.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&empty_login),
        Some("community_credentials_required")
    );

    // 未登录点赞/发布 -> community_auth_required
    let like_err = state.toggle_community_like("preset-1").await.unwrap_err();
    assert_eq!(like_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&like_err), Some("community_auth_required"));

    let pub_err = state
        .publish_community_preset(PublishPresetRequest {
            title: "My VDSF".to_owned(),
            summary: "Nearfield".to_owned(),
            tag: "Monitor".to_owned(),
            region: CommunityRegionDto::Cn,
            bands: default_peq_bands(),
            pre_gain_db: -2.0,
        })
        .await
        .unwrap_err();
    assert_eq!(pub_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&pub_err), Some("community_auth_required"));
}

#[tokio::test]
async fn inspect_build_preflight_and_start_ble_ota_enforce_e10_and_5_item_checklist() {
    use crate::dto::{BuildPatchFotRequest, OtaTargetProfile, PatchProfileId, StartBleOtaRequest};

    let tmp_dir = unique_temp_dir("fot-ota");
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        tmp_dir.join("out"),
    );

    // 1. 伪固件：错误尺寸
    let bad_size_path = tmp_dir.join("bad_size.fot");
    std::fs::write(&bad_size_path, vec![0x46, 0x4F, 0x54, 0x00, 0x01, 0x02]).unwrap();
    let bad_size_err = state
        .inspect_fot_file(&bad_size_path.display().to_string())
        .unwrap_err();
    assert_eq!(bad_size_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&bad_size_err), Some("invalid_size"));

    // 2. 伪固件：错误魔数（尺寸恰好 857,088 B 但非 FOT\0）
    let bad_magic_path = tmp_dir.join("bad_magic.fot");
    std::fs::write(&bad_magic_path, vec![0xAA_u8; mm3a_fot::FOT_SIZE]).unwrap();
    let bad_magic_err = state
        .inspect_fot_file(&bad_magic_path.display().to_string())
        .unwrap_err();
    assert_eq!(bad_magic_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&bad_magic_err), Some("invalid_magic"));

    // 3. 伪固件：误标高通 1.2.2（APPUHDR5, E-10）
    let mut fake_qcc = vec![0_u8; 1_701_412];
    fake_qcc[..8].copy_from_slice(mm3a_fot::QUALCOMM_APPUHDR5_MAGIC);
    let qcc_path = tmp_dir.join("MM3A-1.2.2.bin");
    std::fs::write(&qcc_path, &fake_qcc).unwrap();
    let qcc_err = state
        .inspect_fot_file(&qcc_path.display().to_string())
        .unwrap_err();
    assert_eq!(qcc_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&qcc_err), Some("mislabeled_qualcomm_e10"));

    // 4. 合成伪装基线 `.fot`（即便命名为 MM3A-1.2.5.fot）必须被离线构建拒绝（强制锁定官方 1.2.5 SHA-256）
    let synthetic_path = tmp_dir.join("MM3A-1.2.5.fot");
    std::fs::write(&synthetic_path, build_synthetic_stock_fot_for_tests()).unwrap();

    let synthetic_build_err = state
        .build_offline_patch_fot(&BuildPatchFotRequest {
            profile: PatchProfileId::V2Full,
            baseline_fot_path: synthetic_path.display().to_string(),
            xres_silent_pack: true,
        })
        .unwrap_err();
    assert_eq!(synthetic_build_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(
        error_reason(&synthetic_build_err),
        Some("baseline_version_mismatch")
    );

    let inspected = state
        .inspect_fot_file(&synthetic_path.display().to_string())
        .unwrap();
    assert!(inspected.valid);
    assert!(inspected.magic_valid);
    assert!(inspected.crc_valid);
    assert_eq!(inspected.size_bytes, mm3a_fot::FOT_SIZE);
    assert_eq!(inspected.boot_tag, "QUEN");
    assert_eq!(inspected.rom_product_id, "0xC6A3A868");

    // 5. 离线未连接下预检必须 Fail-Closed (`ready == false`)
    let preflight = state
        .run_ota_preflight(&synthetic_path.display().to_string())
        .await
        .unwrap();
    assert!(!preflight.ready);
    assert!(preflight.fot_verified);
    assert!(!preflight.ble_connected);

    // 6. 5 项安全清单缺任一项立即拒绝并返回 OTA_PREFLIGHT_FAILED
    for missing_idx in 0..5 {
        let mut checklist = vec![true; 5];
        checklist[missing_idx] = false;
        let err = state
            .start_ble_ff15_ota(&StartBleOtaRequest {
                fot_path: synthetic_path.display().to_string(),
                target_profile: OtaTargetProfile::V2Full,
                safety_checklist: checklist,
            })
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::OtaPreflightFailed);
        assert_eq!(error_reason(&err), Some("ota_preflight_failed"));
    }

    // 7. 5 项全勾选但生产未连接 BLE 时仍 Fail-Closed 拒绝（返回 DEVICE_NOT_FOUND）
    let offline_ota_err = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: synthetic_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Full,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(offline_ota_err.code, ErrorCode::DeviceNotFound);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn dangerous_hid_0x05_multipoint_mutex_and_acm_i2c_guards_enforced() {
    let state = StudioState::with_track(FirmwareTrack::V2Debug);

    // 1. HID 0x05 未确认 -> INVALID_ARGS + dangerous_confirm_required
    let err_05 = state
        .clear_bt_pair_and_power_off_async(false)
        .await
        .unwrap_err();
    assert_eq!(err_05.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&err_05), Some("dangerous_confirm_required"));

    // 2. 蓝牙一拖二 Labs 未确认风险或未关闭 LDAC -> INVALID_ARGS + multipoint_ldac_mutex
    let mp_no_ack = state
        .set_multipoint_labs_async(true, false, true)
        .await
        .unwrap_err();
    assert_eq!(mp_no_ack.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&mp_no_ack), Some("multipoint_ldac_mutex"));

    let mp_ldac_conflict = state
        .set_multipoint_labs_async(true, true, false)
        .await
        .unwrap_err();
    assert_eq!(mp_ldac_conflict.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&mp_ldac_conflict),
        Some("multipoint_ldac_mutex")
    );

    // 3. ACM8625S 非法总线地址拦截（仅允许 0x58 / 0x5C）
    let bad_addr = state
        .write_acm_i2c_register_async("0x40", 0x00, 0x01, 0x00)
        .await
        .unwrap_err();
    assert_eq!(bad_addr.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&bad_addr), Some("acm_i2c_debug_guard"));

    // 4. ACM8625S Page 0x04 单字节输入混音器写入拦截（严禁单路反相 Ch1/Ch2）
    let phase_err = state
        .write_acm_i2c_register_async("0x58", 0x04, 0x20, 0xFF)
        .await
        .unwrap_err();
    assert_eq!(phase_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&phase_err), Some("acm_i2c_debug_guard"));

    // 5. ACM8625S 2.5 kHz 分频与 DRC 保护区写入拦截
    let crossover_err = state
        .write_acm_i2c_register_async("0x5C", 0x07, 0x00, 0x10)
        .await
        .unwrap_err();
    assert_eq!(crossover_err.code, ErrorCode::InvalidArgs);

    // 6. V2Debug 合法安全寄存器读取/写入与只读 RAM 快照成功
    let written = state
        .write_acm_i2c_register_async("0x58", 0x00, 0x01, 0x12)
        .await
        .unwrap();
    assert_eq!(written.bus_address, "0x58");
    assert_eq!(written.channel_label, "右声道 · 主箱");
    assert_eq!(written.reg_hex, "0x01");
    assert_eq!(written.value_hex, "0x12");
    assert_eq!(written.decoded, "已写入 0x12（Page 0x00 偏移 0x01）");

    let left_read = state
        .read_acm_i2c_register_async("0x5C", 0x04, 0x7C)
        .await
        .unwrap();
    assert_eq!(left_read.bus_address, "0x5C");
    assert_eq!(left_read.channel_label, "左声道 · 副箱");
    assert_eq!(left_read.decoded, "实读 Page 0x04 偏移 0x7C");

    let ram = state.read_debug_ram_snapshot_async().await.unwrap();
    assert_eq!(ram.firmware_track, FirmwareTrack::V2Debug);
    assert_ne!(ram.nvram_page0_hex, "");
    assert!(ram.v2_cfg_crc8_hex.starts_with("0x"));
    assert_eq!(ram.registers.len(), 2);

    // 7. 非 V2Debug 轨道拒绝 debug_ram_snapshot 与 acm_i2c_debug
    let full_state = StudioState::with_track(FirmwareTrack::V2Full);
    let ram_denied = full_state
        .read_debug_ram_snapshot_async()
        .await
        .unwrap_err();
    assert_eq!(ram_denied.code, ErrorCode::UnsupportedCapability);
    assert_eq!(
        ram_denied
            .details
            .as_ref()
            .and_then(|d| d.get("feature"))
            .and_then(serde_json::Value::as_str),
        Some("debug_ram_snapshot")
    );
    let i2c_denied = full_state
        .read_acm_i2c_register_async("0x58", 0x00, 0x01)
        .await
        .unwrap_err();
    assert_eq!(i2c_denied.code, ErrorCode::UnsupportedCapability);
}

// ============================================================================
// 端到端安全与互操作测试：真实完整开源补丁包、字节级档位识别、一拖二防旁路与 DaemonServer UDS OTA
// ============================================================================

fn find_local_official_125_fot() -> Option<std::path::PathBuf> {
    if let Ok(dir) = std::env::var("MM3A_OFFICIAL_FW_DIR") {
        let candidate = std::path::PathBuf::from(dir).join("MM3A-1.2.5.fot");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let repo_candidate = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../firmware/assets/official/MM3A-1.2.5.fot");
    repo_candidate.is_file().then_some(repo_candidate)
}

#[test]
fn build_offline_patch_fot_enforces_stock_125_baseline_and_uses_full_builtin_bundles() {
    use crate::dto::{BuildPatchFotRequest, DetectedFotProfile, PatchProfileId};

    let lite_bundle = mm3a_fot::builtin_patch_bundle("v2-lite", false).unwrap();
    let full_bundle = mm3a_fot::builtin_patch_bundle("v2-full", false).unwrap();
    let debug_bundle = mm3a_fot::builtin_patch_bundle("v2-debug", false).unwrap();
    assert_eq!(lite_bundle.patches.len(), 62);
    assert_eq!(full_bundle.patches.len(), 96);
    assert_eq!(debug_bundle.patches.len(), 101);

    let tmp_dir = unique_temp_dir("m3-baseline-lock");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_dir = tmp_dir.join("out");

    // 合成伪装基线（即使命名为 MM3A-1.2.5.fot）必须被严格拒绝。
    let fake_125 = tmp_dir.join("MM3A-1.2.5.fot");
    std::fs::write(&fake_125, build_synthetic_stock_fot_for_tests()).unwrap();
    let err = crate::bridge::build_offline_patch_fot_command(
        &BuildPatchFotRequest {
            profile: PatchProfileId::V2Full,
            baseline_fot_path: fake_125.display().to_string(),
            xres_silent_pack: false,
        },
        &out_dir,
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::FotValidationFailed);
    assert_eq!(error_reason(&err), Some("baseline_version_mismatch"));

    // 若本机存在官方 MM3A-1.2.5.fot，进一步端到端构建并断言精确 SHA-256。
    if let Some(official_125) = find_local_official_125_fot() {
        let built = crate::bridge::build_offline_patch_fot_command(
            &BuildPatchFotRequest {
                profile: PatchProfileId::V2Full,
                baseline_fot_path: official_125.display().to_string(),
                xres_silent_pack: false,
            },
            &out_dir,
        )
        .unwrap();
        assert!(built.valid);
        assert_eq!(built.detected_profile, DetectedFotProfile::V2Full);
        assert!(!built.xres_silent_pack);
        let expected_sha = mm3a_fot::apply_patch_bundle(
            &std::fs::read(&official_125).unwrap(),
            &mm3a_fot::builtin_patch_bundle("v2-full", false).unwrap(),
        )
        .unwrap()
        .output_sha256;
        assert_eq!(built.sha256, expected_sha);
        assert_eq!(
            built.sha256,
            "77fdbb27ae05af1ff9d878ce6a5176f5810ca1787980cc3e4e3b45ede6c3c595"
        );
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn inspect_fot_file_detects_profile_from_bytes_never_filename() {
    use crate::dto::DetectedFotProfile;

    let tmp_dir = unique_temp_dir("m3-no-filename-guess");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let synthetic = build_synthetic_stock_fot_for_tests();

    for misleading_name in [
        "MM3A-v2-full.fot",
        "MM3A-v2-lite.fot",
        "MM3A-v2-debug.fot",
        "custom-v2-full-silent.fot",
    ] {
        let path = tmp_dir.join(misleading_name);
        std::fs::write(&path, &synthetic).unwrap();
        let inspected =
            crate::bridge::inspect_fot_file_command(&path.display().to_string()).unwrap();
        assert!(inspected.valid);
        assert_eq!(
            inspected.detected_profile,
            DetectedFotProfile::Unknown,
            "文件名 `{misleading_name}` 不得误导档位识别结果"
        );
        assert!(!inspected.xres_silent_pack);
    }

    if let Some(official_125) = find_local_official_125_fot() {
        let renamed_stock = tmp_dir.join("MM3A-v2-full-spoofed.fot");
        std::fs::copy(&official_125, &renamed_stock).unwrap();
        let inspected =
            crate::bridge::inspect_fot_file_command(&renamed_stock.display().to_string()).unwrap();
        assert_eq!(inspected.detected_profile, DetectedFotProfile::Stock125);
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn set_multipoint_labs_blocks_unconfirmed_enable_and_allows_disable() {
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        unique_temp_dir("m3-multipoint-guard"),
    );
    let _ = state.refresh_snapshot_async().await.unwrap();

    // 未经显式确认的 set_multipoint_labs_async(true, false, false) 必须被阻断。
    let err = state
        .set_multipoint_labs_async(true, false, false)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&err), Some("multipoint_ldac_mutex"));

    // 先经显式 Labs 确认入口开启，再通过同一入口安全关闭。
    let enabled_snap = state
        .set_multipoint_labs_async(true, true, true)
        .await
        .unwrap();
    assert!(enabled_snap.multipoint_enabled);

    let disabled_snap = state
        .set_multipoint_labs_async(false, false, false)
        .await
        .unwrap();
    assert!(!disabled_snap.multipoint_enabled);
}

#[cfg(unix)]
async fn spawn_test_daemon_uds(
    endpoint: std::path::PathBuf,
    controller: Arc<mm3a_core::Mm3aController>,
) -> (
    mm3a_daemon::DaemonRpcBackend,
    tokio::sync::watch::Sender<bool>,
    tokio::task::JoinHandle<Result<(), mm3a_daemon::DaemonError>>,
) {
    use mm3a_daemon::{DaemonConfig, DaemonRpcBackend, DaemonRuntime, DaemonServer};

    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: endpoint.clone(),
            ..DaemonConfig::default()
        },
        controller,
    ));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let server = DaemonServer::new(runtime);
    let task = tokio::spawn(async move { server.serve_until(shutdown_rx).await });

    let backend = DaemonRpcBackend::new(&endpoint, "mm3a-studio-test");
    for _ in 0..40 {
        if backend.ping().await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    (backend, shutdown_tx, task)
}

#[cfg(unix)]
#[tokio::test]
async fn daemon_uds_ota_preflight_blocks_unreachable_and_usb_connected() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};
    use mm3a_daemon::DaemonRpcBackend;

    let tmp_dir = unique_temp_dir("m3-daemon-ota-preflight");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    // 场景 0：daemon 不可达 -> Fail-Closed (ready=false, ble_connected=false, usb_disconnected=false)
    let missing_sock = ShortUdsPath::new("m0");
    let unreachable_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(DaemonRpcBackend::new(
            missing_sock.path(),
            "mm3a-studio-test",
        )),
        tmp_dir.join("out-unreachable"),
    );
    let unreachable_preflight = unreachable_state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(!unreachable_preflight.ready);
    assert!(!unreachable_preflight.ble_connected);
    assert!(!unreachable_preflight.usb_disconnected);
    assert_eq!(
        unreachable_preflight.blocking_reason.as_deref(),
        Some("daemon_unavailable")
    );

    // 场景 1：真实 DaemonServer UDS + HID & BLE 同时在线 -> 必须识别 usbDisconnected=false 并拦截预检与刷机
    let transport = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(transport.clone()),
        Some(transport),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let usb_ble_sock = ShortUdsPath::new("ub");
    let (backend, shutdown_tx, server_task) =
        spawn_test_daemon_uds(usb_ble_sock.path().to_path_buf(), ctrl).await;

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend),
        tmp_dir.join("out-usb-ble"),
    );
    let preflight = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(!preflight.ready);
    assert!(preflight.ble_connected);
    assert!(!preflight.usb_disconnected);
    assert_eq!(
        preflight.blocking_reason.as_deref(),
        Some("usb_still_connected")
    );

    let start_err = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Full,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(start_err.code, ErrorCode::OtaPreflightFailed);
    assert_eq!(error_reason(&start_err), Some("usb_still_connected"));

    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[cfg(unix)]
#[tokio::test]
async fn daemon_uds_ble_only_ota_starts_in_handshaking_and_streams_real_progress() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};
    use crate::state::SnapshotNotifier;

    let tmp_dir = unique_temp_dir("m3-daemon-ota-ble-only");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    // 真实 DaemonServer UDS + 仅 BLE 在线（hidConnected=false, bleConnected=true）
    let transport = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::Stock125,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(transport),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let ble_only_sock = ShortUdsPath::new("bo");
    let (backend, shutdown_tx, server_task) =
        spawn_test_daemon_uds(ble_only_sock.path().to_path_buf(), ctrl).await;

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend),
        tmp_dir.join("out-ble-only"),
    );

    let preflight = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(preflight.ready);
    assert!(preflight.ble_connected);
    assert!(preflight.usb_disconnected);
    assert!(preflight.fot_verified);
    assert_eq!(preflight.blocking_reason, None);

    let notified_phases = Arc::new(std::sync::Mutex::new(Vec::<(String, usize, u64)>::new()));
    let notified_clone = Arc::clone(&notified_phases);
    let notifier: SnapshotNotifier = Arc::new(move |snap| {
        if let Ok(mut log) = notified_clone.lock() {
            log.push((
                snap.ota.phase.clone(),
                snap.ota.blocks_sent,
                snap.ota.hold_remaining_ms,
            ));
        }
    });

    let (initial_snap_opt, initial_status) = state
        .start_ble_ff15_ota_with_notifier(
            &StartBleOtaRequest {
                fot_path: fot_path.display().to_string(),
                target_profile: OtaTargetProfile::V2Full,
                safety_checklist: vec![true; 5],
            },
            Some(notifier),
        )
        .await
        .unwrap();

    // 必须返回真实的初始进行态，绝不立即伪造 1674/1674 post_commit_hold 或提前切换固件轨道！
    assert_eq!(initial_status.phase, "handshaking");
    assert_eq!(initial_status.blocks_sent, 0);
    assert_eq!(initial_status.total_blocks, mm3a_fot::FOT_BLOCKS);
    assert_eq!(initial_status.hold_remaining_ms, 0);
    assert_eq!(
        initial_status.min_post_commit_hold_ms,
        mm3a_protocol::constants::OTA_MIN_POST_COMMIT_HOLD_MS
    );

    let initial_snap = initial_snap_opt.unwrap();
    assert_eq!(initial_snap.ota, initial_status);
    assert_eq!(initial_snap.firmware_track, FirmwareTrack::Stock125);

    // 等待后台进度追踪器从真实守护进程接收到 streaming 进度并推送快照通知
    let mut saw_real_streaming = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let current = state.snapshot().unwrap();
        if current.ota.phase == "streaming" && current.ota.blocks_sent > 0 {
            assert_eq!(current.ota.hold_remaining_ms, 0);
            assert_eq!(current.firmware_track, FirmwareTrack::Stock125);
            saw_real_streaming = true;
            break;
        }
    }
    assert!(
        saw_real_streaming,
        "后台进度追踪器应从真实 DaemonServer 接收到 streaming 进度更新"
    );
    assert!(
        !notified_phases.lock().unwrap().is_empty(),
        "OTA 进度变更应经回调广播 studio://snapshot-updated"
    );

    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

// ============================================================================
// Linux 专项与宿主健壮性回归测试（OTA 防误退、档位交叉拦截、断连 Fail-Closed、原子临时名与 XDG 自启）
// ============================================================================

#[cfg(desktop)]
#[test]
fn ota_active_exit_guard_and_wayland_popover_sizing_enforced() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    assert!(!state.is_ota_active());

    for active_phase in ["handshaking", "streaming", "post_commit_hold"] {
        state.set_ota_phase_for_test(active_phase);
        assert!(
            state.is_ota_active(),
            "阶段 {active_phase} 必须被判定为 OTA 活动保护期"
        );
        assert_eq!(
            decide_close_or_quit(state.is_ota_active(), false, false),
            CloseOrQuitDecision::BlockForActiveOta
        );
        assert_eq!(
            decide_close_or_quit(state.is_ota_active(), true, false),
            CloseOrQuitDecision::BlockForActiveOta
        );
        assert_eq!(
            decide_close_or_quit(state.is_ota_active(), false, true),
            CloseOrQuitDecision::BlockForActiveOta
        );
    }

    for inactive_phase in ["idle", "completed", "failed", "preview_simulated"] {
        state.set_ota_phase_for_test(inactive_phase);
        assert!(
            !state.is_ota_active(),
            "阶段 {inactive_phase} 不应阻塞正常关闭或退出"
        );
    }
    assert_eq!(
        decide_close_or_quit(false, true, false),
        CloseOrQuitDecision::HideMainToTray
    );
    assert_eq!(
        decide_close_or_quit(false, false, false),
        CloseOrQuitDecision::AllowClose
    );
    assert_eq!(
        decide_close_or_quit(false, false, true),
        CloseOrQuitDecision::ExitApp
    );

    // 尺寸升级至 360×520，Wayland 失焦防抖放宽至 320 ms。
    assert_eq!(POPOVER_WINDOW_SIZE, (360.0, 520.0));
    assert_eq!(popover_blur_debounce(false), POPOVER_BLUR_DEBOUNCE);
    assert_eq!(popover_blur_debounce(true), POPOVER_BLUR_DEBOUNCE_WAYLAND);
    assert_eq!(POPOVER_BLUR_DEBOUNCE_WAYLAND, Duration::from_millis(320));

    let mut wayland_tracker = PopoverToggleTracker::with_debounce(popover_blur_debounce(true));
    let t0 = Instant::now();
    wayland_tracker.mark_shown(t0);
    // 菜单触发打开后 250 ms 内的瞬态失焦在 Wayland 下必须忽略。
    assert!(!wayland_tracker.should_hide_on_blur(t0 + Duration::from_millis(250)));
    // 超过 320 ms 后正常失焦隐藏。
    assert!(wayland_tracker.should_hide_on_blur(t0 + Duration::from_millis(350)));
}

#[tokio::test]
async fn start_ble_ff15_ota_blocks_target_profile_mismatch_from_fot_bytes() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};
    use mm3a_fot::{builtin_patch_bundle, detect_fot_profile_from_bytes, repack_fot, unpack_fot};

    let tmp_dir = unique_temp_dir("ota-profile-mismatch");
    std::fs::create_dir_all(&tmp_dir).unwrap();

    // 基于合成合法 .fot 注入全部 v2-debug 字节补丁并重打包，使字节级检测识别为 v2-debug。
    let base = build_synthetic_stock_fot_for_tests();
    let image = unpack_fot(&base).unwrap();
    let mut xcod = image.xcod;
    let debug_bundle = builtin_patch_bundle("v2-debug", false).unwrap();
    for chunk in &debug_bundle.patches {
        let start = chunk.xcod_offset as usize;
        let end = start + chunk.patch_bytes.len();
        xcod[start..end].copy_from_slice(&chunk.patch_bytes);
    }
    let debug_fot = repack_fot(&base, &xcod, Some(&image.xres)).unwrap();
    let (detected, _) = detect_fot_profile_from_bytes(&debug_fot).unwrap();
    assert_eq!(detected, Some("v2-debug"));

    let debug_path = tmp_dir.join("pretend-stock-1.2.5.fot");
    std::fs::write(&debug_path, &debug_fot).unwrap();

    let state = StudioState::with_track(FirmwareTrack::V2Full);
    // 选了回滚 stock-1.2.5，但文件字节实测为 v2-debug -> 必须立即拦截！
    let mismatch_err = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: debug_path.display().to_string(),
            target_profile: OtaTargetProfile::Stock125,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(mismatch_err.code, ErrorCode::FotValidationFailed);
    assert_eq!(
        error_reason(&mismatch_err),
        Some("ota_target_profile_mismatch")
    );
    assert_eq!(
        mismatch_err
            .details
            .as_ref()
            .and_then(|d| d.get("targetProfile"))
            .and_then(serde_json::Value::as_str),
        Some("stock-1.2.5")
    );
    assert_eq!(
        mismatch_err
            .details
            .as_ref()
            .and_then(|d| d.get("detectedProfile"))
            .and_then(serde_json::Value::as_str),
        Some("v2-debug")
    );

    // 当目标档位与字节实测一致（v2-debug == v2-debug）时放行进入后续流程。
    let (_, matched_status) = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: debug_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Debug,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap();
    assert_eq!(matched_status.phase, "preview_simulated");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[cfg(unix)]
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn daemon_disconnect_falls_back_fail_closed_and_syncs_eq_peq_and_events() {
    use crate::state::{SnapshotNotifier, run_daemon_event_loop};

    let tmp_dir = unique_temp_dir("daemon-disconnect-sync");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let sock_guard = ShortUdsPath::new("dc");
    let sock_path = sock_guard.path().to_path_buf();

    let transport = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(transport.clone()),
        Some(transport),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let (backend, shutdown_tx, server_task) = spawn_test_daemon_uds(sock_path.clone(), ctrl).await;

    let state = Arc::new(StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend.clone()),
        tmp_dir.join("out"),
    ));

    // 先保存自定义偏好，确保断连回退离线时绝不丢失用户视觉与语言设置。
    let (_, _) = state
        .set_visual_preferences(VisualPreferencesDto {
            theme: StudioTheme::SakuraSky,
            locale: StudioLocale::EnUs,
            overdrive_unlocked: false,
            pure_monitor_mode: true,
            minimize_to_tray: false,
            launch_at_login: false,
            auto_reconnect_on_wake: true,
            ..VisualPreferencesDto::default()
        })
        .unwrap();

    // 1. 守护进程在线时刷新进入 daemon_rpc 已连接态。
    let online = state.refresh_snapshot_async().await.unwrap();
    assert!(online.connected);
    assert_eq!(online.transport_mode, "daemon_rpc");
    assert_eq!(online.firmware_track, FirmwareTrack::V2Full);

    // 2. set_eq_preset_async 真实硬件/守护进程分支仅切换 eq_preset，绝不拿假 preset_gains 覆写 peq_bands。
    let bands_before_music = online.peq_bands.clone();
    let pre_gain_before_music = online.pre_gain_db;
    let after_music = state.set_eq_preset_async(EqPreset::Music).await.unwrap();
    assert_eq!(after_music.eq_preset, EqPreset::Music);
    assert_eq!(after_music.peq_bands, bands_before_music);
    assert!((after_music.pre_gain_db - pre_gain_before_music).abs() < 1e-4);

    // 3. apply_peq_bands_async 传入更保守负余量时真实同步。
    let mut bands = default_peq_bands();
    bands[0].gain_db = 2.0;
    let after_peq = state
        .apply_peq_bands_async(bands, -6.0, false)
        .await
        .unwrap();
    assert_eq!(after_peq.eq_preset, EqPreset::CustomPeq);
    assert!((after_peq.pre_gain_db - (-6.0)).abs() < 0.05);

    // 4. 启动后台事件订阅循环并关闭守护进程，验证自动检测断连并广播离线 Fail-Closed 快照。
    let broadcasts = Arc::new(std::sync::Mutex::new(Vec::<(u64, bool, String)>::new()));
    let broadcasts_clone = Arc::clone(&broadcasts);
    let notifier: SnapshotNotifier = Arc::new(move |snap| {
        if let Ok(mut list) = broadcasts_clone.lock() {
            list.push((snap.revision, snap.connected, snap.transport_mode.clone()));
        }
    });

    let (sub_stop_tx, sub_stop_rx) = tokio::sync::watch::channel(false);
    let state_for_sub = Arc::clone(&state);
    let notifier_for_sub = Arc::clone(&notifier);
    let sub_task = tokio::spawn(async move {
        run_daemon_event_loop(
            backend,
            move || {
                let st = Arc::clone(&state_for_sub);
                let cb = Arc::clone(&notifier_for_sub);
                async move {
                    let _ = st.refresh_snapshot_with_notifier(Some(&cb)).await;
                }
            },
            Some(sub_stop_rx),
        )
        .await;
    });

    tokio::time::sleep(Duration::from_millis(80)).await;
    let rev_before_drop = state.snapshot().unwrap().revision;

    // 停止守护进程服务器并清理 socket，模拟 daemon 崩溃/停止。
    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_file(&sock_path);

    let mut saw_disconnected = false;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let current = state.snapshot().unwrap();
        if !current.connected {
            assert_eq!(current.transport_mode, "disconnected");
            assert_eq!(current.firmware_track, FirmwareTrack::Stock125);
            assert!(current.revision > rev_before_drop);
            assert_eq!(current.preferences.theme, StudioTheme::SakuraSky);
            assert_eq!(current.preferences.locale, StudioLocale::EnUs);
            saw_disconnected = true;
            break;
        }
    }
    assert!(
        saw_disconnected,
        "守护进程断开后应自动回退为 Fail-Closed 离线态并保留偏好"
    );
    assert!(
        broadcasts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, connected, mode)| !connected && mode == "disconnected"),
        "断连回退离线时必须广播 studio://snapshot-updated"
    );

    let _ = sub_stop_tx.send(true);
    let _ = sub_task.await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn controller_set_auto_sleep_forwards_timeout_and_disables_off_timer() {
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        unique_temp_dir("ctrl-sleep-forward"),
    );
    let _ = state.refresh_snapshot_async().await.unwrap();

    // 开启自定义超时 900s + 独立纯 RAM 30 分钟倒计时关机（绝不借道 set_auto_sleep 擦写 Flash），
    // 再显式关闭倒计时关机 (false, 0) 与修改超时为 600s。
    let enabled_sleep = state
        .set_auto_sleep_async(SleepConfig {
            auto_sleep_enabled: true,
            timeout_sec: 900,
            off_timer_enabled: false,
            off_timer_minutes: 0,
        })
        .await
        .unwrap();
    assert_eq!(enabled_sleep.sleep.timeout_sec, 900);

    let enabled_off = state.set_off_timer_async(true, 30).await.unwrap();
    assert!(enabled_off.sleep.off_timer_enabled);
    assert_eq!(enabled_off.sleep.off_timer_minutes, 30);

    let disabled_off = state.set_off_timer_async(false, 0).await.unwrap();
    assert!(!disabled_off.sleep.off_timer_enabled);
    assert_eq!(disabled_off.sleep.off_timer_minutes, 0);

    let updated_sleep = state
        .set_auto_sleep_async(SleepConfig {
            auto_sleep_enabled: true,
            timeout_sec: 600,
            off_timer_enabled: false,
            off_timer_minutes: 0,
        })
        .await
        .unwrap();
    assert_eq!(updated_sleep.sleep.timeout_sec, 600);
    assert!(!updated_sleep.sleep.off_timer_enabled);
    assert_eq!(updated_sleep.sleep.off_timer_minutes, 0);

    // 刷新硬件快照，验证 timeout_sec=600 已真实下发至设备端（而非仅留在本地内存）。
    let refreshed = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(refreshed.sleep.timeout_sec, 600);
}

#[tokio::test]
async fn bridge_atomic_temp_names_are_unique_and_community_code_login_rejected() {
    use crate::bridge::{next_atomic_temp_path, write_bytes_atomically};
    use crate::dto::{CommunityAuthMode, CommunityLoginRequest, CommunityRegionDto};

    let tmp_dir = unique_temp_dir("atomic-write-seq");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let target = tmp_dir.join("artifact.fot");

    let p1 = next_atomic_temp_path(&target);
    let p2 = next_atomic_temp_path(&target);
    assert_ne!(p1, p2, "同进程连续生成的原子写临时文件名必须全局唯一");
    let pid_marker = format!(".tmp.{}.", std::process::id());
    assert!(p1.to_string_lossy().contains(&pid_marker));
    assert!(p2.to_string_lossy().contains(&pid_marker));

    write_bytes_atomically(&target, b"hello-mm3a-atomic").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"hello-mm3a-atomic");

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        "http://127.0.0.1:1".to_owned(),
    );
    let code_err = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Code,
            account: "13800138000".to_owned(),
            secret: "123456".to_owned(),
        })
        .await
        .unwrap_err();
    assert_eq!(code_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&code_err),
        Some("community_code_login_unsupported")
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn unsupported_by_firmware_track_features_normalize_to_english_i18n_keys() {
    use crate::error::normalize_core_feature_key;

    let cases = [
        ("输入源直切（HID 0x2D / GAIA F23）", "input_source_switch"),
        ("动态自动休眠（HID 0x39 / GAIA F31）", "auto_sleep"),
        (
            "WS2812B 调光与自定义 RGB（HID 0x25 / GAIA F31）",
            "led_rgb_dimming",
        ),
        (
            "0.05 dB L/R 声道平衡衰减（HID 0x3D / GAIA F31 op 0x0F）",
            "lr_balance",
        ),
        (
            "一键单声道 -3 dB 下混（HID 0x3D / GAIA F31 op 0x0F）",
            "mono_downmix",
        ),
        (
            "开机默认输入源与持久化标志位（HID 0x29 / GAIA F31 op 0x09）",
            "boot_default_input",
        ),
        (
            "远程进入蓝牙配对（HID 0x3C / GAIA F31 op 0x0C）",
            "bt_advanced_ctrl",
        ),
        (
            "蓝牙一拖二 Labs（HID 0x3C / GAIA F31 op 0x0E）",
            "bt_multipoint_labs",
        ),
        ("免拆机调试台受控 ACM8625S I2C 读取", "acm_i2c_debug"),
        ("免拆机调试台只读白名单 RAM 快照", "debug_ram_snapshot"),
    ];

    for (raw_zh, expected_key) in cases {
        assert_eq!(normalize_core_feature_key(raw_zh), expected_key);
        let err = CommandError::from(CoreError::UnsupportedByFirmwareTrack {
            feature: raw_zh,
            required: FirmwareTrack::V2Full,
            current: FirmwareTrack::Stock125,
        });
        assert_eq!(err.code, ErrorCode::UnsupportedCapability);
        let feature_val = err
            .details
            .as_ref()
            .and_then(|d| d.get("feature"))
            .and_then(serde_json::Value::as_str)
            .unwrap();
        assert_eq!(feature_val, expected_key);
        assert!(
            !feature_val
                .chars()
                .any(|ch| ('\u{4E00}'..='\u{9FFF}').contains(&ch)),
            "规范化后的 feature 键不得包含中文字符：{feature_val}"
        );
    }

    // 同时覆盖 mm3a-daemon 透传的 UnsupportedCapability RPC 错误规范化。
    let rpc_err = CommandError::from(mm3a_daemon::DaemonError::Rpc {
        code: mm3a_daemon::RpcErrorCode::UnsupportedCapability,
        message: "unsupported".to_owned(),
        recoverable: true,
        details: Some(serde_json::json!({
            "feature": "动态自动休眠（HID 0x39 / GAIA F31）",
            "requiredTrack": FirmwareTrack::V2Full,
            "currentTrack": FirmwareTrack::V2Lite,
        })),
    });
    assert_eq!(error_reason(&rpc_err), Some("unsupported_capability"));
    assert_eq!(
        rpc_err
            .details
            .as_ref()
            .and_then(|d| d.get("feature"))
            .and_then(serde_json::Value::as_str),
        Some("auto_sleep")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn linux_xdg_autostart_writes_and_cleans_desktop_entry_atomically() {
    use crate::autostart::{
        AUTOSTART_DESKTOP_FILE_NAME, escape_desktop_exec_path, sync_linux_autostart_in_dir,
    };

    let tmp_dir = unique_temp_dir("linux-xdg-autostart");
    let autostart_dir = tmp_dir.join("autostart");
    let exec_path = std::path::PathBuf::from("/opt/MM3A Studio/mm3a-studio");

    assert_eq!(
        escape_desktop_exec_path(&exec_path),
        "\"/opt/MM3A Studio/mm3a-studio\""
    );

    // 开启：原子创建目录并写入标准 .desktop 文件，不残留临时文件。
    let desktop_path = sync_linux_autostart_in_dir(&autostart_dir, true, &exec_path).unwrap();
    assert_eq!(
        desktop_path,
        autostart_dir.join(AUTOSTART_DESKTOP_FILE_NAME)
    );
    assert!(desktop_path.is_file());
    let content = std::fs::read_to_string(&desktop_path).unwrap();
    assert!(content.contains("[Desktop Entry]"));
    assert!(content.contains("Type=Application"));
    assert!(content.contains("Name=MM3A Studio"));
    assert!(content.contains("Exec=\"/opt/MM3A Studio/mm3a-studio\""));
    assert!(content.contains("X-GNOME-Autostart-enabled=true"));

    let entries: Vec<_> = std::fs::read_dir(&autostart_dir)
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(entries.len(), 1, "原子写入后目录内不应残留临时文件");

    // 关闭：安全移除 .desktop 文件，重复关闭保持幂等。
    let _ = sync_linux_autostart_in_dir(&autostart_dir, false, &exec_path).unwrap();
    assert!(!desktop_path.exists());
    assert!(sync_linux_autostart_in_dir(&autostart_dir, false, &exec_path).is_ok());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

// ============================================================================
// 双模自动回退（mm3a-daemon 优先 + 进程内原生 Mm3aController 回退 + 预览模式隔离）
// ============================================================================

#[tokio::test]
async fn daemon_unavailable_falls_back_to_in_process_controller_for_read_and_write() {
    #[cfg(unix)]
    let missing_sock = ShortUdsPath::new("fb");
    #[cfg(unix)]
    let missing_path = missing_sock.path().to_path_buf();
    #[cfg(not(unix))]
    let missing_path = unique_temp_dir("fb-missing").join("missing.sock");

    let unreachable_daemon =
        mm3a_daemon::DaemonRpcBackend::new(missing_path, "mm3a-studio-fallback-test");

    // 1. 纯 USB HID 挂载：daemon 不可达时自动回退进程内控制器读写并回报 "usb_hid"
    let usb_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(usb_mock.clone()),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        Some(unreachable_daemon),
        unique_temp_dir("fb-dual"),
        false,
        false,
    );

    let snap = state.refresh_snapshot_async().await.unwrap();
    assert!(snap.connected);
    assert_eq!(snap.transport_mode, "usb_hid");
    assert_eq!(snap.firmware_track, FirmwareTrack::V2Full);
    assert!(snap.vu.is_some());

    // 二次刷新内容未变化时 revision 保持稳定（避免后台 3s 轮询冗余广播）
    let snap_again = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(snap_again.revision, snap.revision);

    // 经进程内控制器真实写入并回读状态
    let after_input = state
        .set_input_source_async(InputSource::Optical)
        .await
        .unwrap();
    assert_eq!(after_input.input_source, InputSource::Optical);
    let after_vol = state.set_master_volume_async(13, false).await.unwrap();
    assert_eq!(after_vol.master_volume, 13);

    // 2. 补挂 BLE 后自动回报双通道 "usb_hid+ble_gaia"
    ctrl.attach_ble(usb_mock.clone()).await;
    let dual_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(dual_snap.connected);
    assert_eq!(dual_snap.transport_mode, "usb_hid+ble_gaia");

    // 3. 拔除 USB 仅剩 BLE 时自动回报 "ble_gaia"
    ctrl.detach_hid().await;
    let ble_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(ble_snap.connected);
    assert_eq!(ble_snap.transport_mode, "ble_gaia");

    // 4. 全断开后严格保持 Fail-Closed 离线态，写命令返回 DEVICE_NOT_FOUND
    ctrl.detach_ble().await;
    let off_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(!off_snap.connected);
    assert_eq!(off_snap.transport_mode, "disconnected");
    let write_err = state
        .set_input_source_async(InputSource::Aux)
        .await
        .unwrap_err();
    assert_eq!(write_err.code, ErrorCode::DeviceNotFound);
}

#[cfg(unix)]
#[tokio::test]
async fn daemon_online_takes_priority_and_releases_in_process_controller_handles() {
    let sock_guard = ShortUdsPath::new("prio");
    let sock_path = sock_guard.path().to_path_buf();
    let backend_endpoint =
        mm3a_daemon::DaemonRpcBackend::new(&sock_path, "mm3a-studio-priority-test");

    // 进程内控制器先持有 Stock125 USB HID 句柄（模拟用户未启动 daemon 时直连状态）
    let local_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::Stock125,
    ));
    let local_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(local_mock),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&local_ctrl)),
        Some(backend_endpoint),
        unique_temp_dir("prio-handoff"),
        false,
        false,
    );

    let direct_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(direct_snap.connected);
    assert_eq!(direct_snap.transport_mode, "usb_hid");
    assert_eq!(direct_snap.firmware_track, FirmwareTrack::Stock125);
    assert_eq!(local_ctrl.transport_status().await, (true, false));

    // 启动运行在 V2Debug 上的真实 DaemonServer UDS
    let daemon_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Debug,
    ));
    let daemon_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(daemon_mock.clone()),
        Some(daemon_mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let (_backend, shutdown_tx, server_task) =
        spawn_test_daemon_uds(sock_path.clone(), daemon_ctrl).await;

    // 再次刷新：必须优先切换至 daemon_rpc，并立即释放进程内控制器句柄防止争抢 HID
    let daemon_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(daemon_snap.connected);
    assert_eq!(daemon_snap.transport_mode, "daemon_rpc");
    assert_eq!(daemon_snap.firmware_track, FirmwareTrack::V2Debug);
    assert_eq!(
        local_ctrl.transport_status().await,
        (false, false),
        "切换至 mm3a-daemon 时必须先释放进程内 HID/BLE 句柄避免争抢"
    );

    // 写命令经由 daemon 成功路由
    let after_src = state
        .set_input_source_async(InputSource::Coax)
        .await
        .unwrap();
    assert_eq!(after_src.input_source, InputSource::Coax);

    // 关闭 daemon 后，刷新回到 Fail-Closed 离线态
    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_file(&sock_path);

    let offline_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(!offline_snap.connected);
    assert_eq!(offline_snap.transport_mode, "disconnected");
}

#[tokio::test]
async fn preview_mode_survives_background_refresh_and_user_refresh_restores_hardware() {
    #[cfg(unix)]
    let missing_sock = ShortUdsPath::new("prev");
    #[cfg(unix)]
    let missing_path = missing_sock.path().to_path_buf();
    #[cfg(not(unix))]
    let missing_path = unique_temp_dir("prev-missing").join("missing.sock");

    let unreachable_daemon =
        mm3a_daemon::DaemonRpcBackend::new(missing_path, "mm3a-studio-preview-test");
    let stock_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::Stock125,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(stock_mock),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        Some(unreachable_daemon),
        unique_temp_dir("prev-iso"),
        true,
        false,
    );

    // 1. 初始探测连接真机 Stock125
    let hw_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(hw_snap.connected);
    assert_eq!(hw_snap.transport_mode, "usb_hid");
    assert_eq!(hw_snap.firmware_track, FirmwareTrack::Stock125);

    // 2. 开发态手动切入 V2Debug 预览轨
    let preview_snap = state
        .set_firmware_track_preview(FirmwareTrack::V2Debug)
        .unwrap();
    assert_eq!(preview_snap.firmware_track, FirmwareTrack::V2Debug);
    assert!(preview_snap.transport_mode.starts_with("preview_"));

    // 3. 后台轮询（refresh_snapshot_async）不得覆盖手动预览轨
    let after_bg = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(after_bg.firmware_track, FirmwareTrack::V2Debug);
    assert!(after_bg.transport_mode.starts_with("preview_"));

    // 4. 用户显式点击「立即重试连接 / 刷新设备」后退出预览覆写并恢复真机状态
    let restored = state.refresh_snapshot_for_user_request(None).await.unwrap();
    assert!(restored.connected);
    assert_eq!(restored.transport_mode, "usb_hid");
    assert_eq!(restored.firmware_track, FirmwareTrack::Stock125);
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn community_list_presets_fetches_cdn_peq_files_clamps_caches_and_skips_broken() {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let peq_file_hits = Arc::new(AtomicUsize::new(0));
    let peq_file_hits_srv = Arc::clone(&peq_file_hits);
    let recorded_targets = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let recorded_targets_srv = Arc::clone(&recorded_targets);

    std::thread::spawn(move || {
        for stream_res in listener.incoming() {
            let Ok(mut stream) = stream_res else {
                break;
            };
            let hits = Arc::clone(&peq_file_hits_srv);
            let targets = Arc::clone(&recorded_targets_srv);
            std::thread::spawn(move || {
                let mut buf = [0_u8; 4096];
                let Ok(n) = stream.read(&mut buf) else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let head = String::from_utf8_lossy(&buf[..n]);
                let target = head
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or_default()
                    .to_owned();
                if let Ok(mut guard) = targets.lock() {
                    guard.push(target.clone());
                }

                let (status, reason, content_type, body) = if target
                    .starts_with("/api/v2/peq-configs/all?")
                {
                    if target.contains("?page=")
                        || target.contains("&page=")
                        || target.contains("productuuid=")
                    {
                        (
                            400,
                            "Bad Request",
                            "application/json",
                            r#"{"statusCode":400,"message":"Bad Request"}"#.to_owned(),
                        )
                    } else {
                        (
                            200,
                            "OK",
                            "application/json",
                            format!(
                                r#"{{
                                    "code": 0,
                                    "desc": "success",
                                    "data": {{
                                        "list": [
                                            {{
                                                "uuid": "5e6ed30b-13cb-481a-8342-f850904fbd41",
                                                "title": "钻石桌面调音 Diamond Desktop",
                                                "file": "peq-config-file/diamond.txt",
                                                "desc": "Cut-only desktop EQ",
                                                "like": "15",
                                                "favorite": "6",
                                                "downloadcount": "120",
                                                "productuuid": "{MM3A_PRODUCT_UUID}",
                                                "productUuid": "{MM3A_PRODUCT_UUID}",
                                                "username": "thomasc",
                                                "isLiked": true,
                                                "isFeatured": true,
                                                "newTags": [{{"uuid": "nt1", "title": "监听参考", "type": "music"}}]
                                            }},
                                            {{
                                                "uuid": "broken-preset-id",
                                                "title": "Broken File Preset",
                                                "file": "peq-config-file/missing.txt",
                                                "desc": "missing",
                                                "like": "1",
                                                "favorite": "0",
                                                "downloadcount": "0",
                                                "productUuid": "{MM3A_PRODUCT_UUID}",
                                                "username": "tester"
                                            }},
                                            {{
                                                "uuid": "ten-band-preset-id",
                                                "title": "10-Band Headphone Preset",
                                                "file": "peq-config-file/ten_bands.txt",
                                                "desc": "too many bands",
                                                "like": "2",
                                                "favorite": "0",
                                                "downloadcount": "3",
                                                "productUuid": "{MM3A_PRODUCT_UUID}",
                                                "username": "tester"
                                            }}
                                        ],
                                        "total": 3
                                    }}
                                }}"#
                            ),
                        )
                    }
                } else if target == "/peq-config-file/diamond.txt" {
                    hits.fetch_add(1, Ordering::SeqCst);
                    (
                        200,
                        "OK",
                        "text/plain; charset=utf-8",
                        r#"[
                            {"id":"0","frequency":"185","gain":"-4.796875","q":"0.7109375","filter":"4"},
                            {"id":"1","frequency":"365","gain":"16.0","q":"20.0","filter":"0"},
                            {"id":"2","frequency":"100","gain":"-2.5","q":"0.8","filter":"3"}
                        ]"#
                        .to_owned(),
                    )
                } else if target == "/peq-config-file/ten_bands.txt" {
                    let mut arr = Vec::new();
                    for i in 0..10 {
                        arr.push(format!(
                            r#"{{"id":"{i}","frequency":"{}","gain":"0","q":"1.0","filter":"0"}}"#,
                            100 + i * 100
                        ));
                    }
                    (
                        200,
                        "OK",
                        "text/plain; charset=utf-8",
                        format!("[{}]", arr.join(",")),
                    )
                } else {
                    (
                        404,
                        "Not Found",
                        "application/json",
                        r#"{"message":"not found"}"#.to_owned(),
                    )
                };

                let raw = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(raw.as_bytes());
            });
        }
    });

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        format!("http://{addr}"),
    );

    // 首次拉取：应过滤 MM3A_PRODUCT_UUID、下载并钳位 diamond.txt，同时安全跳过 404 与 >8 段预设。
    let page = state
        .list_community_presets(None, None, None, None, None, None)
        .await
        .unwrap();
    let presets = &page.items;
    assert_eq!(presets.len(), 1);
    assert_eq!(page.page, 1);
    assert!(page.total >= 1);
    let p = &presets[0];
    assert_eq!(p.id, "5e6ed30b-13cb-481a-8342-f850904fbd41");
    assert_eq!(p.title, "钻石桌面调音 Diamond Desktop");
    assert_eq!(p.author, "thomasc");
    assert_eq!(p.tag, "监听参考");
    assert_eq!(p.tags, vec!["监听参考".to_owned()]);
    assert_eq!(p.likes, 15);
    assert_eq!(p.favorites_count, 6);
    assert_eq!(p.downloads, 120);
    assert!(p.liked);
    assert!(p.verified);
    assert!(p.is_featured);
    assert!(p.pre_gain_db <= 0.0);
    assert_eq!(p.bands.len(), 8);
    assert_eq!(p.bands[0].freq_hz, 185);
    assert_eq!(p.bands[0].filter_type, FilterType::HighShelf);
    assert!((p.bands[1].gain_db - 12.0).abs() < f32::EPSILON);
    assert!((p.bands[1].q - 10.0).abs() < f32::EPSILON);
    assert_eq!(p.bands[2].filter_type, FilterType::LowShelf);
    assert_eq!(p.bands[3].filter_type, FilterType::Off);
    assert_eq!(peq_file_hits.load(Ordering::SeqCst), 1);

    // 二次刷新：diamond.txt 应命中内存缓存，零重复下载。
    let page_again = state
        .list_community_presets(None, None, None, None, None, None)
        .await
        .unwrap();
    assert_eq!(page_again.items.len(), 1);
    assert_eq!(peq_file_hits.load(Ordering::SeqCst), 1);

    let targets = recorded_targets.lock().unwrap();
    let list_target = targets
        .iter()
        .find(|t| t.starts_with("/api/v2/peq-configs/all?"))
        .unwrap();
    assert!(list_target.contains("pageIndex=1"));
    assert!(list_target.contains(&format!("productUuid={MM3A_PRODUCT_UUID}")));
    assert!(list_target.contains("orderType=DOWNLOAD"));
    assert!(list_target.contains("isDesc=true"));
}

#[test]
fn community_error_mapping_distinguishes_network_http_status_and_decode_failures() {
    use mm3a_community::CommunityError;

    // 真实网络超时/传输失败 -> TransportIo + community_network_error
    let timeout_err = CommandError::from(CommunityError::Timeout {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
    });
    assert_eq!(timeout_err.code, ErrorCode::TransportIo);
    assert_eq!(error_reason(&timeout_err), Some("community_network_error"));

    let transport_err = CommandError::from(CommunityError::Transport {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        message: "dns error".to_owned(),
    });
    assert_eq!(transport_err.code, ErrorCode::TransportIo);
    assert_eq!(
        error_reason(&transport_err),
        Some("community_network_error")
    );

    // 404 / 400 / Decode / ApiError 不再伪装成「网络超时」
    let not_found_err = CommandError::from(CommunityError::NotFound {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        message: "Not Found".to_owned(),
    });
    assert_eq!(not_found_err.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&not_found_err), Some("community_not_found"));
    assert_eq!(
        not_found_err
            .details
            .as_ref()
            .and_then(|d| d.get("status"))
            .and_then(serde_json::Value::as_u64),
        Some(404)
    );

    let bad_req_err = CommandError::from(CommunityError::HttpStatus {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        status: 400,
        message: "Bad Request".to_owned(),
    });
    assert_eq!(bad_req_err.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&bad_req_err), Some("community_http_status"));
    assert_eq!(
        bad_req_err
            .details
            .as_ref()
            .and_then(|d| d.get("status"))
            .and_then(serde_json::Value::as_u64),
        Some(400)
    );

    let decode_err = CommandError::from(CommunityError::Decode {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        message: "missing field".to_owned(),
    });
    assert_eq!(decode_err.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&decode_err), Some("community_decode_error"));

    let rate_err = CommandError::from(CommunityError::RateLimited {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        retry_after_secs: Some(30),
        message: "too many requests".to_owned(),
    });
    assert_eq!(rate_err.code, ErrorCode::TransportIo);
    assert_eq!(error_reason(&rate_err), Some("community_rate_limited"));

    let server_err = CommandError::from(CommunityError::ServerError {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        status: 502,
        message: "bad gateway".to_owned(),
    });
    assert_eq!(server_err.code, ErrorCode::TransportIo);
    assert_eq!(error_reason(&server_err), Some("community_server_error"));
}

#[test]
fn community_auth_api_codes_and_phone_password_error_map_precisely() {
    use mm3a_community::CommunityError;

    for (code, expected_reason) in [
        (1001, "community_invalid_credentials"),
        (1002, "community_username_exists"),
        (1003, "community_email_exists"),
        (1005, "community_account_disabled"),
        (1007, "community_code_expired"),
        (1008, "community_code_invalid"),
        (6001, "community_account_not_found"),
        (6002, "community_phone_not_bound"),
        (6004, "community_auth_required"),
        (6005, "community_auth_required"),
    ] {
        let mapped = CommandError::from(CommunityError::ApiError {
            endpoint: "POST api/v2/account/login".to_owned(),
            code,
            message: "business error".to_owned(),
        });
        assert_eq!(mapped.code, ErrorCode::InvalidArgs);
        assert_eq!(error_reason(&mapped), Some(expected_reason));
    }

    let phone_pw_err = CommandError::from(CommunityError::PhonePasswordUnsupported);
    assert_eq!(phone_pw_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&phone_pw_err),
        Some("community_phone_password_unsupported")
    );

    let invalid_auth_err = CommandError::from(CommunityError::InvalidAuthInput {
        field: "password",
        reason: "length".to_owned(),
    });
    assert_eq!(invalid_auth_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&invalid_auth_err),
        Some("community_invalid_args")
    );

    let api_err = CommandError::from(CommunityError::ApiError {
        endpoint: "GET api/v2/peq-configs/all".to_owned(),
        code: 9999,
        message: "unknown business error".to_owned(),
    });
    assert_eq!(api_err.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&api_err), Some("community_api_error"));
}

#[test]
fn community_web_url_whitelist_and_register_request_redaction() {
    use crate::bridge::resolve_community_web_url;
    use crate::dto::CommunityRegisterRequest;

    assert_eq!(
        resolve_community_web_url(CommunityRegionDto::Cn),
        "https://hub.moondroplab.tech/"
    );
    assert_eq!(
        resolve_community_web_url(CommunityRegionDto::En),
        "https://hub.moondroplab.com/"
    );
    assert_eq!(
        resolve_community_web_url(CommunityRegionDto::Kr),
        "https://hub.moondroplab.com/"
    );
    assert_eq!(
        resolve_community_web_url(CommunityRegionDto::Jp),
        "https://hub.moondrop.co.jp/"
    );

    let reg_req = CommunityRegisterRequest {
        region: CommunityRegionDto::Cn,
        username: "demo_listener".to_owned(),
        email: "user@example.invalid".to_owned(),
        password: "DemoPass123".to_owned(),
        code: "847291".to_owned(),
    };
    let dbg = format!("{reg_req:?}");
    assert!(!dbg.contains("DemoPass123"));
    assert!(!dbg.contains("847291"));
    assert!(dbg.contains("[REDACTED]"));
}

async fn read_full_http_request(stream: &mut tokio::net::TcpStream) -> String {
    use tokio::io::AsyncReadExt;

    let mut data = Vec::with_capacity(4096);
    let mut chunk = [0_u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        let n = stream.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..n]);
        if header_end.is_none()
            && let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let end = pos + 4;
            header_end = Some(end);
            let headers = String::from_utf8_lossy(&data[..pos]);
            for line in headers.lines() {
                if let Some((k, v)) = line.split_once(':')
                    && k.trim().eq_ignore_ascii_case("content-length")
                {
                    content_length = v.trim().parse::<usize>().unwrap_or(0);
                }
            }
        }
        if let Some(end) = header_end
            && data.len() >= end + content_length
        {
            break;
        }
    }
    String::from_utf8_lossy(&data).into_owned()
}

#[tokio::test]
async fn community_register_email_code_and_login_nickname_end_to_end() {
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    use crate::dto::{CommunityAuthMode, CommunityLoginRequest, CommunityRegisterRequest};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_handle = tokio::spawn(async move {
        for _ in 0..4 {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let req_text = read_full_http_request(&mut stream).await;
            let first_line = req_text.lines().next().unwrap_or("");
            let body_json: serde_json::Value = req_text
                .split_once("\r\n\r\n")
                .and_then(|(_, b)| serde_json::from_str(b).ok())
                .unwrap_or(serde_json::Value::Null);

            let resp_body = if first_line.starts_with("POST /api/v1/email/send ") {
                r#"{"code":200,"desc":"success"}"#
            } else if first_line.starts_with("POST /api/v2/account ") {
                r#"{"code":0,"desc":"success","data":{"uuid":"u-reg-1"}}"#
            } else if first_line.starts_with("POST /api/v2/account/login ") {
                if body_json
                    .get("username")
                    .and_then(serde_json::Value::as_str)
                    == Some("13800138000")
                {
                    r#"{"code":6001,"desc":"account not found","data":null}"#
                } else {
                    r#"{"code":0,"desc":"success","data":{"token":"tok_demo","refreshToken":"ref_demo","accessTokenExpiresIn":3600,"username":"demo_listener","nickname":"StarlightAudio"}}"#
                }
            } else {
                r#"{"code":404,"desc":"not found"}"#
            };

            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        format!("http://{addr}"),
    );

    state
        .community_send_email_code(CommunityRegionDto::Cn, "user@example.invalid")
        .await
        .unwrap();

    let reg_result = state
        .community_register(CommunityRegisterRequest {
            region: CommunityRegionDto::Cn,
            username: "demo_listener".to_owned(),
            email: "user@example.invalid".to_owned(),
            password: "DemoPass123".to_owned(),
            code: "847291".to_owned(),
        })
        .await
        .unwrap();
    assert_eq!(reg_result.region, CommunityRegionDto::Cn);
    assert_eq!(reg_result.username, "demo_listener");
    assert_eq!(reg_result.email_hint, "us***@example.invalid");

    let phone_err = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "13800138000".to_owned(),
            secret: "DemoPass123".to_owned(),
        })
        .await
        .unwrap_err();
    assert_eq!(phone_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&phone_err),
        Some("community_phone_password_unsupported")
    );

    let session = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "user@example.invalid".to_owned(),
            secret: "DemoPass123".to_owned(),
        })
        .await
        .unwrap();
    assert!(session.signed_in);
    assert_eq!(session.nickname.as_deref(), Some("StarlightAudio"));
    assert_eq!(
        session.account_hint.as_deref(),
        Some("us***@example.invalid")
    );

    let _ = server_handle.await;
}

#[tokio::test]
async fn step_master_volume_toggle_mute_and_switch_persistence_enforce_guards() {
    use crate::dto::{SwitchActionPayload, SwitchPersistenceRequest};
    use crate::switch_policy::{
        SwitchControlId, SwitchPersistenceMode, SwitchPersistencePolicy,
        switch_policy_table_for_track,
    };

    assert_eq!(
        switch_policy_table_for_track(FirmwareTrack::V2Full).len(),
        13
    );
    // V2Lite 下 lr_reverse 如实透出 PersistentOnly，绝不伪装支持临时模式
    let lite_table = switch_policy_table_for_track(FirmwareTrack::V2Lite);
    let lite_lr = lite_table
        .iter()
        .find(|e| e.id == SwitchControlId::LrReverse)
        .unwrap();
    assert_eq!(lite_lr.policy, SwitchPersistencePolicy::PersistentOnly);

    // 1. V2Full 相对步进与静音翻转（delta < 0 绝不误取消静音）
    let full = StudioState::with_track(FirmwareTrack::V2Full);
    let initial = full.snapshot().unwrap().master_volume;
    let stepped_up = full.step_master_volume_async(2, true).await.unwrap();
    assert_eq!(stepped_up.master_volume, (initial + 2).min(16));

    let stepped_down = full.step_master_volume_async(-1, true).await.unwrap();
    assert_eq!(stepped_down.master_volume, stepped_up.master_volume - 1);

    // 越界与 0 增量必须拒绝
    let zero_err = full.step_master_volume_async(0, true).await.unwrap_err();
    assert_eq!(zero_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&zero_err), Some("volume_step_delta_invalid"));

    let muted = full.toggle_mute_async().await.unwrap();
    assert!(muted.muted);
    // 静音状态下 delta < 0 必须保持静音态，仅 delta > 0 且 unmute_on_up=true 自动取消静音
    let down_while_muted = full.step_master_volume_async(-1, true).await.unwrap();
    assert!(down_while_muted.muted);
    let up_while_muted = full.step_master_volume_async(1, true).await.unwrap();
    assert!(!up_while_muted.muted);
    let muted_again = full.toggle_mute_async().await.unwrap();
    assert!(muted_again.muted);
    let unmuted = full.toggle_mute_async().await.unwrap();
    assert!(!unmuted.muted);

    // 2. 策略驱动开关持久化：双模式 LED 透传 persist，强制仅临时开关拒绝 persistent
    let temp_led = full
        .set_switch_with_persistence_async(&SwitchPersistenceRequest {
            action: SwitchActionPayload::LedState {
                led: LedConfig::from_mode(LedMode::VuRhythm, 90, [248, 250, 252], true),
            },
            persistence: Some(SwitchPersistenceMode::Temporary),
        })
        .await
        .unwrap();
    assert!(!temp_led.led.persist);
    assert_eq!(temp_led.led.mode, LedMode::VuRhythm);
    assert!(!temp_led.led.custom_rgb_enabled);
    assert_eq!(temp_led.led.brightness, 90);

    let off_timer_ok = full
        .set_switch_with_persistence_async(&SwitchPersistenceRequest {
            action: SwitchActionPayload::OffTimer {
                enabled: true,
                minutes: 45,
            },
            persistence: Some(SwitchPersistenceMode::Temporary),
        })
        .await
        .unwrap();
    assert!(off_timer_ok.sleep.off_timer_enabled);
    assert_eq!(off_timer_ok.sleep.off_timer_minutes, 45);

    let mono_persist_err = full
        .set_switch_with_persistence_async(&SwitchPersistenceRequest {
            action: SwitchActionPayload::MonoDownmix { enabled: true },
            persistence: Some(SwitchPersistenceMode::Persistent),
        })
        .await
        .unwrap_err();
    assert_eq!(mono_persist_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&mono_persist_err),
        Some("switch_persistence_temporary_only")
    );

    // 3. Stock125 相对步进触发 ADR-002 锁止，V2Lite 报 UnsupportedCapability
    let stock = StudioState::with_track(FirmwareTrack::Stock125);
    assert_eq!(
        stock
            .step_master_volume_async(1, true)
            .await
            .unwrap_err()
            .code,
        ErrorCode::FlashProtectionBlocked
    );

    let lite = StudioState::with_track(FirmwareTrack::V2Lite);
    assert_eq!(
        lite.step_master_volume_async(1, true)
            .await
            .unwrap_err()
            .code,
        ErrorCode::UnsupportedCapability
    );
}

#[test]
fn automation_config_store_persists_atomically_across_restarts() {
    use mm3a_storage::{StorageEngine, StoragePaths};

    use crate::automation_runtime::{
        AUTOMATION_KV_KEY, AutomationRuntime, DEFAULT_FOREGROUND_DEBOUNCE_MS,
        DesktopEnvironmentProbe,
    };

    let tmp_dir = unique_temp_dir("automation-config-store");
    let paths = StoragePaths::under_root(&tmp_dir);
    let env = DesktopEnvironmentProbe {
        os: "linux".to_owned(),
        is_mobile: false,
        is_wayland: true,
        wayland_compositor: Some("gnome".to_owned()),
    };

    {
        let storage = Arc::new(StorageEngine::open(paths.clone()).unwrap());
        let rt1 = AutomationRuntime::new(
            env.clone(),
            Some(Arc::clone(&storage)),
            DEFAULT_FOREGROUND_DEBOUNCE_MS,
        );
        let mut state1 = rt1.state().unwrap();
        state1.hotkeys[0].enabled = false;
        state1.scene_rules[2].enabled = true;
        rt1.sync_config(state1.hotkeys.clone(), state1.scene_rules.clone())
            .unwrap();
        assert!(storage.get_kv(AUTOMATION_KV_KEY).unwrap().is_some());
    }

    // 模拟重启重新打开 SQLite 库，自动化配置从 L2 app_kv_state 完整恢复
    let storage2 = Arc::new(StorageEngine::open(paths).unwrap());
    let rt2 = AutomationRuntime::new(env, Some(storage2), DEFAULT_FOREGROUND_DEBOUNCE_MS);
    let state2 = rt2.state().unwrap();
    assert!(!state2.hotkeys[0].enabled);
    assert!(state2.scene_rules[2].enabled);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn community_extended_profile_avatars_favorites_my_presets_tags_and_fr_catalog_end_to_end() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    use crate::dto::{CommunityAuthMode, CommunityLoginRequest};

    const TINY_PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x01];

    let avatar_hits = Arc::new(AtomicUsize::new(0));
    let avatar_hits_srv = Arc::clone(&avatar_hits);
    let recorded_list_targets = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let recorded_list_targets_srv = Arc::clone(&recorded_list_targets);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let avatar_hits = Arc::clone(&avatar_hits_srv);
            let recorded_targets = Arc::clone(&recorded_list_targets_srv);
            tokio::spawn(async move {
                let req_text = read_full_http_request(&mut stream).await;
                let first_line = req_text.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let target = parts.next().unwrap_or("");

                let (status, reason, content_type, body): (u16, &str, &str, Vec<u8>) =
                    match (method, target) {
                        ("POST", "/api/v2/account/login") => (
                            200,
                            "OK",
                            "application/json",
                            br#"{
                                "code": 0,
                                "desc": "success",
                                "data": {
                                    "token": "tok_ext",
                                    "refreshToken": "ref_ext",
                                    "accessTokenExpiresIn": 3600,
                                    "username": "studio_owner",
                                    "nickname": "StudioOwner",
                                    "userUuid": "u-owner-1",
                                    "email": "owner@example.invalid",
                                    "profilepic": "profilepic/owner.png"
                                }
                            }"#
                            .to_vec(),
                        ),
                        ("GET", "/api/v2/account/mine") => (
                            200,
                            "OK",
                            "application/json",
                            br#"{
                                "code": 0,
                                "desc": "success",
                                "data": {
                                    "uuid": "u-owner-1",
                                    "username": "studio_owner",
                                    "nickname": "StudioOwnerLive",
                                    "email": "owner@example.invalid",
                                    "profilepic": "profilepic/owner.png",
                                    "bio": "Desktop acoustics"
                                }
                            }"#
                            .to_vec(),
                        ),
                        ("GET", "/profilepic/owner.png" | "/profilepic/author_a.png") => {
                            avatar_hits.fetch_add(1, Ordering::SeqCst);
                            (200, "OK", "image/png", TINY_PNG.to_vec())
                        }
                        ("GET", "/profilepic/broken.svg") => (
                            200,
                            "OK",
                            "image/svg+xml",
                            b"<svg><script>alert(1)</script></svg>".to_vec(),
                        ),
                        ("GET", t) if t.starts_with("/api/v2/peq-configs/all?") => {
                            recorded_targets.lock().unwrap().push(t.to_owned());
                            (
                                200,
                                "OK",
                                "application/json",
                                format!(
                                    r#"{{
                                        "code": 0,
                                        "desc": "success",
                                        "data": {{
                                            "list": [
                                                {{
                                                    "uuid": "preset-a",
                                                    "title": "Vocal Crisp",
                                                    "desc": "Clean midrange",
                                                    "file": "peq-config-file/a.txt",
                                                    "username": "author_a",
                                                    "profilepic": "profilepic/author_a.png",
                                                    "like": "21",
                                                    "favorite": "9",
                                                    "downloadcount": "80",
                                                    "comment_count": "4",
                                                    "isLiked": false,
                                                    "isFavorited": false,
                                                    "isFeatured": true,
                                                    "createdAt": "2026-03-01T10:00:00Z",
                                                    "productUuid": "{MM3A_PRODUCT_UUID}",
                                                    "newTags": [
                                                        {{"uuid": "tag-vocal", "title": "人声"}},
                                                        {{"uuid": "tag-studio", "title": "监听"}}
                                                    ]
                                                }},
                                                {{
                                                    "uuid": "preset-b",
                                                    "title": "Broken Avatar Preset",
                                                    "desc": "Avatar fails safely",
                                                    "file": "peq-config-file/a.txt",
                                                    "username": "author_b",
                                                    "profilepic": "profilepic/broken.svg",
                                                    "like": "2",
                                                    "favorite": "1",
                                                    "downloadcount": "5",
                                                    "comment_count": "0",
                                                    "productUuid": "{MM3A_PRODUCT_UUID}"
                                                }}
                                            ],
                                            "total": 2
                                        }}
                                    }}"#
                                )
                                .into_bytes(),
                            )
                        }
                        ("GET", "/peq-config-file/a.txt") => (
                            200,
                            "OK",
                            "text/plain",
                            br#"[{"id":"0","frequency":"1000","gain":"-2.0","q":"1.2","filter":"0"}]"#
                                .to_vec(),
                        ),
                        ("PATCH", "/api/v2/peq-configs/preset-a/addFavorite") => (
                            200,
                            "OK",
                            "application/json",
                            br#"{"code":0,"data":{"favorite":"10"}}"#.to_vec(),
                        ),
                        ("PATCH", "/api/v2/peq-configs/preset-a/cancelFavorite") => (
                            200,
                            "OK",
                            "application/json",
                            br#"{"code":0,"data":{"favorite":"9"}}"#.to_vec(),
                        ),
                        ("GET", "/api/v2/peq-config-favorites/list") => (
                            200,
                            "OK",
                            "application/json",
                            format!(
                                r#"{{"code":0,"data":{{"list":[{{
                                    "uuid":"preset-a","title":"Vocal Crisp","desc":"Clean midrange",
                                    "file":"peq-config-file/a.txt","username":"author_a",
                                    "profilepic":"profilepic/author_a.png","favorite":"10",
                                    "productUuid":"{MM3A_PRODUCT_UUID}"
                                }}],"total":1}}}}"#
                            )
                            .into_bytes(),
                        ),
                        ("GET", "/api/v2/peq-configs/mine") => (
                            200,
                            "OK",
                            "application/json",
                            format!(
                                r#"{{"code":0,"data":{{"list":[{{
                                    "uuid":"my-preset-1","title":"My Nearfield","desc":"Mine",
                                    "file":"peq-config-file/a.txt","username":"studio_owner",
                                    "profilepic":"profilepic/owner.png",
                                    "productUuid":"{MM3A_PRODUCT_UUID}"
                                }}],"total":1}}}}"#
                            )
                            .into_bytes(),
                        ),
                        ("DELETE", "/api/v2/peq-configs/my-preset-1") => (
                            200,
                            "OK",
                            "application/json",
                            br#"{"code":0,"data":{}}"#.to_vec(),
                        ),
                        ("GET", "/api/v2/peq-config-tags/list") => (
                            200,
                            "OK",
                            "application/json",
                            r#"{"code":0,"data":[
                                {"uuid":"tag-b","title":"流行","type":"music","sortOrder":20},
                                {"uuid":"tag-a","title":"监听","type":"style","sortOrder":10}
                            ]}"#
                            .as_bytes()
                            .to_vec(),
                        ),
                        ("GET", p) if p == format!("/api/v1/products/{MM3A_PRODUCT_UUID}") => (
                            200,
                            "OK",
                            "application/json",
                            format!(
                                r#"{{
                                    "uuid": "{MM3A_PRODUCT_UUID}",
                                    "model": "MD-SP-007",
                                    "name": "MOONDROP MM3A",
                                    "isSpeaker": true,
                                    "hasotaconfig": true,
                                    "freqResponse": "freq/mm3a.txt"
                                }}"#
                            )
                            .into_bytes(),
                        ),
                        ("GET", "/api/v2/refresponse/list") => (
                            200,
                            "OK",
                            "application/json",
                            br#"{"code":0,"data":[
                                {"uuid":"ref-vdsf","name":"VDSF Target","file":"ref/vdsf.txt","tags":["OFFICIAL"],"type":"OFFICIAL"}
                            ]}"#
                            .to_vec(),
                        ),
                        ("GET", "/freq/mm3a.txt") => (
                            200,
                            "OK",
                            "text/plain",
                            b"20.0\t-12.5\n1000.0\t0.0\n20000.0\t-1.8\n".to_vec(),
                        ),
                        ("GET", "/ref/vdsf.txt") => (
                            200,
                            "OK",
                            "text/plain",
                            b"20.0\t1.5\n1000.0\t0.0\n20000.0\t-2.0\n".to_vec(),
                        ),
                        _ => (
                            404,
                            "Not Found",
                            "application/json",
                            br#"{"message":"not found"}"#.to_vec(),
                        ),
                    };

                let head = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        format!("http://{addr}"),
    );

    // 1. 登录并调用 get_community_session 丰富资料与头像 data URL
    let logged_in = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "owner@example.invalid".to_owned(),
            secret: "DemoPass123".to_owned(),
        })
        .await
        .unwrap();
    assert!(logged_in.signed_in);
    assert_eq!(logged_in.user_uuid.as_deref(), Some("u-owner-1"));
    assert_eq!(
        logged_in.avatar_data_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgoAAQ==")
    );

    let enriched = state.get_community_session().await.unwrap();
    assert_eq!(enriched.nickname.as_deref(), Some("StudioOwnerLive"));
    assert_eq!(enriched.bio.as_deref(), Some("Desktop acoustics"));
    assert_eq!(enriched.email.as_deref(), Some("owner@example.invalid"));
    assert_eq!(
        enriched.avatar_data_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgoAAQ==")
    );

    // 2. 拉取列表（含 tagUuid / page / pageSize / sort / featuredOnly），校验作者头像预取与异常头像静默降级
    let page = state
        .list_community_presets(
            Some("Vocal".to_owned()),
            Some("tag-vocal".to_owned()),
            Some(2),
            Some(25),
            Some("likes".to_owned()),
            Some(true),
        )
        .await
        .unwrap();
    let presets = &page.items;
    assert_eq!(presets.len(), 2);
    assert_eq!(page.page, 2);
    assert_eq!(page.page_size, 25);
    assert_eq!(presets[0].tags, vec!["人声", "监听"]);
    assert_eq!(presets[0].favorites_count, 9);
    assert_eq!(presets[0].comments_count, 4);
    assert!(presets[0].is_featured);
    assert_eq!(
        presets[0].created_at.as_deref(),
        Some("2026-03-01T10:00:00Z")
    );
    assert_eq!(
        presets[0].author_avatar_data_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgoAAQ==")
    );
    assert_eq!(
        presets[1].author_avatar_data_url, None,
        "SVG 头像必须被安全拒绝并降级为 None，不得拖垮整列表"
    );

    let list_q = recorded_list_targets
        .lock()
        .unwrap()
        .first()
        .unwrap()
        .clone();
    assert!(list_q.contains("pageIndex=2"));
    assert!(list_q.contains("pageSize=25"));
    assert!(list_q.contains("tagUuid=tag-vocal"));
    assert!(list_q.contains("title=Vocal"));
    assert!(list_q.contains("orderType=LIKE"));
    assert!(list_q.contains("isDesc=true"));
    assert!(list_q.contains("type=STAR"));

    // 3. 头像缓存命中：再次直接拉取同一路径不得产生重复网络请求
    let hits_before = avatar_hits.load(Ordering::SeqCst);
    let cached_avatar = state
        .fetch_community_avatar("profilepic/author_a.png")
        .await
        .unwrap();
    assert_eq!(cached_avatar, "data:image/png;base64,iVBORw0KGgoAAQ==");
    assert_eq!(avatar_hits.load(Ordering::SeqCst), hits_before);

    // 4. 收藏切换、收藏列表、我的发布与删除
    let fav_on = state.toggle_community_favorite("preset-a").await.unwrap();
    assert!(fav_on.favorited);
    assert_eq!(fav_on.favorites_count, 10);

    let favorites = state.list_community_favorites().await.unwrap();
    assert_eq!(favorites.len(), 1);
    assert!(favorites[0].favorited);

    let fav_off = state.toggle_community_favorite("preset-a").await.unwrap();
    assert!(!fav_off.favorited);
    assert_eq!(fav_off.favorites_count, 9);

    let mine = state.list_my_community_presets().await.unwrap();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].id, "my-preset-1");

    state.delete_community_preset("my-preset-1").await.unwrap();

    // 5. 标签列表按 sortOrder 升序返回
    let tags = state.list_community_tags().await.unwrap();
    assert_eq!(tags.len(), 2);
    assert_eq!(tags[0].uuid, "tag-a");
    assert_eq!(tags[1].uuid, "tag-b");

    // 6. 官方频响目录与参考曲线点表
    let fr_catalog = state.fetch_official_fr_catalog().await.unwrap();
    assert_eq!(fr_catalog.mm3a_original_points.len(), 3);
    assert!((fr_catalog.mm3a_original_points[0].spl_db - (-12.5)).abs() < 1e-6);
    assert_eq!(fr_catalog.reference_curves.len(), 1);
    assert_eq!(fr_catalog.reference_curves[0].uuid, "ref-vdsf");

    let ref_points = state
        .fetch_reference_curve_points(&fr_catalog.reference_curves[0].file)
        .await
        .unwrap();
    assert_eq!(ref_points.len(), 3);
    assert!((ref_points[0].spl_db - 1.5).abs() < 1e-6);
}

// ============================================================================
// dev-debug 后端调试底座单元测试（仅 `--features dev-debug` / `--all-features` 编译）
// ============================================================================

#[cfg(feature = "dev-debug")]
#[tokio::test]
async fn dev_debug_mock_track_switching_preserves_adr002_and_hardware_guards() {
    let dir = unique_temp_dir("dev-mock-tracks");
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        dir.clone(),
        true,
        true,
    );

    // 1. Stock125：ADR-002 高频音量硬锁止 + E-07 正增益拦截 + E-11 未确认 0x05 拦截绝不绕过。
    let stock = state
        .dev_switch_mock_track_async(FirmwareTrack::Stock125)
        .await
        .unwrap();
    assert!(stock.connected);
    assert_eq!(stock.firmware_track, FirmwareTrack::Stock125);
    assert!(stock.capabilities.has_stock_pre_gain_flash_wear_bug);

    let vol_err = state.set_master_volume_async(10, false).await.unwrap_err();
    assert_eq!(vol_err.code, ErrorCode::FlashProtectionBlocked);

    let pos_pg_err = state.set_pre_gain_db_async(1.5).await.unwrap_err();
    assert_eq!(pos_pg_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&pos_pg_err), Some("pre_gain_out_of_range"));

    let unconfirmed_05 = state
        .clear_bt_pair_and_power_off_async(false)
        .await
        .unwrap_err();
    assert_eq!(unconfirmed_05.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&unconfirmed_05),
        Some("dangerous_confirm_required")
    );

    // 2. V2Lite：允许 HID 输入切换与左右互换，但仍禁止 V2Full 独占的 HID 0x24 主音量与 boot_default_input。
    let lite = state
        .dev_switch_mock_track_async(FirmwareTrack::V2Lite)
        .await
        .unwrap();
    assert_eq!(lite.firmware_track, FirmwareTrack::V2Lite);
    assert!(!lite.capabilities.has_stock_pre_gain_flash_wear_bug);
    let lite_src = state
        .set_input_source_async(InputSource::Bluetooth)
        .await
        .unwrap();
    assert_eq!(lite_src.input_source, InputSource::Bluetooth);
    let lite_vol_err = state.set_master_volume_async(12, false).await.unwrap_err();
    assert_eq!(lite_vol_err.code, ErrorCode::UnsupportedCapability);
    let lite_boot_err = state
        .set_boot_default_input_async(Some(InputSource::Usb))
        .await
        .unwrap_err();
    assert_eq!(lite_boot_err.code, ErrorCode::UnsupportedCapability);

    // 3. V2Full：支持 HID 0x24 主音量、boot_default_input 与 lr_balance，但仍拒绝 V2Debug 独占 RAM 快照。
    let full = state
        .dev_switch_mock_track_async(FirmwareTrack::V2Full)
        .await
        .unwrap();
    assert_eq!(full.firmware_track, FirmwareTrack::V2Full);
    let full_vol = state.set_master_volume_async(12, false).await.unwrap();
    assert_eq!(full_vol.master_volume, 12);
    let full_boot = state
        .set_boot_default_input_async(Some(InputSource::Optical))
        .await
        .unwrap();
    assert_eq!(
        full_boot.boot_config.boot_default_source,
        Some(InputSource::Optical)
    );
    let full_bal = state.set_lr_balance_async(-1.5).await.unwrap();
    assert!((full_bal.lr_balance_db - (-1.5)).abs() < 1e-4);
    let full_ram_err = state.read_debug_ram_snapshot_async().await.unwrap_err();
    assert_eq!(full_ram_err.code, ErrorCode::UnsupportedCapability);

    // 4. V2Debug：支持 RAM 快照，但非法 ACM8625S 地址仍被硬件护栏拦截。
    let debug = state
        .dev_switch_mock_track_async(FirmwareTrack::V2Debug)
        .await
        .unwrap();
    assert_eq!(debug.firmware_track, FirmwareTrack::V2Debug);
    let ram = state.read_debug_ram_snapshot_async().await.unwrap();
    assert_eq!(ram.firmware_track, FirmwareTrack::V2Debug);
    let bad_i2c = state
        .write_acm_i2c_register_async("0x5A", 0x00, 0x01, 0x00)
        .await
        .unwrap_err();
    assert_eq!(bad_i2c.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&bad_i2c), Some("acm_i2c_debug_guard"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(feature = "dev-debug")]
#[tokio::test]
async fn dev_debug_fault_injection_covers_collision_peq_recovery_and_unmounted_error() {
    use crate::dev_debug::{DevInjectMockFaultRequest, apply_mock_fault};

    let state = StudioState::default();

    // 未启用进程内 Mock 时注入故障必须返回清晰 INVALID_ARGS。
    let not_active_err = apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::BleGaiaTimeout { enabled: true },
    )
    .await
    .unwrap_err();
    assert_eq!(not_active_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&not_active_err), Some("dev_mock_not_active"));

    // 切入 V2Full Mock 后注入 HID 串包：下次刷新必须报 HidCommandCollision 而非静默忽略。
    state
        .dev_switch_mock_track_async(FirmwareTrack::V2Full)
        .await
        .unwrap();
    let collision_res = apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::HidCollision {
            on_cmd: Some(mm3a_protocol::HidCommand::FirmwareVersion.as_u8()),
            actual_cmd: Some(mm3a_protocol::HidCommand::PreGain.as_u8()),
        },
    )
    .await
    .unwrap();
    assert!(collision_res.applied);
    let refresh_err = state.refresh_snapshot_async().await.unwrap_err();
    assert_eq!(refresh_err.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&refresh_err), Some("hid_command_collision"));

    // 注入 PEQ 频段写入失败：必须返回错误且不得遗留 -128 dB 静音。
    state.set_pre_gain_db_async(-3.0).await.unwrap();
    apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::PeqBandWriteFail { band: 3 },
    )
    .await
    .unwrap();
    let bands = default_peq_bands();
    let peq_err = state
        .apply_peq_bands_async(bands, -3.0, false)
        .await
        .unwrap_err();
    assert_eq!(peq_err.code, ErrorCode::TransportIo);
    let (_, transport, _) = state.dev_debug().mock_transport_and_controller().unwrap();
    assert_eq!(
        transport.current_pre_gain_60th(),
        -180,
        "PEQ 中途失败必须恢复原始 -3.0 dB（-180/60 dB），严禁遗留 -128 dB"
    );

    // 其余故障注入：OTA 错块/错序、GAIA 超时、陈旧 HID 报告与动态 NegotiatedMtu。
    apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::OtaBlockError {
            block_index: 4,
            status: 0x40,
        },
    )
    .await
    .unwrap();
    apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::OtaWrongAckSeq {
            block_index: 5,
            wrong_seq: None,
        },
    )
    .await
    .unwrap();
    apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::BleGaiaTimeout { enabled: true },
    )
    .await
    .unwrap();
    apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::PushStaleHidReport {
            cmd: None,
            count: Some(3),
        },
    )
    .await
    .unwrap();
    apply_mock_fault(&state, DevInjectMockFaultRequest::NegotiatedMtu { mtu: 23 })
        .await
        .unwrap();

    // 越界参数拦截校验（18 段上限下 index=18 越界）。
    let bad_band = apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::PeqBandWriteFail { band: 18 },
    )
    .await
    .unwrap_err();
    assert_eq!(bad_band.code, ErrorCode::InvalidArgs);
    let bad_mtu = apply_mock_fault(&state, DevInjectMockFaultRequest::NegotiatedMtu { mtu: 0 })
        .await
        .unwrap_err();
    assert_eq!(bad_mtu.code, ErrorCode::InvalidArgs);
}

#[cfg(feature = "dev-debug")]
#[test]
fn dev_debug_synthetic_fot_generation_and_path_traversal_guard() {
    let dir = unique_temp_dir("dev-synthetic-fot");
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        dir.clone(),
        true,
        false,
    );

    let generated = state
        .dev_build_synthetic_fot(Some("agent-ota-test.fot"))
        .unwrap();
    assert_eq!(generated.size_bytes, mm3a_fot::FOT_SIZE);
    let written_bytes = std::fs::read(&generated.path).unwrap();
    let inspected = mm3a_fot::inspect_fot(&written_bytes).unwrap();
    assert!(inspected.integrity_ok);
    assert_eq!(inspected.fot_sha256, generated.sha256);

    // 严格拒绝任何路径穿越、绝对路径、隐藏文件与非 .fot 扩展名。
    for bad_name in [
        "",
        "   ",
        "../escape.fot",
        "..\\escape.fot",
        "/tmp/absolute.fot",
        "nested/dir.fot",
        "nested\\dir.fot",
        ".hidden.fot",
        "C:drive.fot",
        "not-a-fot.bin",
    ] {
        let err = state.dev_build_synthetic_fot(Some(bad_name)).unwrap_err();
        assert_eq!(
            err.code,
            ErrorCode::InvalidArgs,
            "非法文件名 `{bad_name}` 必须被拒绝"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(feature = "dev-debug")]
#[test]
fn dev_debug_trace_buffer_ring_overflow_filter_and_secret_redaction() {
    use crate::dev_debug::{DEV_TRACE_CAPACITY, DevTraceBuffer};

    let mut buf = DevTraceBuffer::default();
    for idx in 0..650_u64 {
        let kind = if idx % 2 == 0 { "command" } else { "event" };
        buf.record(
            kind,
            format!("op_{idx}"),
            true,
            Some(idx),
            Some(idx),
            None,
            serde_json::json!({
                "index": idx,
                "password": "plain-secret-password",
                "accessToken": "eyJhbGciOiJIUzI1NiJ9.secret",
                "nested": {
                    "code": "847291",
                    "safeField": "visible",
                }
            }),
        );
    }

    assert_eq!(buf.len(), DEV_TRACE_CAPACITY);
    let all = buf.recent(Some(DEV_TRACE_CAPACITY), None);
    assert_eq!(all.len(), DEV_TRACE_CAPACITY);
    assert_eq!(all.first().unwrap().seq, 151);
    assert_eq!(all.last().unwrap().seq, 650);

    // 验证递归脱敏：明文密码、Token、验证码绝不残留。
    let last_detail = &all.last().unwrap().detail;
    assert_eq!(last_detail["password"], "[REDACTED]");
    assert_eq!(last_detail["accessToken"], "[REDACTED]");
    assert_eq!(last_detail["nested"]["code"], "[REDACTED]");
    assert_eq!(last_detail["nested"]["safeField"], "visible");

    // 按 kind 过滤与 limit 截断。
    let only_events = buf.recent(Some(10), Some("event"));
    assert_eq!(only_events.len(), 10);
    assert!(only_events.iter().all(|e| e.kind == "event"));

    let cleared = buf.clear();
    assert_eq!(cleared, DEV_TRACE_CAPACITY);
    assert_eq!(buf.len(), 0);
}

#[cfg(feature = "dev-debug")]
#[tokio::test]
async fn dev_debug_diagnostics_dump_ota_phase_and_env_parsers() {
    use crate::dev_debug::{DevWindowStateDto, apply_mock_ota_phase, parse_mock_track};

    // 验证环境变量解析辅助函数。
    assert_eq!(parse_mock_track("stock125"), Some(FirmwareTrack::Stock125));
    assert_eq!(parse_mock_track("V2-Lite"), Some(FirmwareTrack::V2Lite));
    assert_eq!(parse_mock_track("v2_full"), Some(FirmwareTrack::V2Full));
    assert_eq!(parse_mock_track("V2DEBUG"), Some(FirmwareTrack::V2Debug));
    assert_eq!(parse_mock_track("unknown"), None);
    assert!(crate::parse_dev_bool_flag("1"));
    assert!(crate::parse_dev_bool_flag("TRUE"));
    assert!(!crate::parse_dev_bool_flag("0"));
    assert!(!crate::parse_dev_bool_flag(""));

    // 验证 tauri.dev.conf.json 合法且不包含禁止的弱 CSP 配置。
    let dev_conf_raw = include_str!("../tauri.dev.conf.json");
    let dev_conf: serde_json::Value = serde_json::from_str(dev_conf_raw).unwrap();
    let csp = dev_conf["app"]["security"]["csp"].as_str().unwrap();
    assert_ne!(csp, "");
    assert!(!csp.contains("unsafe-eval"));

    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        None,
        unique_temp_dir("dev-diag"),
        true,
        true,
    );

    // 初始无后端时诊断 dump 应报告 active_backend == "none"。
    let initial_dump = state.dev_dump_diagnostics_async(Vec::new()).await.unwrap();
    assert_eq!(initial_dump.active_backend, "none");
    assert_eq!(initial_dump.mock_track, None);
    assert!(initial_dump.mock_tx_counts.is_none());
    assert!(!initial_dump.is_ota_active);

    // 切入 V2Full 进程内 Mock 后，诊断 dump 反映真实控制器与 TX 帧计数且自动关闭原生扫描。
    state
        .dev_switch_mock_track_async(FirmwareTrack::V2Full)
        .await
        .unwrap();
    let windows = vec![DevWindowStateDto {
        label: "main".to_owned(),
        visible: true,
        focused: true,
        title: "MM3A Studio [DEV]".to_owned(),
    }];
    let active_dump = state
        .dev_dump_diagnostics_async(windows.clone())
        .await
        .unwrap();
    assert_eq!(active_dump.active_backend, "controller");
    assert_eq!(active_dump.mock_track, Some(FirmwareTrack::V2Full));
    assert!(!active_dump.enable_native_discovery);
    assert!(active_dump.controller_session_generation.is_some());
    assert_eq!(active_dump.windows, windows);
    assert!(active_dump.trace_count >= 1);
    assert!(active_dump.mock_tx_counts.unwrap().hid > 0);

    // 清空 trace 同时重置 Mock TX 计数基线。
    let cleared = state.dev_debug().clear_trace();
    assert!(cleared.cleared_traces >= 1);
    assert!(cleared.mock_tx_reset);
    let after_clear = state.dev_dump_diagnostics_async(Vec::new()).await.unwrap();
    assert_eq!(after_clear.trace_count, 0);
    assert_eq!(after_clear.mock_tx_counts.unwrap().hid, 0);

    // 模拟 OTA 保连阶段切换与非法阶段拦截。
    let hold_snap = apply_mock_ota_phase(&state, "post_commit_hold").unwrap();
    assert_eq!(hold_snap.ota.phase, "post_commit_hold");
    assert_eq!(
        hold_snap.ota.hold_remaining_ms,
        mm3a_protocol::constants::OTA_MIN_POST_COMMIT_HOLD_MS
    );
    assert!(state.is_ota_active());

    let bad_phase = apply_mock_ota_phase(&state, "not_a_real_phase").unwrap_err();
    assert_eq!(bad_phase.code, ErrorCode::InvalidArgs);
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn wave2_hardware_wiring_covers_d04_d05_d09_d10_and_d11() {
    use crate::dto::{SwitchActionPayload, SwitchPersistenceRequest};
    use crate::switch_policy::SwitchPersistenceMode;

    // 1. V2Debug USB+BLE 真实控制器端到端接线校验
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Debug,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        unique_temp_dir("wave2-wiring-debug"),
    );
    let _ = state.refresh_snapshot_async().await.unwrap();

    // 硬件原子音量步进与静音翻转（delta < 0 绝不误取消静音，toggle_mute 不覆写音量）
    let muted = state.toggle_mute_async().await.unwrap();
    assert!(muted.muted);
    let vol_before_down = muted.master_volume;
    let stepped_down = state.step_master_volume_async(-1, true).await.unwrap();
    assert_eq!(
        stepped_down.master_volume,
        vol_before_down.saturating_sub(1)
    );
    assert!(
        stepped_down.muted,
        "delta < 0 必须保持静音态，严禁误取消静音"
    );
    let stepped_up = state.step_master_volume_async(2, true).await.unwrap();
    assert!(
        !stepped_up.muted,
        "delta > 0 && unmute_on_up=true 自动取消静音"
    );

    // OffTimer 走独立 HID 0x2E 纯 RAM 路径，不触发无谓 auto_sleep NVRAM 写盘
    let off_set = state
        .set_switch_with_persistence_async(&SwitchPersistenceRequest {
            action: SwitchActionPayload::OffTimer {
                enabled: true,
                minutes: 25,
            },
            persistence: Some(SwitchPersistenceMode::Temporary),
        })
        .await
        .unwrap();
    assert!(off_set.sleep.off_timer_enabled);
    assert_eq!(off_set.sleep.off_timer_minutes, 25);

    // 临时写入 LrReverse / BtGameMode 透传 persist=0
    let _ = state
        .set_switch_with_persistence_async(&SwitchPersistenceRequest {
            action: SwitchActionPayload::LrReverse { reversed: true },
            persistence: Some(SwitchPersistenceMode::Temporary),
        })
        .await
        .unwrap();
    let _ = state
        .set_switch_with_persistence_async(&SwitchPersistenceRequest {
            action: SwitchActionPayload::BtGameMode { enabled: true },
            persistence: Some(SwitchPersistenceMode::Temporary),
        })
        .await
        .unwrap();
    assert!(state.snapshot().unwrap().lr_reverse);
    assert!(state.snapshot().unwrap().bt_game_mode);

    // read_debug_ram_snapshot 直接消费 HID 0x3E 实读 V2CfgRam + RingLog（非本地假构造）
    let ram = state.read_debug_ram_snapshot_async().await.unwrap();
    assert!(ram.ring_log_head.is_some());
    assert!(ram.ring_log_hex.is_some());
    assert_eq!(ram.ring_log_events.as_ref().map(Vec::len), Some(5));
    let regions = ram
        .regions_raw_hex
        .as_ref()
        .expect("必须包含真实 HID 0x3E 各区 raw_hex");
    assert_eq!(
        regions.get("v2_cfg_ram").map(String::as_str),
        Some(ram.nvram_page0_hex.as_str()),
        "nvram_page0_hex 必须优先取自 HID 0x3E 实读 V2CfgRam 字节"
    );

    // 2. 纯 BLE V2Full 路径下 set_auto_sleep_async 必须真实写入 timeout_sec
    let ble_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ble_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(ble_mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let ble_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ble_ctrl),
        None,
        unique_temp_dir("wave2-wiring-ble"),
    );
    let _ = ble_state.refresh_snapshot_async().await.unwrap();
    let ble_sleep = ble_state
        .set_auto_sleep_async(SleepConfig {
            auto_sleep_enabled: true,
            timeout_sec: 720,
            off_timer_enabled: false,
            off_timer_minutes: 0,
        })
        .await
        .unwrap();
    assert_eq!(ble_sleep.sleep.timeout_sec, 720);
    let ble_refreshed = ble_state.refresh_snapshot_async().await.unwrap();
    assert_eq!(ble_refreshed.sleep.timeout_sec, 720);

    // 3. V2Lite 下对 LrReverse 请求 Temporary 必须 Fail-Closed 拒收
    let lite_state = StudioState::with_track(FirmwareTrack::V2Lite);
    let lite_err = lite_state
        .set_switch_with_persistence_async(&SwitchPersistenceRequest {
            action: SwitchActionPayload::LrReverse { reversed: true },
            persistence: Some(SwitchPersistenceMode::Temporary),
        })
        .await
        .unwrap_err();
    assert_eq!(lite_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&lite_err),
        Some("switch_persistence_persistent_only")
    );
}

#[tokio::test]
async fn w10_audit_fixes_fail_closed_boundaries_and_structured_errors() {
    use crate::dto::{SwitchActionPayload, SwitchPersistenceRequest};
    use crate::switch_policy::SwitchPersistenceMode;
    use mm3a_core::{RamSnapshotEntry, RamSnapshotRegion};

    // 1. 纯 BLE v2-debug 调用 read_debug_ram_snapshot_async 必须 Fail-Closed 拒收
    let dbg_ble_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Debug,
    ));
    let dbg_ble_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(dbg_ble_mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let dbg_ble_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(dbg_ble_ctrl),
        None,
        unique_temp_dir("w10-pure-ble-debug"),
    );
    let ble_snap = dbg_ble_state.refresh_snapshot_async().await.unwrap();
    assert_eq!(ble_snap.transport_mode, "ble_gaia");
    // 纯 BLE 下 can_control_off_timer 必须为 false
    assert!(!ble_snap.can_control_off_timer);

    let dbg_err = dbg_ble_state
        .read_debug_ram_snapshot_async()
        .await
        .unwrap_err();
    assert_eq!(dbg_err.code, ErrorCode::UnsupportedCapability);
    assert_eq!(error_reason(&dbg_err), Some("hid_debug_requires_usb"));

    // 纯 BLE v2-debug 下 LrReverse Temporary 必须 Fail-Closed 拒收
    let lr_err = dbg_ble_state
        .set_switch_with_persistence_async(&SwitchPersistenceRequest {
            action: SwitchActionPayload::LrReverse { reversed: true },
            persistence: Some(SwitchPersistenceMode::Temporary),
        })
        .await
        .unwrap_err();
    assert_eq!(lr_err.code, ErrorCode::UnsupportedCapability);
    assert_eq!(
        error_reason(&lr_err),
        Some("lr_reverse_temporary_requires_usb")
    );

    // 2. build_debug_ram_dto 当 ram_entries.is_some() 但缺 V2CfgRam 或 raw_hex < 16 B 时必须返回 ProtocolError
    let preview_state = StudioState::with_track(FirmwareTrack::V2Debug);
    let snap = preview_state.snapshot().unwrap();
    let missing_v2cfg_err = preview_state
        .build_debug_ram_dto(&snap, Some(&[]))
        .unwrap_err();
    assert_eq!(missing_v2cfg_err.code, ErrorCode::ProtocolError);

    let truncated_entry = RamSnapshotEntry {
        region: RamSnapshotRegion::V2CfgRam,
        base_addr: 0x0002_BBE0,
        size_bytes: 16,
        summary: serde_json::json!({}),
        raw_hex: Some("56320100".to_owned()),
    };
    let truncated_err = preview_state
        .build_debug_ram_dto(&snap, Some(&[truncated_entry]))
        .unwrap_err();
    assert_eq!(truncated_err.code, ErrorCode::ProtocolError);

    // 3. CoreError Guard v2 ATT 0x08 与 ACM I2C NACK 映射为结构化 CommandError
    let guard_cmd_err: CommandError = CoreError::ble_guard_non_bt_rejected("F31_OP_0C").into();
    assert_eq!(guard_cmd_err.code, ErrorCode::TransportIo);
    assert_eq!(
        error_reason(&guard_cmd_err),
        Some("ble_guard_non_bt_rejected")
    );

    let nack_cmd_err: CommandError = CoreError::acm_i2c_nack(0x58, 0x00, 0x07).into();
    assert_eq!(nack_cmd_err.code, ErrorCode::TransportIo);
    assert_eq!(error_reason(&nack_cmd_err), Some("acm8625s_i2c_nack"));

    // 4. Daemon RPC 响应字段缺失或类型不符必须 Fail-Closed 返回 daemon_rpc_protocol_error
    let empty_obj = serde_json::json!({});
    let bad_u8 =
        require_daemon_rpc_u8(&empty_obj, "device.apply_volume_command", "volume").unwrap_err();
    assert_eq!(bad_u8.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&bad_u8), Some("daemon_rpc_protocol_error"));

    let bad_bool = require_daemon_rpc_bool(
        &serde_json::json!({ "muted": "yes" }),
        "device.apply_volume_command",
        "muted",
    )
    .unwrap_err();
    assert_eq!(bad_bool.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&bad_bool), Some("daemon_rpc_protocol_error"));

    let bad_u16 =
        require_daemon_rpc_u16(&empty_obj, "device.set_bt_game_mode", "latencyMs").unwrap_err();
    assert_eq!(bad_u16.code, ErrorCode::ProtocolError);
    assert_eq!(error_reason(&bad_u16), Some("daemon_rpc_protocol_error"));
}

#[test]
fn notification_gate_enforces_prefs_and_natural_day_dedupe() {
    let runtime = NotificationRuntimeState::default();
    let t0 = Instant::now();
    let default_prefs = NotificationPreferences::default();

    let greeting_req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::CareGreetings,
        title: "深夜伴听".to_owned(),
        body: "凌晨时段注意保护听力".to_owned(),
        dedupe_key: Some("2026-12-30:late-night".to_owned()),
        cooldown_ms: None,
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &default_prefs,
            &runtime,
            &greeting_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Ok(())
    );

    // 同日自然日去重命中时必须拦截，防止重开或刷新重复推送。
    let shown_today = NotificationPreferences {
        last_greeting_notice_key: Some("2026-12-30:late-night".to_owned()),
        ..NotificationPreferences::default()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &shown_today,
            &runtime,
            &greeting_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Err(NotificationSkipReasonDto::AlreadyShownToday)
    );

    // 跨自然日新键应重新放行。
    let next_day_req = SendSystemNotificationRequest {
        dedupe_key: Some("2026-12-31:late-night".to_owned()),
        ..greeting_req.clone()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &shown_today,
            &runtime,
            &next_day_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Ok(())
    );

    // 总开关关闭或分类关闭时拦截普通通知。
    let disabled_prefs = NotificationPreferences {
        enabled: false,
        ..NotificationPreferences::default()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &disabled_prefs,
            &runtime,
            &greeting_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Err(NotificationSkipReasonDto::DisabledByUser)
    );

    let category_off = NotificationPreferences {
        categories: NotificationCategoryPreferences {
            care_greetings: false,
            ..NotificationCategoryPreferences::default()
        },
        ..NotificationPreferences::default()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &category_off,
            &runtime,
            &greeting_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Err(NotificationSkipReasonDto::CategoryDisabled)
    );

    // 首次最小化到托盘提示终身仅一次。
    let tray_req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::TrayHints,
        title: "已最小化到托盘".to_owned(),
        body: "应用在托盘后台运行".to_owned(),
        dedupe_key: Some(TRAY_MINIMIZE_HINT_DEDUPE_KEY.to_owned()),
        cooldown_ms: None,
    };
    let tray_shown = NotificationPreferences {
        tray_minimize_hint_shown: true,
        ..NotificationPreferences::default()
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &tray_shown,
            &runtime,
            &tray_req,
            NotificationPermissionDto::Granted,
            t0,
        ),
        Err(NotificationSkipReasonDto::AlreadyShownToday)
    );
}

#[test]
fn notification_gate_enforces_cooldown_and_permissions() {
    let runtime = NotificationRuntimeState::default();
    let t0 = Instant::now();
    let default_prefs = NotificationPreferences::default();
    let disabled_prefs = NotificationPreferences {
        enabled: false,
        ..NotificationPreferences::default()
    };

    // 设备连断 10 秒冷却账本拦截与过期放行。
    let conn_req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::DeviceEvents,
        title: "MM3A 已连接".to_owned(),
        body: "已连接".to_owned(),
        dedupe_key: Some("device-connection-edge".to_owned()),
        cooldown_ms: Some(DEVICE_CONNECTION_COOLDOWN_MS),
    };
    runtime.record_cooldown("device-connection-edge", t0);
    assert_eq!(
        evaluate_dispatch_gate(
            &default_prefs,
            &runtime,
            &conn_req,
            NotificationPermissionDto::Granted,
            t0 + Duration::from_secs(5),
        ),
        Err(NotificationSkipReasonDto::CooldownSuppressed)
    );
    assert_eq!(
        evaluate_dispatch_gate(
            &default_prefs,
            &runtime,
            &conn_req,
            NotificationPermissionDto::Granted,
            t0 + Duration::from_secs(11),
        ),
        Ok(())
    );

    // 权限拒绝与不支持平台必须显式返回对应跳过原因，严禁静默伪装发送成功。
    let test_req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::Test,
        title: "Test".to_owned(),
        body: "Body".to_owned(),
        dedupe_key: None,
        cooldown_ms: None,
    };
    assert_eq!(
        evaluate_dispatch_gate(
            &disabled_prefs,
            &runtime,
            &test_req,
            NotificationPermissionDto::Denied,
            t0,
        ),
        Err(NotificationSkipReasonDto::PermissionDenied)
    );
    assert_eq!(
        evaluate_dispatch_gate(
            &disabled_prefs,
            &runtime,
            &test_req,
            NotificationPermissionDto::Unsupported,
            t0,
        ),
        Err(NotificationSkipReasonDto::Unsupported)
    );
}

#[test]
fn notification_runtime_tracks_connection_and_ota_edges_and_persists_once() {
    let runtime = NotificationRuntimeState::default();
    // 首次快照仅建立基线，不触发启动连断风暴。
    assert_eq!(runtime.observe_connection_edge(false), None);
    assert_eq!(runtime.observe_connection_edge(false), None);
    assert_eq!(runtime.observe_connection_edge(true), Some(true));
    assert_eq!(runtime.observe_connection_edge(true), None);
    assert_eq!(runtime.observe_connection_edge(false), Some(false));

    assert_eq!(
        runtime.observe_ota_phase_edge("idle").as_deref(),
        Some("idle")
    );
    assert_eq!(runtime.observe_ota_phase_edge("idle"), None);
    assert_eq!(
        runtime.observe_ota_phase_edge("completed").as_deref(),
        Some("completed")
    );
    assert_eq!(runtime.observe_ota_phase_edge("completed"), None);

    // 持久化幂等校验：首次落盘递增 revision，重复调用不写盘。
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let first_tray = state.mark_tray_minimize_hint_shown().unwrap();
    assert!(first_tray.is_some());
    assert!(state.notification_preferences().tray_minimize_hint_shown);
    let second_tray = state.mark_tray_minimize_hint_shown().unwrap();
    assert!(second_tray.is_none());

    let first_greeting = state
        .record_greeting_notice_key("2026-12-30:late-night")
        .unwrap();
    assert!(first_greeting.is_some());
    assert_eq!(
        state
            .notification_preferences()
            .last_greeting_notice_key
            .as_deref(),
        Some("2026-12-30:late-night")
    );
    let second_greeting = state
        .record_greeting_notice_key("2026-12-30:late-night")
        .unwrap();
    assert!(second_greeting.is_none());
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn ai_runtime_config_persistence_redaction_and_offline_contract() {
    use mm3a_ai::{
        AI_CONFIG_SCHEMA_VERSION, AiAcousticContext, AiDiagnosticRequest, AiFeatureBindings,
        AiMascotInteractionKind, AiMascotRequest, AiPeqRequest, AiProviderKind, AiReplySource,
        DEFAULT_AI_TIMEOUT_MS, REDACTED_API_KEY, UpsertAiProfileRequest,
    };

    use mm3a_storage::{StorageEngine, StoragePaths};

    use crate::ai::{AI_PROVIDERS_KV_KEY, AI_SECRETS_FILE_NAME, AiRuntimeState};
    use crate::dto::SaveAiConfigRequest;

    let tmp_dir = std::env::temp_dir().join(format!(
        "mm3a-studio-ai-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let paths = StoragePaths::under_root(&tmp_dir);
    let secrets_path = paths.config_dir.join(AI_SECRETS_FILE_NAME);
    let storage = Arc::new(StorageEngine::open(paths.clone()).expect("open storage engine"));

    let upsert_req = UpsertAiProfileRequest {
        id: Some("openai-main".to_owned()),
        name: "OpenAI Main".to_owned(),
        provider_kind: AiProviderKind::OpenAiResponses,
        base_url: "https://api.openai.com/v1".to_owned(),
        model: "gpt-5-mini".to_owned(),
        available_models: vec!["gpt-5-mini".to_owned(), "gpt-4.1-mini".to_owned()],
        timeout_ms: 12_000,
        api_key: Some("sk-studio-secret-abcd".to_owned()),
        clear_api_key: false,
        set_active: true,
    };
    let req_debug = format!("{upsert_req:?}");
    assert!(req_debug.contains(REDACTED_API_KEY));
    assert!(!req_debug.contains("sk-studio-secret"));

    let runtime = AiRuntimeState::new(Arc::clone(&storage), Some(secrets_path.clone()));
    let saved = runtime
        .upsert_profile(upsert_req)
        .expect("upsert ai profile");
    assert_eq!(saved.schema_version, AI_CONFIG_SCHEMA_VERSION);
    assert!(saved.enabled);
    assert_eq!(saved.active_profile_id.as_deref(), Some("openai-main"));
    assert_eq!(saved.active_provider_kind, AiProviderKind::OpenAiResponses);
    assert_eq!(saved.active_model, "gpt-5-mini");
    assert_eq!(saved.profiles.len(), 1);
    assert!(saved.profiles[0].has_api_key);
    assert_eq!(saved.profiles[0].api_key_mask.as_deref(), Some("****abcd"));
    assert_eq!(saved.provider_presets.len(), 9);

    let serialized_status = serde_json::to_string(&saved).expect("serialize AiStatusDto");
    assert!(!serialized_status.contains("sk-studio-secret"));

    // 物理隔离校验：L2 SQLite 仅含非敏感元数据、绝不含明文 API Key，整库导出同样零密钥泄露
    let kv_entry = storage
        .get_kv(AI_PROVIDERS_KV_KEY)
        .expect("read L2 ai.providers_config")
        .expect("L2 ai.providers_config must exist");
    let kv_json = serde_json::to_string(&kv_entry.value).expect("serialize kv");
    assert!(!kv_json.contains("sk-studio-secret"));
    assert!(!kv_json.contains("apiKey"));

    let bundle_json = storage
        .export_bundle_json("0.1.0", "2026-12-30T00:00:00Z", None)
        .expect("export redacted bundle");
    assert!(!bundle_json.contains("sk-studio-secret"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&secrets_path)
            .expect("stat ai-secrets.json")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "ai-secrets.json 权限必须锁定为 0600");
    }

    // 重启后重新从 L2 SQLite + L4 ai-secrets.json 组装加载：配置与掩码完整恢复
    let storage_reloaded = Arc::new(StorageEngine::open(paths).expect("reopen storage engine"));
    let reloaded = AiRuntimeState::new(storage_reloaded, Some(secrets_path));
    let reloaded_status = reloaded.status();
    assert_eq!(reloaded_status.profiles.len(), 1);
    assert!(reloaded_status.profiles[0].has_api_key);
    assert_eq!(
        reloaded_status.profiles[0].api_key_mask.as_deref(),
        Some("****abcd")
    );

    // 同一配置下秒切模型 + 复制 + JSON 脱敏导出与去重导入
    let switched = reloaded
        .activate_profile(Some("openai-main"), Some("gpt-4.1-mini"))
        .expect("switch model inline");
    assert_eq!(switched.active_model, "gpt-4.1-mini");

    let duplicated = reloaded
        .duplicate_profile("openai-main")
        .expect("duplicate profile");
    assert_eq!(duplicated.profiles.len(), 2);

    let exported = reloaded.export_profiles_json().expect("export json");
    assert!(!exported.contains("sk-studio-secret"));
    assert!(!exported.contains("abcd"));

    let reimport = reloaded
        .import_profiles_json(&exported)
        .expect("reimport dedup");
    assert_eq!(reimport.imported_count, 0);
    assert_eq!(reimport.skipped_count, 2);

    // 清除密钥 + 切回离线规则引擎
    let cleared = reloaded
        .upsert_profile(UpsertAiProfileRequest {
            id: Some("openai-main".to_owned()),
            name: "OpenAI Main".to_owned(),
            provider_kind: AiProviderKind::OpenAiResponses,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4.1-mini".to_owned(),
            available_models: vec!["gpt-4.1-mini".to_owned()],
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            api_key: None,
            clear_api_key: true,
            set_active: false,
        })
        .expect("clear api key");
    assert!(!cleared.profiles[0].has_api_key);
    assert_eq!(cleared.profiles[0].api_key_mask, None);

    let offline_status = reloaded
        .save_config(SaveAiConfigRequest {
            enabled: false,
            active_profile_id: None,
            feature_bindings: AiFeatureBindings::default(),
            enable_mascot_chat: true,
            enable_peq_assistant: true,
            enable_diagnostics: true,
        })
        .expect("switch offline via save_config");
    assert!(!offline_status.enabled);
    assert_eq!(
        offline_status.active_provider_kind,
        AiProviderKind::OfflineRule
    );

    // 离线模式下 4 项 AI 契约均 100% 确定性可用且经安全防火墙钳位
    let (conn, _) = reloaded.test_connection(None).await.expect("offline test");
    assert!(conn.ok);

    let mascot = reloaded
        .mascot_interact(&AiMascotRequest {
            interaction: AiMascotInteractionKind::Pat,
            user_message: None,
            recent_lines: Vec::new(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("offline mascot");
    assert_eq!(mascot.source, AiReplySource::LocalRuleFallback);
    assert!(!mascot.text.contains('!'));
    assert!(!mascot.text.contains('！'));

    let peq = reloaded
        .suggest_peq(&AiPeqRequest {
            prompt: "低频收敛、人声更靠前、柔和耐听".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("offline peq");
    assert_eq!(peq.bands.len(), 8);
    assert!(peq.recommended_pre_gain_db <= 0.0);

    let diag = reloaded
        .diagnose_issue(&AiDiagnosticRequest {
            symptom: "蓝牙没有声音".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("offline diag");
    assert_ne!(diag.steps.len(), 0);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn controller_ble_ota_failure_transitions_snapshot_to_failed_and_unlocks_exit_guard() {
    use crate::dto::{OtaTargetProfile, StartBleOtaRequest};

    let tmp_dir = unique_temp_dir("controller-ota-fail-unlock");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    // 纯 BLE 在线但处于非蓝牙输入模式（默认 Usb）→ 触发 NotInBluetoothMode，验证 reason 与 failed 终态
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::Stock125,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(mock.clone()),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        tmp_dir.join("out"),
    );

    let err = state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Lite,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::OtaPreflightFailed);
    assert_eq!(error_reason(&err), Some("not_in_bluetooth_mode"));
    assert_eq!(state.ota_status().phase, "failed");
    assert!(
        !state.is_ota_active(),
        "OTA 失败后必须立即解除 is_ota_active 保护，绝不永久阻塞退出或锁死控件"
    );

    // 校验 run_ota_preflight 文案不含底层内部术语外泄
    let preflight = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    for item in &preflight.checks {
        assert!(
            !item.detail.contains("BLE FF15"),
            "泄露内部术语：{}",
            item.detail
        );
        assert!(
            !item.detail.contains("GAIA F0 CORE"),
            "泄露内部术语：{}",
            item.detail
        );
        assert!(
            !item.detail.contains("Fail-Closed"),
            "泄露内部术语：{}",
            item.detail
        );
        assert!(
            !item.detail.contains("0xC6A3A868"),
            "泄露内部术语：{}",
            item.detail
        );
    }

    // 同时插着 USB HID 时直接触发 UsbCableStillConnected → 映射为精准 reason="usb_still_connected"
    let usb_ble_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let usb_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(usb_ble_ctrl),
        None,
        tmp_dir.join("out-usb"),
    );
    let usb_err = usb_state
        .start_ble_ff15_ota(&StartBleOtaRequest {
            fot_path: fot_path.display().to_string(),
            target_profile: OtaTargetProfile::V2Lite,
            safety_checklist: vec![true; 5],
        })
        .await
        .unwrap_err();
    assert_eq!(usb_err.code, ErrorCode::OtaPreflightFailed);
    assert_eq!(error_reason(&usb_err), Some("usb_still_connected"));
    assert_eq!(usb_state.ota_status().phase, "failed");
    assert!(!usb_state.is_ota_active());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn absolute_and_relative_volume_respect_persist_and_unmute_on_up() {
    // 1. 真实控制器接线校验：绝对音量 persist=false 零落盘，persist=true 写 NVRAM 开机默认音量且保持静音态
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        unique_temp_dir("vol-abs-rel-ctrl"),
    );
    let _ = state.refresh_snapshot_async().await.unwrap();

    let temp_vol = state.set_master_volume_async(9, false).await.unwrap();
    assert_eq!(temp_vol.master_volume, 9);
    assert!(!temp_vol.muted);
    assert_eq!(mock.nvram_master_vol(), None);

    let persisted_vol = state.set_master_volume_async(7, true).await.unwrap();
    assert_eq!(persisted_vol.master_volume, 7);
    assert_eq!(mock.nvram_master_vol(), Some(7));

    // 静音状态下执行持久保存绝对音量，保持静音态不被意外解除，仅持久化挡位
    let muted = state.toggle_mute_async().await.unwrap();
    assert!(muted.muted);
    let persisted_while_muted = state.set_master_volume_async(10, true).await.unwrap();
    assert_eq!(persisted_while_muted.master_volume, 10);
    assert!(persisted_while_muted.muted);
    assert_eq!(mock.nvram_master_vol(), Some(10));

    // 相对步进 unmute_on_up=false 时，静音态调大音量仅递增挡位并保持静音
    let step_up_keep_mute = state.step_master_volume_async(2, false).await.unwrap();
    assert_eq!(step_up_keep_mute.master_volume, 12);
    assert!(step_up_keep_mute.muted);
    // 相对步进纯临时，不覆盖已保存的开机默认音量
    assert_eq!(mock.nvram_master_vol(), Some(10));

    // 相对步进 unmute_on_up=true 时，静音态调大音量自动解除静音
    let step_up_unmute = state.step_master_volume_async(1, true).await.unwrap();
    assert_eq!(step_up_unmute.master_volume, 13);
    assert!(!step_up_unmute.muted);

    // 2. 预览模式镜像同样语义
    let preview = StudioState::with_track(FirmwareTrack::V2Full);
    let _ = preview.set_master_volume_async(8, false).await.unwrap();
    let preview_muted = preview.toggle_mute_async().await.unwrap();
    assert!(preview_muted.muted);
    let preview_keep_mute = preview.step_master_volume_async(2, false).await.unwrap();
    assert_eq!(preview_keep_mute.master_volume, 10);
    assert!(preview_keep_mute.muted);
    let preview_unmute = preview.step_master_volume_async(1, true).await.unwrap();
    assert_eq!(preview_unmute.master_volume, 11);
    assert!(!preview_unmute.muted);
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn community_comments_e2e_list_auth_guard_and_post_increments_count() {
    use crate::dto::{CommunityAuthMode, CommunityLoginRequest};
    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const TINY_PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x01];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let posted_bodies = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let posted_bodies_server = Arc::clone(&posted_bodies);

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let posted_ref = Arc::clone(&posted_bodies_server);
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut chunk = [0u8; 4096];
                let mut header_end: Option<usize> = None;
                let mut content_len: usize = 0;
                while let Ok(n) = stream.read(&mut chunk).await {
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&chunk[..n]);
                    if header_end.is_none()
                        && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        header_end = Some(pos + 4);
                        let headers = String::from_utf8_lossy(&raw[..pos]);
                        for line in headers.lines() {
                            if let Some((k, v)) = line.split_once(':')
                                && k.trim().eq_ignore_ascii_case("content-length")
                            {
                                content_len = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                    if let Some(end) = header_end
                        && raw.len() >= end + content_len
                    {
                        break;
                    }
                }
                let req_text = String::from_utf8_lossy(&raw);
                let first_line = req_text.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let target = parts.next().unwrap_or("");
                let body_str = header_end
                    .and_then(|end| raw.get(end..))
                    .map_or_default(|b| String::from_utf8_lossy(b).into_owned());

                let (status, reason, content_type, body): (u16, &str, &str, Vec<u8>) = match (
                    method, target,
                ) {
                    ("POST", "/api/v2/account/login") => (
                        200,
                        "OK",
                        "application/json",
                        br#"{
                                "code": 0,
                                "data": {
                                    "token": "tok_cmt",
                                    "refreshToken": "ref_cmt",
                                    "accessTokenExpiresIn": 3600,
                                    "username": "comment_tester",
                                    "nickname": "AcousticReviewer",
                                    "userUuid": "u-cmt-1",
                                    "email": "reviewer@example.invalid",
                                    "profilepic": "profilepic/reviewer.png"
                                }
                            }"#
                        .to_vec(),
                    ),
                    ("GET", "/profilepic/reviewer.png" | "/profilepic/author_a.png") => {
                        (200, "OK", "image/png", TINY_PNG.to_vec())
                    }
                    ("GET", "/profilepic/evil.svg") => (
                        200,
                        "OK",
                        "image/svg+xml",
                        b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(),
                    ),
                    ("GET", t) if t.starts_with("/api/v2/peq-configs/all") => (
                        200,
                        "OK",
                        "application/json",
                        format!(
                            r#"{{
                                    "code": 0,
                                    "data": {{
                                        "list": [{{
                                            "uuid": "preset-cmt-1",
                                            "title": "Nearfield Desk",
                                            "desc": "Balanced nearfield",
                                            "file": "peq-config-file/cmt.txt",
                                            "username": "author_a",
                                            "profilepic": "profilepic/author_a.png",
                                            "comment_count": "4",
                                            "productUuid": "{MM3A_PRODUCT_UUID}"
                                        }}],
                                        "total": 1
                                    }}
                                }}"#
                        )
                        .into_bytes(),
                    ),
                    ("GET", "/peq-config-file/cmt.txt") => (
                        200,
                        "OK",
                        "text/plain",
                        br#"[{"id":"0","frequency":"155","gain":"-2.5","q":"2.0","filter":"0"}]"#
                            .to_vec(),
                    ),
                    ("GET", "/api/v2/peq-config-comments/all?peqConfigUuid=preset-cmt-1") => (
                        200,
                        "OK",
                        "application/json",
                        r#"{
                                "code": 0,
                                "data": [
                                    {
                                        "uuid": "cmt-101",
                                        "peqConfigUuid": "preset-cmt-1",
                                        "nickname": "NearfieldPro",
                                        "profilepic": "profilepic/author_a.png",
                                        "comment": "155 Hz 收敛之后桌面结像非常干净",
                                        "score": 5,
                                        "createTime": "2026-03-01T10:00:00Z"
                                    },
                                    {
                                        "id": "cmt-102",
                                        "authorName": "NightListener",
                                        "avatarUrl": "profilepic/evil.svg",
                                        "content": "小音量听人声也很舒服",
                                        "createdAtMs": 1772362800000
                                    }
                                ]
                            }"#
                        .as_bytes()
                        .to_vec(),
                    ),
                    ("POST", "/api/v2/peq-config-comments") => {
                        posted_ref.lock().unwrap().push(body_str);
                        (
                            200,
                            "OK",
                            "application/json",
                            r#"{
                                    "code": 0,
                                    "data": {
                                        "id": "cmt-103",
                                        "peqConfigId": "preset-cmt-1",
                                        "authorName": "AcousticReviewer",
                                        "content": "近场人声分离度很棒",
                                        "createdAtMs": 1772366400000
                                    }
                                }"#
                            .as_bytes()
                            .to_vec(),
                        )
                    }
                    _ => (404, "Not Found", "application/json", b"{}".to_vec()),
                };

                let header = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    let state = StudioState::with_community_api_base(
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        format!("http://{addr}"),
    );

    // 1. 匿名拉取评论列表：校验分页信封解析、安全头像转码与 SVG 降级
    let comments = state
        .list_community_comments("preset-cmt-1")
        .await
        .expect("匿名拉取评论应成功");
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[0].id, "cmt-101");
    assert_eq!(comments[0].author, "NearfieldPro");
    assert_eq!(
        comments[0].avatar_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgoAAQ==")
    );
    assert_eq!(comments[0].created_at_ms, 1_772_359_200_000);
    assert_eq!(comments[1].id, "cmt-102");
    assert_eq!(comments[1].avatar_url, None, "SVG 头像必须安全降级为 None");

    // 2. 空预设 ID 拒收
    let empty_id_err = state
        .list_community_comments("  ")
        .await
        .expect_err("空 ID 必须被拒绝");
    assert_eq!(empty_id_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        error_reason(&empty_id_err),
        Some("community_preset_not_found")
    );

    // 3. 未登录发表评论必须被拒绝
    let unauth_err = state
        .post_community_comment("preset-cmt-1", "未登录尝试留言")
        .await
        .expect_err("未登录发评必须拒绝");
    assert_eq!(unauth_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&unauth_err), Some("community_auth_required"));

    // 4. 登录并拉取预设列表初始化缓存（comment_count = 4）
    let _ = state
        .login_community(CommunityLoginRequest {
            region: CommunityRegionDto::Cn,
            auth_mode: CommunityAuthMode::Password,
            account: "reviewer@example.invalid".to_owned(),
            secret: "DemoPass123".to_owned(),
        })
        .await
        .expect("登录应成功");

    let page = state
        .list_community_presets(None, None, None, None, None, None)
        .await
        .expect("拉取预设列表应成功");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].comments_count, 4);
    assert_eq!(state.cached_preset_comments_count("preset-cmt-1"), Some(4));

    // 5. 空白与超长（>500 字符）评论必须被拒绝
    let blank_err = state
        .post_community_comment("preset-cmt-1", "   \n\t ")
        .await
        .expect_err("纯空白评论必须拒绝");
    assert_eq!(blank_err.code, ErrorCode::InvalidArgs);

    let too_long = "声".repeat(501);
    let long_err = state
        .post_community_comment("preset-cmt-1", &too_long)
        .await
        .expect_err("超过 500 字符评论必须拒绝");
    assert_eq!(long_err.code, ErrorCode::InvalidArgs);

    // 6. 合法评论发送成功并同步递增本地缓存 comments_count（4 -> 5）
    let created = state
        .post_community_comment("preset-cmt-1", "  近场人声分离度很棒  ")
        .await
        .expect("登录后发评应成功");
    assert_eq!(created.id, "cmt-103");
    assert_eq!(created.peq_config_id, "preset-cmt-1");
    assert_eq!(created.author, "AcousticReviewer");
    assert_eq!(created.content, "近场人声分离度很棒");
    assert_eq!(
        created.avatar_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgoAAQ==")
    );
    assert_eq!(state.cached_preset_comments_count("preset-cmt-1"), Some(5));

    let sent_payload = posted_bodies.lock().unwrap().first().cloned().unwrap();
    assert!(sent_payload.contains("\"peqConfigUuid\":\"preset-cmt-1\""));
    assert!(sent_payload.contains("\"peqConfigComments\""));
    assert!(sent_payload.contains("近场人声分离度很棒"));
}

#[test]
fn storage_asset_data_url_decoder_and_l1_l2_l3_isolation_contract() {
    use mm3a_core::{GlassIntensity, GlassSurfaceMode, PreferenceStore, StudioPreferences};
    use mm3a_storage::{
        BlobPurpose, ImportMode, KvNamespace, StorageEngine, StoragePaths, now_unix_ms,
    };

    use crate::commands::decode_asset_data_url_bytes;
    use crate::liquid_glass::LiquidGlassApplyRequest;
    use crate::prefs_store::{FilePreferenceStore, MAX_PREFERENCES_JSON_BYTES};

    // 1. L1 preferences.json 保持轻薄（< 3 KB）且冷启直接还原 glass_mode / glass_intensity
    let tmp_dir = unique_temp_dir("storage-l1-l2-l3");
    let paths = StoragePaths::under_root(&tmp_dir);
    let pref_store = FilePreferenceStore::new(paths.preferences_path());
    let custom_prefs = StudioPreferences {
        glass_mode: GlassSurfaceMode::Frosted,
        glass_intensity: GlassIntensity::Vivid,
        ..StudioPreferences::default()
    };
    pref_store.save(&custom_prefs).expect("save L1 prefs");
    let raw_len = std::fs::metadata(paths.preferences_path())
        .expect("stat preferences.json")
        .len();
    assert!(
        raw_len <= u64::try_from(MAX_PREFERENCES_JSON_BYTES).unwrap(),
        "L1 preferences.json 必须严格保持 < 3 KB，实际 {raw_len} B"
    );

    let loaded = pref_store.load().expect("reload L1 prefs");
    assert_eq!(loaded.glass_mode, GlassSurfaceMode::Frosted);
    assert_eq!(loaded.glass_intensity, GlassIntensity::Vivid);

    let glass_req =
        LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(&loaded, "light");
    assert!(glass_req.enabled);
    assert_eq!(glass_req.mode, "frosted");
    assert_eq!(glass_req.intensity.as_deref(), Some("vivid"));

    // 2. L3 offline-builds 目录位于 cache_dir 下，绝不污染 config_dir
    assert!(paths.offline_builds_dir().starts_with(&paths.cache_dir));
    assert!(!paths.offline_builds_dir().starts_with(&paths.config_dir));

    // 3. Base64 Data URL 解码 + L3 blobs/ 落盘与脱敏备份往返
    let tiny_png_data_url = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let decoded_png = decode_asset_data_url_bytes(tiny_png_data_url).expect("decode png data url");
    assert_eq!(&decoded_png[..8], b"\x89PNG\r\n\x1a\n");

    let bad_url = decode_asset_data_url_bytes("data:image/png;utf8,not-base64");
    assert!(bad_url.is_err());

    let engine = StorageEngine::open(paths.clone()).expect("open storage");
    let meta = engine
        .put_blob(
            "assistant-avatar",
            BlobPurpose::AssistantAvatar,
            &decoded_png,
            now_unix_ms(),
        )
        .expect("put avatar blob");
    assert_eq!(meta.mime_type, "image/png");
    let roundtrip_url = engine
        .read_blob_data_url_by_purpose(BlobPurpose::AssistantAvatar)
        .expect("read avatar data url")
        .expect("avatar should exist");
    assert!(roundtrip_url.starts_with("data:image/png;base64,"));

    engine
        .set_kv(
            "console.volume_control_mode",
            KvNamespace::Console,
            &serde_json::json!("relative"),
            now_unix_ms(),
        )
        .expect("set kv");
    let exported = engine
        .export_bundle_json("0.1.0", "2026-12-30T12:00:00Z", None)
        .expect("export bundle");

    let target = StorageEngine::open_in_memory().expect("open target in-memory");
    let report = target
        .import_bundle_json(&exported, ImportMode::MergeKeepNewer)
        .expect("import bundle");
    assert_eq!(report.kv_entries_applied, 1);
    assert_eq!(
        target
            .get_kv("console.volume_control_mode")
            .unwrap()
            .unwrap()
            .value,
        serde_json::json!("relative")
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
#[allow(clippy::too_many_lines)]
fn ai_l4_os_keyring_priority_fallback_and_zero_canary_leak_across_all_disk_artifacts() {
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use mm3a_ai::{
        AiProviderKind, AiSecretStorageBackend, DEFAULT_AI_TIMEOUT_MS, UpsertAiProfileRequest,
    };
    use mm3a_community::{CommunityError, KeyringBackend};
    use mm3a_core::{PreferenceStore, StudioPreferences};
    use mm3a_storage::{StorageEngine, StoragePaths};

    use crate::ai::{
        AI_KEYRING_ACCOUNT_NAME, AI_KEYRING_SERVICE_NAME, AI_SECRETS_FILE_NAME, AiRuntimeState,
    };
    use crate::prefs_store::FilePreferenceStore;

    struct MockKeyringBackend {
        available: AtomicBool,
        fail_writes: AtomicBool,
        entries: Mutex<BTreeMap<(String, String), String>>,
    }

    impl MockKeyringBackend {
        fn new() -> Self {
            Self {
                available: AtomicBool::new(true),
                fail_writes: AtomicBool::new(false),
                entries: Mutex::new(BTreeMap::new()),
            }
        }

        fn entry_value(&self, service: &str, account: &str) -> Option<String> {
            self.entries
                .lock()
                .unwrap()
                .get(&(service.to_owned(), account.to_owned()))
                .cloned()
        }
    }

    impl KeyringBackend for MockKeyringBackend {
        fn name(&self) -> &'static str {
            "mock-os-keyring"
        }

        fn is_available(&self) -> bool {
            self.available.load(Ordering::SeqCst)
        }

        fn get_secret(
            &self,
            service: &str,
            account: &str,
        ) -> Result<Option<String>, CommunityError> {
            Ok(self.entry_value(service, account))
        }

        fn set_secret(
            &self,
            service: &str,
            account: &str,
            secret: &str,
        ) -> Result<(), CommunityError> {
            if self.fail_writes.load(Ordering::SeqCst) {
                return Err(CommunityError::CredentialStore {
                    operation: "mock_set",
                    message: "simulated keyring write denied".to_owned(),
                });
            }
            self.entries
                .lock()
                .unwrap()
                .insert((service.to_owned(), account.to_owned()), secret.to_owned());
            Ok(())
        }

        fn delete_secret(&self, service: &str, account: &str) -> Result<(), CommunityError> {
            self.entries
                .lock()
                .unwrap()
                .remove(&(service.to_owned(), account.to_owned()));
            Ok(())
        }
    }

    fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
        !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
    }

    const CANARY: &str = "sk-test-secret-canary-9876543210";
    let canary_bytes = CANARY.as_bytes();

    let tmp_dir = unique_temp_dir("ai-l4-canary-security");
    let paths = StoragePaths::under_root(&tmp_dir);
    let storage = Arc::new(StorageEngine::open(paths.clone()).expect("open on-disk mm3a.db"));
    let pref_store = FilePreferenceStore::new(paths.preferences_path());
    pref_store
        .save(&StudioPreferences::default())
        .expect("save preferences.json");

    let secrets_path = paths.config_dir.join(AI_SECRETS_FILE_NAME);
    let mock_keyring = Arc::new(MockKeyringBackend::new());
    let keyring_dyn: Arc<dyn KeyringBackend> = mock_keyring.clone();

    let runtime = AiRuntimeState::new_with_keyring(
        Arc::clone(&storage),
        Arc::clone(&keyring_dyn),
        Some(secrets_path.clone()),
    );
    let saved = runtime
        .upsert_profile(UpsertAiProfileRequest {
            id: None,
            name: "Canary Cloud".to_owned(),
            provider_kind: AiProviderKind::OpenAiResponses,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-5-mini".to_owned(),
            available_models: vec!["gpt-5-mini".to_owned()],
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            api_key: Some(CANARY.to_owned()),
            clear_api_key: false,
            set_active: true,
        })
        .expect("save canary profile into OS keyring");

    // 1. OS Keyring 优先写入，且未在磁盘生成 ai-secrets.json
    assert_eq!(
        saved.secret_storage_backend,
        AiSecretStorageBackend::OsKeyring
    );
    assert!(
        !secrets_path.exists(),
        "系统钥匙串写入成功时不应在磁盘生成回退明文文件"
    );
    let keyring_raw = mock_keyring
        .entry_value(AI_KEYRING_SERVICE_NAME, AI_KEYRING_ACCOUNT_NAME)
        .expect("secret should be persisted in keyring");
    assert!(keyring_raw.contains(CANARY));

    // 2. 二进制落盘防泄漏硬断言：mm3a.db（含 WAL/SHM）、preferences.json、导出包与 IPC 状态 0 字节命中金丝雀
    let assert_zero_canary_on_disk = |status_dto: &AiStatusDto| {
        let db_raw = std::fs::read(paths.db_path()).expect("read raw mm3a.db bytes");
        assert!(
            !contains_bytes(&db_raw, canary_bytes),
            "mm3a.db 原始二进制绝不能包含明文 API 密钥金丝雀"
        );
        for suffix in ["-wal", "-shm"] {
            let wal_path =
                std::path::PathBuf::from(format!("{}{suffix}", paths.db_path().display()));
            if wal_path.exists() {
                let wal_raw = std::fs::read(&wal_path).expect("read sqlite wal/shm bytes");
                assert!(
                    !contains_bytes(&wal_raw, canary_bytes),
                    "SQLite {suffix} 文件绝不能包含明文 API 密钥金丝雀"
                );
            }
        }
        let prefs_raw = std::fs::read(paths.preferences_path()).expect("read preferences.json");
        assert!(
            !contains_bytes(&prefs_raw, canary_bytes),
            "preferences.json 绝不能包含明文 API 密钥金丝雀"
        );
        let export_json = storage
            .export_bundle_json("0.1.0", "2026-12-30T15:10:00Z", None)
            .expect("export StorageExportBundleV1");
        assert!(
            !export_json.contains(CANARY),
            "StorageExportBundleV1 导出 JSON 绝不能包含明文 API 密钥金丝雀"
        );
        let status_json = serde_json::to_string(status_dto).expect("serialize AiStatusDto");
        assert!(
            !status_json.contains(CANARY),
            "get_ai_status() JSON 绝不能包含明文 API 密钥金丝雀"
        );
    };
    assert_zero_canary_on_disk(&saved);
    assert_zero_canary_on_disk(&runtime.status());

    // 3. 冷重启从 OS Keyring 恢复密钥且仍诚实上报 OsKeyring
    let restarted = AiRuntimeState::new_with_keyring(
        Arc::clone(&storage),
        Arc::clone(&keyring_dyn),
        Some(secrets_path.clone()),
    );
    let restarted_status = restarted.status();
    assert_eq!(
        restarted_status.secret_storage_backend,
        AiSecretStorageBackend::OsKeyring
    );
    assert_eq!(restarted_status.profiles.len(), 1);
    assert!(restarted_status.profiles[0].has_api_key);
    assert_eq!(
        restarted_status.profiles[0].api_key_mask.as_deref(),
        Some("****3210")
    );

    // 4. 模拟钥匙串写入失败 -> 受控回退至 0o600 隔离文件，且诚实上报 IsolatedFile
    mock_keyring.fail_writes.store(true, Ordering::SeqCst);
    let profile_id = restarted_status.profiles[0].id.clone();
    let fallback_saved = restarted
        .upsert_profile(UpsertAiProfileRequest {
            id: Some(profile_id.clone()),
            name: "Canary Cloud".to_owned(),
            provider_kind: AiProviderKind::OpenAiResponses,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-5-mini".to_owned(),
            available_models: vec!["gpt-5-mini".to_owned()],
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            api_key: Some(CANARY.to_owned()),
            clear_api_key: false,
            set_active: true,
        })
        .expect("fallback to isolated 0o600 file when keyring write fails");
    assert_eq!(
        fallback_saved.secret_storage_backend,
        AiSecretStorageBackend::IsolatedFile
    );
    assert!(secrets_path.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&secrets_path)
            .expect("stat fallback secrets")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "回退密钥文件权限必须严格 0o600");
    }
    assert_zero_canary_on_disk(&fallback_saved);

    // 5. 钥匙串恢复后再次保存 -> 写回系统钥匙串并自动删除遗留回退文件
    mock_keyring.fail_writes.store(false, Ordering::SeqCst);
    let recovered = restarted
        .activate_profile(Some(&profile_id), None)
        .expect("migrate back to OS keyring");
    assert_eq!(
        recovered.secret_storage_backend,
        AiSecretStorageBackend::OsKeyring
    );
    assert!(
        !secrets_path.exists(),
        "钥匙串恢复写入成功后必须清理磁盘遗留回退文件"
    );

    // 6. 删除配置后同步清零系统钥匙串与回退文件
    let after_delete = restarted
        .delete_profile(&profile_id)
        .expect("delete profile and scrub keyring");
    assert_eq!(after_delete.profiles.len(), 0);
    assert!(
        mock_keyring
            .entry_value(AI_KEYRING_SERVICE_NAME, AI_KEYRING_ACCOUNT_NAME)
            .is_none(),
        "删除最后一条带密钥配置后必须同步清理系统钥匙串条目"
    );
    assert!(!secrets_path.exists());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn storage_maintenance_state_caches_and_refreshes_report() {
    let engine = mm3a_storage::StorageEngine::open_in_memory().expect("open in-memory storage");
    let initial = engine
        .run_maintenance_now("0.1.0", false)
        .expect("initial maintenance report");
    let holder = StorageMaintenanceState::new(initial.clone());

    let read_back = holder.snapshot().expect("read initial report");
    assert_eq!(read_back, initial);
    assert!(read_back.db_integrity_ok);

    let updated = engine
        .run_maintenance_now("0.1.0", true)
        .expect("manual maintenance report");
    holder
        .update(updated.clone())
        .expect("update cached report");
    assert_eq!(holder.snapshot().expect("read updated report"), updated);
}

#[cfg(desktop)]
#[tokio::test]
async fn cached_daemon_reachable_routes_without_ping_and_falls_back_on_rpc_failure() {
    let missing_path = unique_temp_dir("cached-daemon-fallback").join("missing.sock");
    let unreachable_daemon =
        mm3a_daemon::DaemonRpcBackend::new(missing_path, "mm3a-studio-cached-route-test");

    let usb_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(usb_mock),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        Some(unreachable_daemon),
        unique_temp_dir("cached-route-out"),
        false,
        false,
    );

    // 1. 初始探测将 daemon_reachable 缓存为 false，随后高频写入直接路由至进程内控制器（零 ping）。
    let snap = state.refresh_snapshot_async().await.unwrap();
    assert!(snap.connected);
    assert_eq!(snap.transport_mode, "usb_hid");
    assert!(!state.is_daemon_reachable());

    let vol_direct = state.set_master_volume_async(10, false).await.unwrap();
    assert_eq!(vol_direct.master_volume, 10);
    assert!(!state.is_daemon_reachable());

    // 2. 模拟 daemon 曾在线后突然崩溃（daemon_reachable=true 但 socket 不可达）：
    //    写命令必须立即清零 daemon_reachable 并透明回退至进程内 Mm3aController 成功落效。
    state.set_daemon_reachable(true);
    assert!(state.is_daemon_reachable());

    let vol_fallback = state.set_master_volume_async(14, false).await.unwrap();
    assert_eq!(vol_fallback.master_volume, 14);
    assert!(
        !state.is_daemon_reachable(),
        "守护进程 RPC 失败后必须立即清零 daemon_reachable 原子缓存"
    );
}

#[tokio::test]
async fn preference_persistence_never_holds_snapshot_lock_and_serializes_concurrent_writes() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Condvar, Mutex};

    struct BlockingGatePreferenceStore {
        saved: Mutex<mm3a_core::StudioPreferences>,
        save_count: AtomicUsize,
        gate_enabled: AtomicBool,
        entered: (Mutex<bool>, Condvar),
        released: (Mutex<bool>, Condvar),
    }

    impl BlockingGatePreferenceStore {
        fn new() -> Self {
            Self {
                saved: Mutex::new(mm3a_core::StudioPreferences::default()),
                save_count: AtomicUsize::new(0),
                gate_enabled: AtomicBool::new(true),
                entered: (Mutex::new(false), Condvar::new()),
                released: (Mutex::new(false), Condvar::new()),
            }
        }

        fn wait_until_save_entered(&self) {
            let (lock, cvar) = &self.entered;
            let mut started = lock.lock().expect("entered lock");
            while !*started {
                started = cvar.wait(started).expect("entered wait");
            }
        }

        fn release_save(&self) {
            self.gate_enabled.store(false, Ordering::Release);
            let (lock, cvar) = &self.released;
            let mut done = lock.lock().expect("released lock");
            *done = true;
            cvar.notify_all();
        }
    }

    impl mm3a_core::PreferenceStore for BlockingGatePreferenceStore {
        fn load(&self) -> Result<mm3a_core::StudioPreferences, mm3a_core::PreferenceError> {
            Ok(self.saved.lock().expect("saved lock").clone())
        }

        fn save(
            &self,
            prefs: &mm3a_core::StudioPreferences,
        ) -> Result<(), mm3a_core::PreferenceError> {
            if self.gate_enabled.load(Ordering::Acquire) {
                {
                    let (lock, cvar) = &self.entered;
                    let mut started = lock.lock().expect("entered lock");
                    *started = true;
                    cvar.notify_all();
                }
                let (lock, cvar) = &self.released;
                let mut done = lock.lock().expect("released lock");
                while !*done {
                    done = cvar.wait(done).expect("released wait");
                }
            }
            *self.saved.lock().expect("saved lock") = prefs.clone();
            self.save_count.fetch_add(1, Ordering::AcqRel);
            Ok(())
        }
    }

    let store = Arc::new(BlockingGatePreferenceStore::new());
    let state = Arc::new(StudioState::with_preference_store(
        Arc::clone(&store) as Arc<dyn mm3a_core::PreferenceStore>
    ));

    let state_writer = Arc::clone(&state);
    let writer_task =
        tokio::spawn(async move { state_writer.set_minimize_to_tray_async(false).await });

    // 等待阻塞写盘进入 save() 后，验证 snapshot() 纯内存读绝不被阻塞。
    let store_for_wait = Arc::clone(&store);
    tokio::task::spawn_blocking(move || store_for_wait.wait_until_save_entered())
        .await
        .expect("wait entered");

    let read_started = std::time::Instant::now();
    let concurrent_snap = state
        .snapshot()
        .expect("snapshot read must succeed while save() is blocked on disk");
    assert!(
        read_started.elapsed() < std::time::Duration::from_millis(50),
        "持锁落盘回归：snapshot() 在 save() 阻塞期间被卡住 {:?}",
        read_started.elapsed()
    );
    assert!(
        concurrent_snap.preferences.minimize_to_tray,
        "磁盘写未完成前内存快照不应提前翻面"
    );

    // 放行写盘并并发再发第二次偏好写入，验证 pref_write_lock 正确串行化且无丢失更新。
    let state_second = Arc::clone(&state);
    let second_task = tokio::spawn(async move {
        let mut next_prefs = state_second.snapshot().expect("snap").preferences;
        next_prefs.pure_monitor_mode = true;
        state_second.set_visual_preferences_async(next_prefs).await
    });

    store.release_save();
    let (snap1, prefs1) = writer_task.await.expect("writer join").expect("writer ok");
    let (snap2, prefs2) = second_task.await.expect("second join").expect("second ok");

    assert!(!prefs1.minimize_to_tray);
    assert!(prefs2.pure_monitor_mode);
    assert!(snap2.revision > snap1.revision);
    assert_eq!(store.save_count.load(Ordering::Acquire), 2);
}

#[tokio::test]
async fn user_control_write_triggers_background_poll_backoff_window() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let before_ms = mm3a_core::session::last_user_control_op_ms();

    let updated = state.set_master_volume_async(9, false).await.unwrap();
    assert_eq!(updated.master_volume, 9);

    let after_ms = mm3a_core::session::last_user_control_op_ms();
    assert!(after_ms >= before_ms);
    assert!(after_ms > 0);
    assert!(mm3a_core::session::should_backoff_background_poll());
}

#[tokio::test]
async fn pure_ble_usb_switch_sets_keepalive_flag_and_disconnect_exits_zombie_state() {
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_protocol::V2_FLAG_USB_KEEPALIVE;
    use mm3a_transport::{BleTransport, InMemoryMockTransport};

    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble_mock.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl.clone()),
        None,
        std::env::temp_dir().join("mm3a-test-offline-builds"),
    );

    let initial = state.refresh_snapshot_async().await.unwrap();
    assert!(initial.connected);
    assert!(!initial.can_control_off_timer);
    assert_eq!(initial.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);

    // 1. 纯 BLE 切至 USB DAC：自动开启 V2_FLAG_USB_KEEPALIVE 并反映在最新快照中。
    let after_usb = state
        .set_input_source_async(InputSource::Usb)
        .await
        .unwrap();
    assert_eq!(after_usb.input_source, InputSource::Usb);
    assert_ne!(after_usb.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);

    // 2. 模拟真实 BLE 断连：下一次切源失败且必须立刻收敛为离线态，严禁滞留 connected=true 僵尸态。
    BleTransport::disconnect(&*ble_mock).await.unwrap();
    let rev_before_disconnect = state.snapshot().unwrap().revision;
    let err = state
        .set_input_source_async(InputSource::Aux)
        .await
        .unwrap_err();
    assert!(
        matches!(err.code, ErrorCode::DeviceNotFound | ErrorCode::TransportIo),
        "BLE 断开后切源必须明确报错而非静默假写，实际为 {:?}",
        err.code
    );

    let after_disconnect = state.snapshot().unwrap();
    assert!(
        !after_disconnect.connected,
        "BLE 真实断连后缓存快照必须立即转为 connected=false，杜绝僵尸 UI"
    );
    assert_eq!(after_disconnect.transport_mode, "disconnected");
    assert!(after_disconnect.revision > rev_before_disconnect);
    assert_eq!(ctrl.transport_status().await, (false, false));
}

#[tokio::test]
async fn identical_visual_preferences_short_circuit_without_disk_write_or_revision_bump() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingPreferenceStore {
        saved: std::sync::Mutex<mm3a_core::StudioPreferences>,
        save_count: AtomicUsize,
    }

    impl mm3a_core::PreferenceStore for CountingPreferenceStore {
        fn load(&self) -> Result<mm3a_core::StudioPreferences, mm3a_core::PreferenceError> {
            Ok(self.saved.lock().expect("saved lock").clone())
        }

        fn save(
            &self,
            prefs: &mm3a_core::StudioPreferences,
        ) -> Result<(), mm3a_core::PreferenceError> {
            *self.saved.lock().expect("saved lock") = prefs.clone();
            self.save_count.fetch_add(1, Ordering::AcqRel);
            Ok(())
        }
    }

    let store = Arc::new(CountingPreferenceStore {
        saved: std::sync::Mutex::new(mm3a_core::StudioPreferences::default()),
        save_count: AtomicUsize::new(0),
    });
    let state = StudioState::with_preference_store(
        Arc::clone(&store) as Arc<dyn mm3a_core::PreferenceStore>
    );
    let initial = state.snapshot().unwrap();

    let noop = state
        .set_visual_preferences_with_change_async(initial.preferences.clone())
        .await
        .unwrap();
    assert!(!noop.changed);
    assert_eq!(noop.snapshot.revision, initial.revision);
    assert_eq!(store.save_count.load(Ordering::Acquire), 0);

    let noop_tray = state
        .set_minimize_to_tray_with_change_async(initial.preferences.minimize_to_tray)
        .await
        .unwrap();
    assert!(!noop_tray.changed);
    assert_eq!(noop_tray.snapshot.revision, initial.revision);
    assert_eq!(store.save_count.load(Ordering::Acquire), 0);

    let mut modified = initial.preferences.clone();
    modified.theme = StudioTheme::StarlightMonitor;
    let applied = state
        .set_visual_preferences_with_change_async(modified.clone())
        .await
        .unwrap();
    assert!(applied.changed);
    assert_eq!(applied.snapshot.revision, initial.revision + 1);
    assert_eq!(store.save_count.load(Ordering::Acquire), 1);

    let second_noop = state
        .set_visual_preferences_with_change_async(modified)
        .await
        .unwrap();
    assert!(!second_noop.changed);
    assert_eq!(second_noop.snapshot.revision, applied.snapshot.revision);
    assert_eq!(store.save_count.load(Ordering::Acquire), 1);
}

#[test]
fn vu_only_snapshot_updates_emit_lightweight_channel_without_revision_bump() {
    use mm3a_protocol::StereoVuTelemetry;

    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let vu_events: Arc<std::sync::Mutex<Vec<Option<StereoVuTelemetry>>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let vu_events_cb = Arc::clone(&vu_events);
    state.set_vu_notifier(Arc::new(move |vu| {
        vu_events_cb.lock().expect("vu events lock").push(vu);
    }));

    let rev0 = state.snapshot().unwrap().revision;
    let vu_a = StereoVuTelemetry {
        left_peak: 1200,
        right_peak: 1400,
        average_peak: 1300,
        sample_rate_hz: Some(96_000),
        clipping: false,
        bt_state: None,
        bt_codec: None,
        bt_latency_ms: None,
        bt_game_mode: None,
        bt_link_count: None,
        max_peq_bands: None,
        ext_cap_bits: None,
    };
    let snap1 = state
        .apply_or_keep_snapshot(|snap| {
            snap.vu = Some(vu_a);
        })
        .unwrap();
    assert_eq!(snap1.revision, rev0, "纯 VU 变化不得递增主快照 revision");
    assert_eq!(snap1.vu, Some(vu_a));
    assert_eq!(state.snapshot().unwrap().vu, Some(vu_a));
    assert_eq!(vu_events.lock().expect("vu events").len(), 1);

    // 重复相同 VU 电平不得产生冗余推送
    let snap2 = state
        .apply_or_keep_snapshot(|snap| {
            snap.vu = Some(vu_a);
        })
        .unwrap();
    assert_eq!(snap2.revision, rev0);
    assert_eq!(vu_events.lock().expect("vu events").len(), 1);

    // 非 VU 字段变化才递增 revision
    let snap3 = state
        .apply_or_keep_snapshot(|snap| {
            snap.muted = !snap.muted;
        })
        .unwrap();
    assert_eq!(snap3.revision, rev0 + 1);
}

#[test]
fn idempotent_mutate_commands_do_not_bump_revision() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let first = state.set_mute(true).unwrap();
    let rev_after_first = first.revision;
    assert!(first.muted);

    let repeated = state.set_mute(true).unwrap();
    assert_eq!(
        repeated.revision, rev_after_first,
        "幂等重复设置相同静音态不得递增 revision"
    );

    let source_first = state.set_input_source(InputSource::Optical).unwrap();
    let rev_after_optical = source_first.revision;
    assert!(rev_after_optical > rev_after_first);

    let source_repeat = state.set_input_source(InputSource::Optical).unwrap();
    assert_eq!(
        source_repeat.revision, rev_after_optical,
        "幂等重复切换同一输入源不得递增 revision"
    );
}

#[tokio::test]
async fn rollback_launch_at_login_preserves_concurrent_theme_glass_and_locale_updates() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let initial = state.snapshot().unwrap().preferences;
    assert!(!initial.launch_at_login);

    // 模拟开启开机自启先写盘成功
    let mut enable_launch = initial.clone();
    enable_launch.launch_at_login = true;
    let first = state
        .set_visual_preferences_with_change_async(enable_launch)
        .await
        .unwrap();
    assert!(first.changed);
    assert!(!first.prev_launch_at_login);

    // 模拟在 autostart 系统同步期间另一并发请求改了主题、玻璃与语言
    let mut concurrent = state.snapshot().unwrap().preferences;
    concurrent.theme = StudioTheme::StarlightMonitor;
    concurrent.glass_mode = mm3a_core::GlassSurfaceMode::Frosted;
    concurrent.locale = StudioLocale::EnUs;
    let second = state
        .set_visual_preferences_with_change_async(concurrent)
        .await
        .unwrap();
    assert!(second.changed);

    // autostart 失败后窄粒度回滚 launch_at_login：必须保留并发修改的主题、玻璃与语言
    let rolled_back = state
        .rollback_launch_at_login_async(first.prev_launch_at_login)
        .await
        .unwrap();
    assert!(rolled_back.changed);
    assert!(!rolled_back.preferences.launch_at_login);
    assert_eq!(rolled_back.preferences.theme, StudioTheme::StarlightMonitor);
    assert_eq!(
        rolled_back.preferences.glass_mode,
        mm3a_core::GlassSurfaceMode::Frosted
    );
    assert_eq!(rolled_back.preferences.locale, StudioLocale::EnUs);
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn pure_ble_single_timeout_keeps_healthy_link_and_evicts_only_after_three_dead_timeouts() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_protocol::{GaiaFeature, gaia_ops};
    use mm3a_transport::{
        BleDeviceIdentity, BleTransport, BoxFuture, InMemoryMockTransport, TransportError,
    };

    struct TimeoutControllableBle {
        inner: InMemoryMockTransport,
        connected: AtomicBool,
        timeout_all_gaia: AtomicBool,
        f0_probe_count: AtomicUsize,
        f31_liveness_count: AtomicUsize,
    }

    impl TimeoutControllableBle {
        fn new() -> Self {
            Self {
                inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
                connected: AtomicBool::new(true),
                timeout_all_gaia: AtomicBool::new(false),
                f0_probe_count: AtomicUsize::new(0),
                f31_liveness_count: AtomicUsize::new(0),
            }
        }
    }

    impl BleTransport for TimeoutControllableBle {
        fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            let pdu_vec = pdu.to_vec();
            Box::pin(async move {
                if !self.connected.load(Ordering::Acquire) {
                    return Err(TransportError::Disconnected);
                }
                if pdu_vec.len() >= 4
                    && pdu_vec[2] == GaiaFeature::Core.request_byte()
                    && pdu_vec[3] == gaia_ops::F0_GET_DEVICE_NAME
                {
                    self.f0_probe_count.fetch_add(1, Ordering::AcqRel);
                }
                if pdu_vec.len() >= 4
                    && pdu_vec[2] == GaiaFeature::UnifiedV2.request_byte()
                    && pdu_vec[3] == gaia_ops::F31_GET_COMPACT_SNAPSHOT
                {
                    self.f31_liveness_count.fetch_add(1, Ordering::AcqRel);
                }
                if self.timeout_all_gaia.load(Ordering::Acquire) {
                    return Ok(());
                }
                BleTransport::write_gaia(&self.inner, &pdu_vec).await
            })
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            Box::pin(async move {
                if !self.connected.load(Ordering::Acquire) {
                    return Err(TransportError::Disconnected);
                }
                if self.timeout_all_gaia.load(Ordering::Acquire) {
                    return Ok(None);
                }
                BleTransport::read_gaia_notification(&self.inner, timeout_ms).await
            })
        }

        fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            BleTransport::write_ota(&self.inner, data)
        }

        fn read_ota_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            BleTransport::read_ota_notification(&self.inner, timeout_ms)
        }

        fn identity(&self) -> Option<&BleDeviceIdentity> {
            BleTransport::identity(&self.inner)
        }

        fn negotiated_mtu(&self) -> usize {
            BleTransport::negotiated_mtu(&self.inner)
        }

        fn is_connected(&self) -> bool {
            self.connected.load(Ordering::Acquire)
        }

        fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
            Box::pin(async move {
                self.connected.store(false, Ordering::Release);
                Ok(())
            })
        }
    }

    let ble = Arc::new(TimeoutControllableBle::new());
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    // 开启 native_discovery 以覆盖原来 reconcile_after_control_error 误杀健康 BLE 的真实生产路径。
    let state = StudioState::new_with_backends(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl.clone()),
        None,
        unique_temp_dir("ble-timeout-guard"),
        false,
        true,
    );

    // 1. 首次刷新完成唯一一次能力探测；后续常规刷新不再重跑 probe_capabilities()（F0 次数保持 1）。
    let snap1 = state.refresh_snapshot_async().await.unwrap();
    assert!(snap1.connected);
    assert_eq!(snap1.firmware_track, FirmwareTrack::V2Full);
    assert!(!ctrl.needs_capability_probe());
    assert_eq!(ble.f0_probe_count.load(Ordering::Acquire), 1);

    let snap2 = state.refresh_snapshot_async().await.unwrap();
    assert!(snap2.connected);
    assert_eq!(
        ble.f0_probe_count.load(Ordering::Acquire),
        1,
        "常规刷新不得重复重跑 probe_capabilities()"
    );

    // 2. 注入单次与第 2 次 ble_timeout（底层 BLE 连接原子位仍为 true）：绝不踢断健康连接，保持在线。
    ble.timeout_all_gaia.store(true, Ordering::Release);
    let err1 = state
        .set_input_source_async(InputSource::Usb)
        .await
        .unwrap_err();
    assert_eq!(err1.code, ErrorCode::TransportIo);
    assert_eq!(error_reason(&err1), Some("ble_timeout"));
    assert!(state.snapshot().unwrap().connected);
    assert_eq!(ctrl.transport_status().await, (false, true));
    assert!(ble.is_connected());

    let err2 = state
        .set_input_source_async(InputSource::Aux)
        .await
        .unwrap_err();
    assert_eq!(error_reason(&err2), Some("ble_timeout"));
    assert!(state.snapshot().unwrap().connected);
    assert_eq!(ctrl.transport_status().await, (false, true));

    // 3. 模拟设备恢复响应后，第 3 次 reconcile 轻探活 F31 op 0x07 命中：清零连续超时计数并保持在线。
    ble.timeout_all_gaia.store(false, Ordering::Release);
    let liveness_before = ble.f31_liveness_count.load(Ordering::Acquire);
    let reconciled_alive = state.reconcile_after_control_error(&err2).await;
    assert!(reconciled_alive.is_none());
    assert!(ble.f31_liveness_count.load(Ordering::Acquire) > liveness_before);
    assert!(state.snapshot().unwrap().connected);
    assert_eq!(ctrl.transport_status().await, (false, true));

    // 4. 连续 3 次硬超时且轻探活同样失败时，驱逐陈旧句柄并收敛为离线态。
    ble.timeout_all_gaia.store(true, Ordering::Release);
    assert!(state.reconcile_after_control_error(&err2).await.is_none());
    assert!(state.reconcile_after_control_error(&err2).await.is_none());
    let evicted = state.reconcile_after_control_error(&err2).await;
    assert!(evicted.is_some());
    assert!(!state.snapshot().unwrap().connected);
    assert_eq!(ctrl.transport_status().await, (false, false));
}

#[tokio::test]
async fn refresh_from_controller_skips_poll_during_input_switch_quiet_window() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::{
        BleDeviceIdentity, BleTransport, BoxFuture, InMemoryMockTransport, TransportError,
    };

    struct CountingBle {
        inner: InMemoryMockTransport,
        gaia_writes: AtomicUsize,
    }

    impl BleTransport for CountingBle {
        fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            self.gaia_writes.fetch_add(1, Ordering::AcqRel);
            BleTransport::write_gaia(&self.inner, pdu)
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            BleTransport::read_gaia_notification(&self.inner, timeout_ms)
        }

        fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            BleTransport::write_ota(&self.inner, data)
        }

        fn read_ota_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            BleTransport::read_ota_notification(&self.inner, timeout_ms)
        }

        fn identity(&self) -> Option<&BleDeviceIdentity> {
            BleTransport::identity(&self.inner)
        }

        fn negotiated_mtu(&self) -> usize {
            BleTransport::negotiated_mtu(&self.inner)
        }

        fn is_connected(&self) -> bool {
            BleTransport::is_connected(&self.inner)
        }

        fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
            BleTransport::disconnect(&self.inner)
        }
    }

    let ble = Arc::new(CountingBle {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        gaia_writes: AtomicUsize::new(0),
    });
    // 使用生产非零 input_switch_settle_ms 启用切源后 2,200 ms 静默保护窗。
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble.clone()),
        ControllerTiming::default(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl.clone()),
        None,
        unique_temp_dir("quiet-window"),
    );

    let initial = state.refresh_snapshot_async().await.unwrap();
    assert!(initial.connected);
    let after_switch = state
        .set_input_source_async(InputSource::Optical)
        .await
        .unwrap();
    assert_eq!(after_switch.input_source, InputSource::Optical);
    assert!(ctrl.is_in_input_switch_quiet_window());

    let writes_before = ble.gaia_writes.load(Ordering::Acquire);
    let cached = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(cached.input_source, InputSource::Optical);
    assert_eq!(
        ble.gaia_writes.load(Ordering::Acquire),
        writes_before,
        "切源静默保护窗内的非强制刷新必须直接返回缓存快照，零额外 BLE 写包"
    );
}

#[tokio::test]
async fn ota_preflight_blocks_non_bluetooth_input_source_over_ble() {
    let tmp_dir = unique_temp_dir("w84a-ota-preflight-aux");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let fot_path = tmp_dir.join("synthetic-valid.fot");
    std::fs::write(&fot_path, build_synthetic_stock_fot_for_tests()).unwrap();

    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    mock.set_input_source_for_test(InputSource::Aux);
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(mock.clone()),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        tmp_dir.join("out"),
    );

    let preflight_aux = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(!preflight_aux.ready, "AUX 输入源下必须拦截 OTA 预检");
    assert_eq!(
        preflight_aux.blocking_reason.as_deref(),
        Some("not_in_bluetooth_mode")
    );
    let ble_check = preflight_aux
        .checks
        .iter()
        .find(|c| c.id == "ble_link")
        .expect("ble_link check must exist");
    assert!(!ble_check.passed, "非蓝牙输入源时 ble_link 必须为失败");
    assert!(
        ble_check.detail.contains("蓝牙"),
        "应提示先切回蓝牙模式，实际：{}",
        ble_check.detail
    );

    // 切回蓝牙输入源后再次运行预检，应立即就绪通过
    mock.set_input_source_for_test(InputSource::Bluetooth);
    let preflight_bt = state
        .run_ota_preflight(&fot_path.display().to_string())
        .await
        .unwrap();
    assert!(preflight_bt.ready, "切回蓝牙模式后纯 BLE 预检必须通过");
    assert_eq!(preflight_bt.blocking_reason, None);
    let ble_check_bt = preflight_bt
        .checks
        .iter()
        .find(|c| c.id == "ble_link")
        .expect("ble_link check must exist");
    assert!(ble_check_bt.passed);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn apo_import_overflow_19_bands_reports_exact_actual_count_and_supports_bom_lsq_hsq() {
    use std::fmt::Write as _;

    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let mut text_19 = String::from("\u{FEFF}Preamp: -4.0 dB\n");
    for i in 1..=19 {
        let freq = 40 + i * 100;
        let _ = writeln!(
            text_19,
            "Filter {i}: ON PK Fc {freq} Hz Gain 1.5 dB Q 1.414"
        );
    }
    let err = state.import_apo_text(&text_19).unwrap_err();
    assert_eq!(error_reason(&err), Some("peq_band_count_invalid"));
    let details = err.details.as_ref().expect("details must exist");
    assert_eq!(
        details
            .get("actualCount")
            .and_then(serde_json::Value::as_u64),
        Some(19)
    );
    assert_eq!(
        details
            .get("expectedCount")
            .and_then(serde_json::Value::as_u64),
        Some(18)
    );
    assert_eq!(
        details.get("maxBands").and_then(serde_json::Value::as_u64),
        Some(18)
    );

    let bom_lsq_hsq = "\u{FEFF}Preamp: -2.0 dB\n\
        Filter 1: ON LSQ Fc 90 Hz Gain 2.0 dB Q 0.707\n\
        Filter 2: ON HSQ Fc 8000 Hz Gain -1.0 dB Q 0.800\n\
        Filter 3: ON LPQ Fc 16000 Hz Q 0.707\n";
    let imported = state.import_apo_text(bom_lsq_hsq).unwrap();
    assert_eq!(imported.active_band_count, 3);
    assert_eq!(imported.bands[0].filter_type, FilterType::LowShelf);
    assert_eq!(imported.bands[1].filter_type, FilterType::HighShelf);
    assert_eq!(imported.bands[2].filter_type, FilterType::LowPass);
    assert!((imported.bands[2].q - 0.707).abs() < 1e-4);

    let exported = state
        .export_apo_text(&imported.bands[..3], imported.safe_pre_gain_db)
        .unwrap();
    assert!(exported.contains("Filter 3: ON LPQ Fc 16000 Hz Q 0.707"));
    assert!(!exported.contains("ON LPQ Fc 16000 Hz Gain"));
}

#[tokio::test]
async fn debug_agent_arm_disarm_i2c_page_hex_ram_snapshot_and_ble_usb_error() {
    // 1. USB v2-debug：Arm/Disarm、I2C pageHex 与 RAM 快照 debugAgentArmed
    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Debug,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        unique_temp_dir("w84a-debug-usb"),
    );
    let _ = state.refresh_snapshot_async().await.unwrap();

    assert!(!state.get_debug_agent_armed_async().await.unwrap());
    assert!(state.set_debug_agent_armed_async(true).await.unwrap());
    assert!(state.get_debug_agent_armed_async().await.unwrap());

    let reg_snap = state
        .read_acm_i2c_register_async("0x58", 0x04, 0x20)
        .await
        .unwrap();
    assert_eq!(reg_snap.page_hex.as_deref(), Some("0x04"));
    assert_eq!(reg_snap.reg_hex, "0x20");

    let ram_snap = state.read_debug_ram_snapshot_async().await.unwrap();
    assert_eq!(ram_snap.debug_agent_armed, Some(true));

    assert!(!state.set_debug_agent_armed_async(false).await.unwrap());
    assert!(!state.get_debug_agent_armed_async().await.unwrap());

    // 2. 纯 BLE v2-debug：get/set_debug_agent_armed 返回 hid_debug_requires_usb 且文案明确指向 USB-C
    let ble_mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Debug,
    ));
    let ble_ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        None,
        Some(ble_mock),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let ble_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ble_ctrl),
        None,
        unique_temp_dir("w84a-debug-ble"),
    );
    let _ = ble_state.refresh_snapshot_async().await.unwrap();

    let get_err = ble_state.get_debug_agent_armed_async().await.unwrap_err();
    assert_eq!(error_reason(&get_err), Some("hid_debug_requires_usb"));
    assert!(get_err.message.contains("USB-C"));
    assert!(!get_err.message.contains("需要固件轨道 V2Debug"));

    let set_err = ble_state
        .set_debug_agent_armed_async(true)
        .await
        .unwrap_err();
    assert_eq!(error_reason(&set_err), Some("hid_debug_requires_usb"));
    assert!(set_err.message.contains("USB-C"));
}

#[tokio::test]
async fn usb_keepalive_toggle_updates_v2_flags_bit5_and_persists_when_requested() {
    use mm3a_protocol::V2_FLAG_USB_KEEPALIVE;

    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(mock.clone()),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        unique_temp_dir("w84a-usb-keepalive"),
    );
    let _ = state.refresh_snapshot_async().await.unwrap();

    // 1. 持久开启 USB 保持蓝牙连接 -> RAM 与 NVRAM bit5 同时置位
    let enabled_snap = state.set_usb_keepalive_async(true, true).await.unwrap();
    assert_ne!(enabled_snap.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);
    assert!(mock.nvram_cfg().usb_keepalive_enabled());

    // 2. 临时关闭 -> 仅清 RAM bit5，不覆盖 NVRAM
    let temp_off = state.set_usb_keepalive_async(false, false).await.unwrap();
    assert_eq!(temp_off.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);
    assert!(mock.nvram_cfg().usb_keepalive_enabled());

    // 3. 持久关闭 -> RAM 与 NVRAM bit5 同时清零
    let persist_off = state.set_usb_keepalive_async(false, true).await.unwrap();
    assert_eq!(persist_off.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);
    assert!(!mock.nvram_cfg().usb_keepalive_enabled());
}

#[tokio::test]
async fn off_timer_enforces_firmware_max_254_minutes() {
    let preview = StudioState::with_track(FirmwareTrack::V2Full);
    let sync_err = preview.set_off_timer(true, 255).unwrap_err();
    assert_eq!(error_reason(&sync_err), Some("off_timer_minutes_invalid"));

    let async_err = preview.set_off_timer_async(true, 255).await.unwrap_err();
    assert_eq!(error_reason(&async_err), Some("off_timer_minutes_invalid"));

    let ok_254 = preview.set_off_timer_async(true, 254).await.unwrap();
    assert!(ok_254.sleep.off_timer_enabled);
    assert_eq!(ok_254.sleep.off_timer_minutes, 254);
}

#[test]
fn bt_stream_reflects_live_negotiated_codec_and_rate_instead_of_static_ldac_96k() {
    let mut snap =
        StudioSnapshotDto::for_track(FirmwareTrack::V2Full, PlatformCapabilities::for_os("macos"));
    snap.input_source = InputSource::Bluetooth;
    snap.ldac_enabled = true;

    // 1. macOS 协商 AAC（bt_codec=2）且采样率 48 kHz：绝不能因静态 ldac_enabled=true 显示 96 kHz / LDAC
    snap.vu = Some(mm3a_protocol::StereoVuTelemetry {
        left_peak: 1_000,
        right_peak: 1_000,
        average_peak: 1_000,
        sample_rate_hz: Some(48_000),
        clipping: false,
        bt_state: Some(2),
        bt_codec: Some(2),
        bt_latency_ms: Some(120),
        bt_game_mode: Some(false),
        bt_link_count: Some(1),
        max_peq_bands: Some(18),
        ext_cap_bits: Some(1),
    });
    snap.refresh_stream();
    assert_eq!(snap.stream.sample_rate_hz, 48_000);
    assert_eq!(snap.stream.codec_label, "AAC 256 kbps");

    // 2. 协商 SBC（bt_codec=1）且上报 44.1 kHz：保持 44.1 kHz 与 SBC
    if let Some(ref mut vu) = snap.vu {
        vu.bt_codec = Some(1);
        vu.sample_rate_hz = Some(44_100);
    }
    snap.refresh_stream();
    assert_eq!(snap.stream.sample_rate_hz, 44_100);
    assert_eq!(snap.stream.codec_label, "SBC");

    // 3. 真实协商 LDAC（bt_codec=5）且 96 kHz：如实显示 96 kHz 与 Sony LDAC
    if let Some(ref mut vu) = snap.vu {
        vu.bt_codec = Some(5);
        vu.sample_rate_hz = Some(96_000);
    }
    snap.refresh_stream();
    assert_eq!(snap.stream.sample_rate_hz, 96_000);
    assert_eq!(snap.stream.codec_label, "Sony LDAC 990 kbps");

    // 4. 无 bt_codec 但硬件实报 48 kHz：如实显示 48 kHz 且不虚标 Sony LDAC 990 kbps
    if let Some(ref mut vu) = snap.vu {
        vu.bt_codec = None;
        vu.sample_rate_hz = Some(48_000);
    }
    snap.refresh_stream();
    assert_eq!(snap.stream.sample_rate_hz, 48_000);
    assert_ne!(snap.stream.codec_label, "Sony LDAC 990 kbps");
}

#[tokio::test]
async fn tracing_emits_structured_logs_for_studio_and_mm3a_core_under_rust_log_filter() {
    use mm3a_community::InMemoryCredentialStore;
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::InMemoryMockTransport;
    use std::io;
    use std::sync::{Arc, Mutex};
    use tracing_subscriber::fmt::MakeWriter;

    #[derive(Clone, Default)]
    struct SharedLogBuffer(Arc<Mutex<Vec<u8>>>);

    struct SharedLogWriter(Arc<Mutex<Vec<u8>>>);

    impl io::Write for SharedLogWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if let Ok(mut guard) = self.0.lock() {
                guard.extend_from_slice(buf);
            }
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for SharedLogBuffer {
        type Writer = SharedLogWriter;

        fn make_writer(&'a self) -> Self::Writer {
            SharedLogWriter(Arc::clone(&self.0))
        }
    }

    let buffer = SharedLogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("info,mm3a_core=debug"))
        .with_ansi(false)
        .with_writer(buffer.clone())
        .finish();
    let dispatch = tracing::Dispatch::new(subscriber);

    let mock_transport = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock_transport.clone()),
        Some(mock_transport),
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends_and_prefs(
        Arc::new(InMemoryPreferenceStore::default()),
        None,
        Arc::new(InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        unique_temp_dir("w86a-tracing-test"),
        false,
        false,
    );

    let dispatch_guard = tracing::dispatcher::set_default(&dispatch);
    let _ = ctrl.probe_capabilities().await.expect("probe capabilities");
    let _ = state
        .set_input_source_async(InputSource::Usb)
        .await
        .expect("set input source");
    let _ = state
        .set_debug_agent_armed_async(true)
        .await
        .expect("arm debug agent");
    drop(dispatch_guard);

    let output = String::from_utf8(buffer.0.lock().expect("lock log buffer").clone())
        .expect("utf-8 tracing output");

    assert!(
        output.contains("mm3a-core 能力探测完成") || output.contains("开始 USB HID 固件轨道探测"),
        "expected mm3a_core debug log, got:\n{output}"
    );
    assert!(
        output.contains("收到输入源切换请求") && output.contains("切换调试代理武装状态"),
        "expected mm3a_studio_lib info logs, got:\n{output}"
    );
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn hardware_peq_readback_normalization_hydration_and_preset_isolation() {
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_protocol::{FilterType, HidCommand, PeqBand};
    use mm3a_transport::InMemoryMockTransport;

    use crate::snapshot::normalize_display_peq_bands;

    // 1. normalize_display_peq_bands：裁剪索引 >= 8 的连续尾部 Off，保留真实启用扩展段
    let mut bands_18_with_8_active: Vec<PeqBand> = (0..8_u8)
        .map(|i| PeqBand {
            index: i,
            freq_hz: 62 + u16::from(i) * 100,
            q: 1.2,
            gain_db: if i == 1 { -2.4 } else { 1.3 },
            filter_type: FilterType::Peaking,
        })
        .collect();
    for i in 8..18_u8 {
        bands_18_with_8_active.push(PeqBand::off(i));
    }
    let trimmed_8 = normalize_display_peq_bands(bands_18_with_8_active.clone());
    assert_eq!(trimmed_8.len(), 8);
    assert!((trimmed_8[1].gain_db - (-2.4)).abs() < 1e-4);

    let mut bands_18_with_12_active = bands_18_with_8_active.clone();
    bands_18_with_12_active[11] = PeqBand {
        index: 11,
        freq_hz: 3_200,
        q: 1.8,
        gain_db: -1.5,
        filter_type: FilterType::Peaking,
    };
    let trimmed_12 = normalize_display_peq_bands(bands_18_with_12_active);
    assert_eq!(trimmed_12.len(), 12);
    assert_eq!(trimmed_12[11].freq_hz, 3_200);
    assert_eq!(trimmed_12[11].filter_type, FilterType::Peaking);

    // 2. USB HID 真实写入 8 段调音 + -1.3 dB 到 v2-full，模拟“重开软件”全新 StudioState 首次连机回读
    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let writer_ctrl = Mm3aController::with_timing(
        Some(usb_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    let _ = writer_ctrl.probe_capabilities().await.unwrap();
    let community_8: Vec<PeqBand> = vec![
        PeqBand {
            index: 0,
            freq_hz: 62,
            q: 1.2,
            gain_db: -2.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 1,
            freq_hz: 150,
            q: 1.5,
            gain_db: -2.5,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 2,
            freq_hz: 300,
            q: 1.1,
            gain_db: -1.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 3,
            freq_hz: 800,
            q: 1.0,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 4,
            freq_hz: 2_000,
            q: 1.3,
            gain_db: 1.3,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 5,
            freq_hz: 4_500,
            q: 1.2,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 6,
            freq_hz: 8_000,
            q: 1.0,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 7,
            freq_hz: 12_000,
            q: 0.9,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        },
    ];
    let applied_pg = writer_ctrl
        .apply_peq_bands_with_pre_gain(&community_8, 48_000.0, Some(-1.3), true)
        .await
        .unwrap();
    assert!((applied_pg - (-1.3)).abs() < 0.05);

    // 模拟重启软件：全新 StudioState + 新 Mm3aController 挂载同一硬件传输
    let restarted_ctrl = Arc::new(Mm3aController::with_timing(
        Some(usb_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&restarted_ctrl)),
        None,
        unique_temp_dir("w97-usb-peq-readback"),
    );

    let first_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(first_snap.connected);
    assert_eq!(first_snap.eq_preset, EqPreset::CustomPeq);
    assert!((first_snap.pre_gain_db - (-1.3)).abs() < 0.05);
    assert_eq!(first_snap.peq_bands.len(), 8);
    assert_eq!(first_snap.peq_bands[1].freq_hz, 150);
    assert!((first_snap.peq_bands[1].gain_db - (-2.5)).abs() < 0.05);
    assert!((first_snap.peq_bands[4].gain_db - 1.3).abs() < 0.05);

    // 3. 正常重复刷新（轮询）严禁重复读取 HID 0x09（零额外总线往返）
    let peq_reads_after_hydrate = usb_mock
        .hid_tx_log()
        .iter()
        .filter(|f| {
            f[1] == mm3a_protocol::constants::HID_OP_READ && f[2] == HidCommand::PeqBand.as_u8()
        })
        .count();
    let _ = state.refresh_snapshot_async().await.unwrap();
    let _ = state.refresh_snapshot_async().await.unwrap();
    let peq_reads_after_polling = usb_mock
        .hid_tx_log()
        .iter()
        .filter(|f| {
            f[1] == mm3a_protocol::constants::HID_OP_READ && f[2] == HidCommand::PeqBand.as_u8()
        })
        .count();
    assert_eq!(
        peq_reads_after_polling, peq_reads_after_hydrate,
        "已水合后的常规轮询严禁重复读取 8/18 段 HID 0x09"
    );

    // 4. Bug B：真实硬件切换 Monitor/Music/Cinema/Game 绝不污染 peq_bands 与 pre_gain_db；
    //    切回 CustomPeq 时主动回读最新硬件自定义曲线。
    let after_cinema = state.set_eq_preset_async(EqPreset::Cinema).await.unwrap();
    assert_eq!(after_cinema.eq_preset, EqPreset::Cinema);
    assert_eq!(after_cinema.peq_bands.len(), 8);
    assert!((after_cinema.peq_bands[1].gain_db - (-2.5)).abs() < 0.05);
    assert!((after_cinema.pre_gain_db - (-1.3)).abs() < 0.05);

    // 外部工具修改了硬件第 0 段增益后，用户从 Cinema 切回 CustomPeq 必须读回最新曲线
    let mut updated_8 = community_8.clone();
    updated_8[0].gain_db = -3.5;
    let _ = writer_ctrl
        .apply_peq_bands_with_pre_gain(&updated_8, 48_000.0, Some(-1.8), false)
        .await
        .unwrap();
    let back_to_custom = state
        .set_eq_preset_async(EqPreset::CustomPeq)
        .await
        .unwrap();
    assert_eq!(back_to_custom.eq_preset, EqPreset::CustomPeq);
    assert!((back_to_custom.peq_bands[0].gain_db - (-3.5)).abs() < 0.05);
    assert!((back_to_custom.pre_gain_db - (-1.8)).abs() < 0.05);

    // 5. 断连重置 peq_bands_hydrated，重连后再次从硬件完整回读
    restarted_ctrl.detach_hid().await;
    let offline = state.refresh_snapshot_async().await.unwrap();
    assert!(!offline.connected);
    assert!(!state.is_peq_bands_hydrated());

    restarted_ctrl.attach_hid(usb_mock.clone()).await;
    let reconnected = state.refresh_snapshot_async().await.unwrap();
    assert!(reconnected.connected);
    assert!(state.is_peq_bands_hydrated());
    assert!((reconnected.peq_bands[0].gain_db - (-3.5)).abs() < 0.05);

    // 6. 纯 BLE GATT 18 段回读（保留启用到第 12 段、裁掉 12..=17 尾部 Off）
    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ble_ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble_mock.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let _ = ble_ctrl.probe_capabilities().await.unwrap();
    let mut ble_bands_12: Vec<PeqBand> = (0..12_u8)
        .map(|i| PeqBand {
            index: i,
            freq_hz: 50 + u16::from(i) * 150,
            q: 1.4,
            gain_db: if i == 11 { -2.2 } else { 0.0 },
            filter_type: FilterType::Peaking,
        })
        .collect();
    ble_bands_12[9].gain_db = 1.5;
    let _ = ble_ctrl
        .apply_peq_bands_with_pre_gain(&ble_bands_12, 48_000.0, Some(-1.6), true)
        .await
        .unwrap();

    let ble_state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::new(Mm3aController::with_timing(
            None,
            Some(ble_mock),
            ControllerTiming::fast_for_tests(),
        ))),
        None,
        unique_temp_dir("w97-ble-peq-readback"),
    );
    let ble_snap = ble_state.refresh_snapshot_async().await.unwrap();
    assert!(ble_snap.connected);
    assert_eq!(ble_snap.peq_bands.len(), 12);
    assert!((ble_snap.peq_bands[9].gain_db - 1.5).abs() < 0.05);
    assert!((ble_snap.peq_bands[11].gain_db - (-2.2)).abs() < 0.05);

    // 7. 预览模式仍保留 preset_gains 合成演示行为
    let preview_state = StudioState::with_track_and_store(
        FirmwareTrack::V2Full,
        Arc::new(InMemoryPreferenceStore::default()),
    );
    let preview_music = preview_state
        .set_eq_preset_async(EqPreset::Music)
        .await
        .unwrap();
    assert_eq!(preview_music.eq_preset, EqPreset::Music);
    assert!((preview_music.peq_bands[0].gain_db - 1.2).abs() < 1e-4);
}
