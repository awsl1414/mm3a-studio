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
    let f1 = apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::OtaWrongAckSeq {
            block_index: 5,
            wrong_seq: None,
        },
    )
    .await
    .unwrap();
    assert!(f1.applied);
    let f2 = apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::BleGaiaTimeout { enabled: true },
    )
    .await
    .unwrap();
    assert!(f2.applied);
    let f3 = apply_mock_fault(
        &state,
        DevInjectMockFaultRequest::PushStaleHidReport {
            cmd: None,
            count: Some(3),
        },
    )
    .await
    .unwrap();
    assert!(f3.applied);
    let f4 = apply_mock_fault(&state, DevInjectMockFaultRequest::NegotiatedMtu { mtu: 23 })
        .await
        .unwrap();
    assert!(f4.applied);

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
    let dev_conf_raw = include_str!("../../tauri.dev.conf.json");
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
