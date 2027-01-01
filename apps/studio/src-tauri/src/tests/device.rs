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
    // Stock125 下 lr_reverse 如实透出 TemporaryOnly，V2Lite 下如实透出 PersistentOnly
    let stock_table = switch_policy_table_for_track(FirmwareTrack::Stock125);
    let stock_lr = stock_table
        .iter()
        .find(|e| e.id == SwitchControlId::LrReverse)
        .unwrap();
    assert_eq!(stock_lr.policy, SwitchPersistencePolicy::TemporaryOnly);
    assert_eq!(stock_lr.default_mode, SwitchPersistenceMode::Temporary);

    let lite_table = switch_policy_table_for_track(FirmwareTrack::V2Lite);
    let lite_lr = lite_table
        .iter()
        .find(|e| e.id == SwitchControlId::LrReverse)
        .unwrap();
    assert_eq!(lite_lr.policy, SwitchPersistencePolicy::PersistentOnly);

    // 1. V2Full 相对步进与静音翻转（delta < 0 绝不误取消静音）
    let full = StudioState::with_track(FirmwareTrack::V2Full);
    let initial = full.snapshot().unwrap().master_volume;
    let stepped_up = full.step_master_volume_async(5, true).await.unwrap();
    assert_eq!(stepped_up.master_volume, (initial + 5).min(100));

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

#[tokio::test]
async fn dynamic_master_volume_enforces_100_fine_and_16_legacy_ceilings() {
    let fine = StudioState::with_track(FirmwareTrack::V2Full);
    assert_eq!(fine.snapshot().unwrap().master_volume_max, 100);
    let at_80 = fine.set_master_volume_async(80, false).await.unwrap();
    assert_eq!(at_80.master_volume, 80);
    assert!((at_80.volume_db - (-10.0)).abs() < 1e-5);
    assert_eq!(
        fine.set_master_volume_async(101, false)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgs
    );
    assert_eq!(
        fine.step_master_volume_async(101, true)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgs
    );

    // 真实控制器下挂载旧版 16 档 Mock 固件时，动态收紧上限至 16 且使用 -45..0 dB
    let legacy_mock = Arc::new(
        mm3a_transport::InMemoryMockTransport::new(FirmwareTrack::V2Full).with_master_vol_max(16),
    );
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(legacy_mock),
        None,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let legacy_state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        unique_temp_dir("legacy-16-vol"),
    );
    let snap = legacy_state.refresh_snapshot_async().await.unwrap();
    assert_eq!(snap.master_volume_max, 16);
    assert_eq!(snap.capabilities.master_vol_max, 16);
    let at_8 = legacy_state
        .set_master_volume_async(8, false)
        .await
        .unwrap();
    assert!((at_8.volume_db - (-22.5)).abs() < 1e-5);
    assert_eq!(
        legacy_state
            .set_master_volume_async(17, false)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgs
    );
}

async fn assert_wave2_ble_and_lite_guards() {
    use crate::dto::{SwitchActionPayload, SwitchPersistenceRequest};
    use crate::switch_policy::SwitchPersistenceMode;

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
    assert_eq!(
        ble_state
            .refresh_snapshot_async()
            .await
            .unwrap()
            .sleep
            .timeout_sec,
        720
    );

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
async fn wave2_hardware_wiring_covers_d04_d05_d09_d10_and_d11() {
    use crate::dto::{SwitchActionPayload, SwitchPersistenceRequest};
    use crate::switch_policy::SwitchPersistenceMode;

    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Debug,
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
        unique_temp_dir("wave2-wiring-debug"),
    );
    let _ = state.refresh_snapshot_async().await.unwrap();

    let muted = state.toggle_mute_async().await.unwrap();
    assert!(muted.muted);
    let stepped_down = state.step_master_volume_async(-1, true).await.unwrap();
    assert_eq!(
        stepped_down.master_volume,
        muted.master_volume.saturating_sub(1)
    );
    assert!(
        stepped_down.muted,
        "delta < 0 必须保持静音态，严禁误取消静音"
    );
    assert!(!state.step_master_volume_async(2, true).await.unwrap().muted);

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
    assert!(off_set.sleep.off_timer_enabled && off_set.sleep.off_timer_minutes == 25);

    for action in [
        SwitchActionPayload::LrReverse { reversed: true },
        SwitchActionPayload::BtGameMode { enabled: true },
    ] {
        let _ = state
            .set_switch_with_persistence_async(&SwitchPersistenceRequest {
                action,
                persistence: Some(SwitchPersistenceMode::Temporary),
            })
            .await
            .unwrap();
    }
    let snap = state.snapshot().unwrap();
    assert!(snap.lr_reverse && snap.bt_game_mode);

    let ram = state.read_debug_ram_snapshot_async().await.unwrap();
    assert!(ram.ring_log_head.is_some() && ram.ring_log_hex.is_some());
    assert_eq!(ram.ring_log_events.as_ref().map(Vec::len), Some(5));
    let regions = ram
        .regions_raw_hex
        .as_ref()
        .expect("必须包含真实 HID 0x3E 各区 raw_hex");
    assert_eq!(
        regions.get("v2_cfg_ram").map(String::as_str),
        Some(ram.nvram_page0_hex.as_str())
    );

    assert_wave2_ble_and_lite_guards().await;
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

#[cfg(unix)]
#[tokio::test]
async fn daemon_temporary_volume_write_applies_authoritative_rpc_response() {
    let tmp_dir = unique_temp_dir("daemon-temp-vol-authoritative");
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let sock_guard = ShortUdsPath::new("tv");
    let sock_path = sock_guard.path().to_path_buf();

    let transport = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    ));
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        Some(transport.clone()),
        Some(transport.clone()),
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let (backend, shutdown_tx, server_task) = spawn_test_daemon_uds(sock_path.clone(), ctrl).await;

    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        None,
        Some(backend),
        tmp_dir.join("out"),
    );

    let initial = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(initial.master_volume_max, 100);

    // 静音后执行临时绝对音量写入（persist=false），权威回包应回填 volume / muted / maxVolume 且零 NVRAM 落盘
    let muted = state.toggle_mute_async().await.unwrap();
    assert!(muted.muted);

    let after_temp = state.set_master_volume_async(42, false).await.unwrap();
    assert_eq!(after_temp.master_volume, 42);
    assert_eq!(after_temp.master_volume_max, 100);
    assert!(!after_temp.muted);
    assert_eq!(transport.nvram_master_vol(), None);

    // 音量写 0（persist=false）后应回填权威静音/档位
    let after_zero = state.set_master_volume_async(0, false).await.unwrap();
    assert_eq!(after_zero.master_volume, 0);
    assert_eq!(after_zero.master_volume_max, 100);
    assert_eq!(transport.nvram_master_vol(), None);

    let _ = shutdown_tx.send(true);
    let _ = server_task.await;
    let _ = std::fs::remove_file(&sock_path);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
