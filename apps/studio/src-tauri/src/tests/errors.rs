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

fn assert_core_error_reasons() {
    let cases = [
        (CoreError::HidNotConnected, "hid_not_connected"),
        (CoreError::BleNotConnected, "ble_not_connected"),
        (CoreError::NoTransportConnected, "no_transport"),
        (
            CoreError::StaleGeneration {
                expected: 1,
                current: 2,
            },
            "stale_generation",
        ),
        (
            CoreError::HidCommandCollision {
                expected: 0x09,
                actual: 0x23,
            },
            "hid_command_collision",
        ),
        (
            CoreError::ReadbackVerificationFailed {
                field: "pre_gain",
                expected: "-3.0".to_owned(),
                actual: "0.0".to_owned(),
            },
            "readback_mismatch",
        ),
        (
            CoreError::BleResponseTimeout {
                operation: "F5_READ",
                timeout_ms: 3_000,
            },
            "ble_timeout",
        ),
        (
            CoreError::UnsupportedByFirmwareTrack {
                feature: "lr_reverse_persistent",
                required: FirmwareTrack::V2Lite,
                current: FirmwareTrack::Stock125,
            },
            "lr_reverse_persistent",
        ),
        (
            CoreError::UnsupportedByFirmwareTrack {
                feature: "lr_reverse_temporary (纯 BLE GAIA F30 仅支持持久模式，临时模式需 USB HID 0x30)",
                required: FirmwareTrack::V2Full,
                current: FirmwareTrack::V2Full,
            },
            "lr_reverse_temporary_requires_usb",
        ),
    ];
    for (err, expected) in cases {
        assert_eq!(error_reason(&CommandError::from(err)), Some(expected));
    }
}

#[test]
fn crate_error_conversions_populate_machine_readable_reasons() {
    assert_core_error_reasons();
    let fot_cases = [
        (
            FotError::MislabeledQualcommImage { size: 1_701_412 },
            "mislabeled_qualcomm_e10",
        ),
        (
            FotError::InvalidSize {
                actual: 128,
                expected: 857_088,
            },
            "invalid_size",
        ),
        (
            FotError::InvalidMagic {
                actual: [0, 1, 2, 3],
            },
            "invalid_magic",
        ),
        (
            FotError::InvalidProductId {
                actual: 0xDEAD_BEEF,
                expected: 0xC6A3_A868,
            },
            "invalid_product_id",
        ),
        (
            FotError::HeaderCrcMismatch {
                stored: 1,
                calculated: 2,
            },
            "crc_mismatch",
        ),
        (
            FotError::RejectedByManifest {
                version: "1.2.2".to_owned(),
                reason: "mislabeled".to_owned(),
            },
            "manifest_rejected",
        ),
    ];
    for (err, expected) in fot_cases {
        assert_eq!(error_reason(&CommandError::from(err)), Some(expected));
    }
    let ota_cases = [
        (OtaError::UsbCableStillConnected, "usb_still_connected"),
        (
            OtaError::NotInBluetoothMode {
                actual: InputSource::Aux,
            },
            "not_in_bluetooth_mode",
        ),
        (OtaError::AcPowerUnstable, "ota_preflight_failed"),
    ];
    for (err, expected) in ota_cases {
        assert_eq!(error_reason(&CommandError::from(err)), Some(expected));
    }
    assert_eq!(
        error_reason(&CommandError::from(
            ProtocolError::PositivePreGainForbidden { db: 1.5 }
        )),
        Some("pre_gain_out_of_range")
    );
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
