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
        .filter(|b| {
            b.filter_type != mm3a_protocol::FilterType::Off
                && !(b.filter_type == mm3a_protocol::FilterType::Peaking
                    && b.freq_hz == 1_000
                    && (b.q - 0.75).abs() < 1e-6
                    && b.gain_db == 0.0)
        })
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
    // 勘误 E-20：共享槽位 0..7 禁用 `Off`，空槽以安全直通 Peaking (1000 Hz / Q 0.75 / 0 dB) 导出与回读。
    assert_eq!(reparsed.active_band_count, 8);
    assert!(reparsed.safe_pre_gain_db <= 0.0);
    assert_eq!(reparsed.bands[0].freq_hz, 80);
    assert_eq!(reparsed.bands[1].filter_type, FilterType::HighShelf);
    for slot in &reparsed.bands[2..8] {
        assert_eq!(slot.filter_type, FilterType::Peaking);
        assert_eq!(slot.freq_hz, 1_000);
        assert!((slot.q - 0.75).abs() < 1e-6);
        assert_eq!(slot.gain_db, 0.0);
    }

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

fn sample_community_8_bands() -> Vec<PeqBand> {
    const SPECS: [(u16, f32, f32); 8] = [
        (62, 1.2, -2.0),
        (150, 1.5, -2.5),
        (300, 1.1, -1.0),
        (800, 1.0, 0.0),
        (2_000, 1.3, 1.3),
        (4_500, 1.2, 0.0),
        (8_000, 1.0, 0.0),
        (12_000, 0.9, 0.0),
    ];
    SPECS
        .iter()
        .enumerate()
        .map(|(i, &(freq_hz, q, gain_db))| PeqBand {
            index: u8::try_from(i).unwrap_or(0),
            freq_hz,
            q,
            gain_db,
            filter_type: FilterType::Peaking,
        })
        .collect()
}

async fn assert_ble_18_band_readback_and_preview() {
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::InMemoryMockTransport;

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
    assert!(ble_snap.connected && ble_snap.peq_bands.len() == 12);
    assert!((ble_snap.peq_bands[9].gain_db - 1.5).abs() < 0.05);
    assert!((ble_snap.peq_bands[11].gain_db - (-2.2)).abs() < 0.05);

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

#[tokio::test]
async fn hardware_peq_readback_normalization_hydration_and_preset_isolation() {
    use crate::snapshot::normalize_display_peq_bands;
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_protocol::HidCommand;
    use mm3a_transport::InMemoryMockTransport;

    let mut bands_18: Vec<PeqBand> = (0..8_u8)
        .map(|i| PeqBand {
            index: i,
            freq_hz: 62 + u16::from(i) * 100,
            q: 1.2,
            gain_db: if i == 1 { -2.4 } else { 1.3 },
            filter_type: FilterType::Peaking,
        })
        .chain((8..18_u8).map(PeqBand::off))
        .collect();
    let trimmed_8 = normalize_display_peq_bands(bands_18.clone());
    assert_eq!(trimmed_8.len(), 8);
    assert!((trimmed_8[1].gain_db - (-2.4)).abs() < 1e-4);
    bands_18[11] = PeqBand {
        index: 11,
        freq_hz: 3_200,
        q: 1.8,
        gain_db: -1.5,
        filter_type: FilterType::Peaking,
    };
    let trimmed_12 = normalize_display_peq_bands(bands_18);
    assert_eq!(trimmed_12.len(), 12);
    assert_eq!(trimmed_12[11].freq_hz, 3_200);

    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let writer_ctrl = Mm3aController::with_timing(
        Some(usb_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    let _ = writer_ctrl.probe_capabilities().await.unwrap();
    let community_8 = sample_community_8_bands();
    let applied_pg = writer_ctrl
        .apply_peq_bands_with_pre_gain(&community_8, 48_000.0, Some(-1.3), true)
        .await
        .unwrap();
    assert!((applied_pg - (-1.3)).abs() < 0.05);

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
    assert!(first_snap.connected && first_snap.eq_preset == EqPreset::CustomPeq);
    assert!((first_snap.pre_gain_db - (-1.3)).abs() < 0.05 && first_snap.peq_bands.len() == 8);
    assert_eq!(first_snap.peq_bands[1].freq_hz, 150);

    let count_peq_reads = || {
        usb_mock
            .hid_tx_log()
            .iter()
            .filter(|f| {
                f[1] == mm3a_protocol::constants::HID_OP_READ && f[2] == HidCommand::PeqBand.as_u8()
            })
            .count()
    };
    let reads_before = count_peq_reads();
    let _ = state.refresh_snapshot_async().await.unwrap();
    let _ = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(
        count_peq_reads(),
        reads_before,
        "已水合后的常规轮询严禁重复读取 8/18 段 HID 0x09"
    );

    let after_cinema = state.set_eq_preset_async(EqPreset::Cinema).await.unwrap();
    assert_eq!(after_cinema.eq_preset, EqPreset::Cinema);
    assert!((after_cinema.peq_bands[1].gain_db - (-2.5)).abs() < 0.05);
    let mut updated_8 = community_8;
    updated_8[0].gain_db = -3.5;
    let _ = writer_ctrl
        .apply_peq_bands_with_pre_gain(&updated_8, 48_000.0, Some(-1.8), false)
        .await
        .unwrap();
    let back_to_custom = state
        .set_eq_preset_async(EqPreset::CustomPeq)
        .await
        .unwrap();
    assert!((back_to_custom.peq_bands[0].gain_db - (-3.5)).abs() < 0.05);
    assert!((back_to_custom.pre_gain_db - (-1.8)).abs() < 0.05);

    restarted_ctrl.detach_hid().await;
    assert!(
        !state.refresh_snapshot_async().await.unwrap().connected && !state.is_peq_bands_hydrated()
    );
    restarted_ctrl.attach_hid(usb_mock).await;
    let reconnected = state.refresh_snapshot_async().await.unwrap();
    assert!(reconnected.connected && state.is_peq_bands_hydrated());
    assert!((reconnected.peq_bands[0].gain_db - (-3.5)).abs() < 0.05);

    assert_ble_18_band_readback_and_preview().await;
}

#[tokio::test]
async fn control_write_epoch_prevents_stale_readback_overwrite() {
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::InMemoryMockTransport;

    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(usb_mock),
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        unique_temp_dir("w112b-control-write-epoch"),
    );

    let initial = state.refresh_snapshot_async().await.unwrap();
    assert!(initial.connected);

    // 捕获回读代际后模拟用户并发写入了新的 Monitor 预设与 PEQ 曲线
    let epoch_before = state.control_write_epoch();
    let new_bands = default_peq_bands()
        .into_iter()
        .enumerate()
        .map(|(idx, mut b)| {
            if idx == 0 {
                b.gain_db = 4.0;
            }
            b
        })
        .collect::<Vec<_>>();
    let after_write = state
        .apply_peq_bands_async(new_bands, -2.5, false)
        .await
        .unwrap();
    assert!(state.control_write_epoch() > epoch_before);
    assert_eq!(after_write.eq_preset, EqPreset::CustomPeq);
    assert!((after_write.peq_bands[0].gain_db - 4.0).abs() < 0.05);

    // 过时回读到达时必须被 control_write_epoch 拦下，严禁覆写新编辑曲线与预设
    let stale_bands = default_peq_bands();
    let after_stale = state
        .apply_hardware_eq_preset_for_test(
            EqPreset::Monitor,
            Some(stale_bands),
            Some(0.0),
            epoch_before,
        )
        .unwrap();
    assert_eq!(after_stale.eq_preset, EqPreset::CustomPeq);
    assert!((after_stale.peq_bands[0].gain_db - 4.0).abs() < 0.05);
    assert!((after_stale.pre_gain_db - after_write.pre_gain_db).abs() < 0.05);

    // 使用当前最新代际时允许正常写回
    let latest_epoch = state.control_write_epoch();
    let updated = state
        .apply_hardware_eq_preset_for_test(EqPreset::Monitor, None, None, latest_epoch)
        .unwrap();
    assert_eq!(updated.eq_preset, EqPreset::Monitor);
}
