use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mm3a_core::{CoreError, OtaError, StudioLocale, StudioTheme};
use mm3a_fot::FotError;
use mm3a_protocol::{
    DeviceCapabilities, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig, PeqBand,
    ProtocolError, SleepConfig,
};
use serde::{Deserialize, Serialize};

use crate::error::{CommandError, ErrorCode};
use crate::prefs_store::FilePreferenceStore;
use crate::state::{
    StudioSnapshotDto, StudioState, VisualPreferencesDto, default_peq_bands, volume_step_to_db,
};
#[cfg(desktop)]
use crate::tray::{POPOVER_BLUR_DEBOUNCE, PopoverAction, PopoverToggleTracker, tray_strings};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StudioContractFixture {
    schema_version: String,
    sample_snapshot: StudioSnapshotDto,
    stock_capabilities: DeviceCapabilities,
    v2_lite_capabilities: DeviceCapabilities,
    v2_full_capabilities: DeviceCapabilities,
    v2_debug_capabilities: DeviceCapabilities,
    sample_errors: Vec<CommandError>,
    sample_preferences: VisualPreferencesDto,
}

fn canonical_contract_fixture() -> StudioContractFixture {
    StudioContractFixture {
        schema_version: "1.0.0".to_owned(),
        sample_snapshot: StudioSnapshotDto::canonical_contract_sample(),
        stock_capabilities: DeviceCapabilities::for_track(FirmwareTrack::Stock125),
        v2_lite_capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Lite),
        v2_full_capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Full),
        v2_debug_capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Debug),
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
        ],
        sample_preferences: VisualPreferencesDto {
            theme: StudioTheme::StarlightMonitor,
            locale: StudioLocale::ZhCn,
            overdrive_unlocked: false,
            pure_monitor_mode: false,
            minimize_to_tray: true,
            launch_at_login: false,
            auto_reconnect_on_wake: true,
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
        .set_led_state(LedConfig {
            custom_rgb_enabled: true,
            brightness: 120,
            r: 255,
            g: 100,
            b: 50,
            persist: true,
        })
        .unwrap_err();
    assert_eq!(rgb_err.code, ErrorCode::UnsupportedCapability);

    // 原厂 1.2.5 支持简单 LED 熄屏（HID 0x28）与 BLE F30 左右互换。
    let blackout_ok = state
        .set_led_state(LedConfig {
            custom_rgb_enabled: false,
            brightness: 0,
            r: 255,
            g: 255,
            b: 255,
            persist: false,
        })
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
    assert!(lite.set_master_volume(8).is_ok());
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

    // 缺失频段必须拒绝。
    let short_err = state
        .apply_peq_bands(bands[..7].to_vec(), -2.5, true)
        .unwrap_err();
    assert_eq!(short_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&short_err), Some("peq_band_count_invalid"));

    // 重复索引必须拒绝。
    let mut dup = bands.clone();
    dup[2].index = 1;
    let dup_err = state.apply_peq_bands(dup, -2.5, true).unwrap_err();
    assert_eq!(dup_err.code, ErrorCode::InvalidArgs);
    assert_eq!(error_reason(&dup_err), Some("peq_band_index_duplicate"));

    // 合法 8 段 + 合法负余量原子生效。
    let ok = state.apply_peq_bands(bands, -2.5, true).unwrap();
    assert_eq!(ok.eq_preset, EqPreset::CustomPeq);
    assert!((ok.pre_gain_db - (-2.5)).abs() < 1e-4);
    assert_eq!(ok.peq_bands[4].filter_type, FilterType::HighShelf);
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
                theme: StudioTheme::SakuraSky,
                locale: StudioLocale::EnUs,
                overdrive_unlocked: false,
                pure_monitor_mode: true,
                minimize_to_tray: false,
                launch_at_login: true,
                auto_reconnect_on_wake: false,
            })
            .unwrap();
        assert_eq!(saved.locale, StudioLocale::EnUs);
        assert_eq!(saved.theme, StudioTheme::SakuraSky);
    }

    // 模拟应用重启：新建 StudioState 挂载同一磁盘文件，应恢复 en-US 与 SakuraSky，而非被默认值覆盖。
    {
        let store = Arc::new(FilePreferenceStore::new(prefs_path.clone()));
        let reloaded = StudioState::with_track_and_store(FirmwareTrack::V2Full, store);
        let snap = reloaded.snapshot().unwrap();
        assert_eq!(reloaded.locale(), StudioLocale::EnUs);
        assert_eq!(snap.preferences.locale, StudioLocale::EnUs);
        assert_eq!(snap.preferences.theme, StudioTheme::SakuraSky);
        assert!(snap.preferences.pure_monitor_mode);
        assert!(!snap.preferences.minimize_to_tray);
        assert!(snap.preferences.launch_at_login);
        assert!(!snap.preferences.auto_reconnect_on_wake);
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
}

#[test]
fn state_validation_errors_populate_machine_readable_reasons() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);

    assert_eq!(
        error_reason(
            &state
                .set_peq_band(PeqBand {
                    index: 9,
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
        zh.open_main_label,
        zh.quit_label,
        zh.tooltip,
        zh.main_window_title,
        zh.popover_window_title,
    ] {
        assert_ne!(text.trim(), "");
    }

    for text in [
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
// M2 宿主 Fail-Closed、真实核心/社区/离线 `.fot` 与 20 项冻结 IPC 契约测试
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
            .set_master_volume_async(8)
            .await
            .unwrap_err()
            .code,
        ErrorCode::DeviceNotFound
    );

    // 挂载不可达 daemon 端点时，硬件写命令返回 DAEMON_UNAVAILABLE，get_studio_snapshot 保持 Fail-Closed 离线态。
    let unreachable_daemon = mm3a_daemon::DaemonRpcBackend::new(
        unique_temp_dir("missing-sock").join("nonexistent.sock"),
        "mm3a-studio-test",
    );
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
    assert_eq!(snap.transport_mode, "usb_hid");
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
            measurement_text: measurement,
            target_curve: AutoEqTargetCurve::Hifi,
            max_boost_db: 6.0,
            sample_rate_hz: Some(48_000),
        })
        .unwrap();
    assert_eq!(solved.bands.len(), 8);
    assert_eq!(solved.point_count, 10);
    assert_eq!(solved.target_curve, AutoEqTargetCurve::Hifi);
    assert!(solved.recommended_pre_gain_db <= 0.0);
    assert!(solved.rms_error_after_db <= solved.rms_error_before_db);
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

    let session = state.get_community_session().unwrap();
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

    // 4. 合法合成基线 `.fot` 构建 v2-full + XRES 静音包并回读校验
    let baseline_path = tmp_dir.join("MM3A-1.2.5.fot");
    std::fs::write(&baseline_path, build_synthetic_stock_fot_for_tests()).unwrap();

    let built = state
        .build_offline_patch_fot(&BuildPatchFotRequest {
            profile: PatchProfileId::V2Full,
            baseline_fot_path: baseline_path.display().to_string(),
            xres_silent_pack: true,
        })
        .unwrap();
    assert!(built.valid);
    assert!(built.magic_valid);
    assert!(built.crc_valid);
    assert!(built.xres_silent_pack);
    assert_eq!(built.size_bytes, mm3a_fot::FOT_SIZE);
    assert_eq!(built.boot_tag, "QUEN");
    assert_eq!(built.rom_product_id, "0xC6A3A868");

    let inspected = state.inspect_fot_file(&built.path).unwrap();
    assert!(inspected.valid);
    assert!(inspected.xres_silent_pack);
    assert_eq!(inspected.sha256, built.sha256);

    // 5. 离线未连接下预检必须 Fail-Closed (`ready == false`)
    let preflight = state.run_ota_preflight(&built.path).await.unwrap();
    assert!(!preflight.ready);
    assert!(preflight.fot_verified);
    assert!(!preflight.ble_connected);

    // 6. 5 项安全清单缺任一项立即拒绝并返回 OTA_PREFLIGHT_FAILED
    for missing_idx in 0..5 {
        let mut checklist = vec![true; 5];
        checklist[missing_idx] = false;
        let err = state
            .start_ble_ff15_ota(&StartBleOtaRequest {
                fot_path: built.path.clone(),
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
            fot_path: built.path.clone(),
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
    assert_eq!(written.reg_hex, "0x01");
    assert_eq!(written.value_hex, "0x12");

    let ram = state.read_debug_ram_snapshot_async().await.unwrap();
    assert_eq!(ram.firmware_track, FirmwareTrack::V2Debug);
    assert_ne!(ram.nvram_page0_hex, "");
    assert!(ram.v2_cfg_crc8_hex.starts_with("0x"));
    assert_eq!(ram.registers.len(), 1);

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
