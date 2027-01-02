//! 从原 `lib.rs` 大体量测试拆分的高内聚回归测试集（零 `too_many_lines`）。

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use mm3a_protocol::constants::{
    GAIA_ERR_INVALID_PARAMETER, GAIA_ERR_NOT_SUPPORTED, V2_DBG_EVT_I2C_WRITE, V2_DBG_EVT_PEEK,
};
use mm3a_protocol::{
    EqPreset, FilterType, FirmwareTrack, GaiaFeature, HidCommand, InputSource, LedConfig, LedMode,
    MuteAction, PeqBand, PersistenceMode, ProtocolError, V2_FLAG_USB_KEEPALIVE, VolumeCommand,
    gaia_ops,
};
use mm3a_transport::{
    BleDeviceIdentity, BleTransport, BoxFuture, InMemoryMockTransport, TransportError,
};
use tokio::time::Instant;

use crate::*;

#[tokio::test]
async fn pure_ble_v21_commands_route_via_f31() {
    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ble_ctrl = Mm3aController::with_timing(
        None,
        Some(ble_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ble_ctrl.probe_capabilities().await.unwrap();

    let vu = ble_ctrl.read_vu_telemetry().await.unwrap();
    assert_eq!(vu.sample_rate_hz, Some(96_000));
    assert_eq!(vu.bt_codec, Some(5));

    let (l, r) = ble_ctrl
        .set_lr_balance_with_persistence(-1.5, -0.5, PersistenceMode::Persistent)
        .await
        .unwrap();
    assert!((l - (-1.5)).abs() < 1e-4);
    assert!((r - (-0.5)).abs() < 1e-4);
    assert_eq!(ble_ctrl.read_lr_balance().await.unwrap(), (l, r));

    assert!(ble_ctrl.set_mono_downmix(true).await.unwrap());
    let (gm_on, lat_ms) = ble_ctrl
        .set_bt_game_mode_with_persistence(true, PersistenceMode::Temporary)
        .await
        .unwrap();
    assert!(gm_on);
    assert_eq!(lat_ms, 60);

    // 非蓝牙背景态（当前为 USB）下，Guard v2 必须拒绝 F31 op 0x0C/0x0D/0x0E（ATT 0x08）
    assert!(
        ble_ctrl
            .bt_enter_pairing()
            .await
            .unwrap_err()
            .is_ble_guard_non_bt_rejected()
    );
    assert!(
        ble_ctrl
            .bt_clear_pdl()
            .await
            .unwrap_err()
            .is_ble_guard_non_bt_rejected()
    );
    assert!(
        ble_ctrl
            .set_multipoint_labs_with_persistence(true, true, false, PersistenceMode::Persistent)
            .await
            .unwrap_err()
            .is_ble_guard_non_bt_rejected()
    );

    // 切回蓝牙输入源后，F31 op 0x0C/0x0D/0x0E 全部放行
    ble_ctrl
        .set_input_source(InputSource::Bluetooth)
        .await
        .unwrap();
    ble_ctrl.bt_enter_pairing().await.unwrap();
    ble_ctrl.bt_clear_pdl().await.unwrap();
    assert_eq!(ble_mock.bt_pairing_trigger_count(), 1);
    assert_eq!(ble_mock.bt_pdl_clear_count(), 1);

    let (mp_on, ldac_off) = ble_ctrl
        .set_multipoint_labs_with_persistence(true, true, true, PersistenceMode::Persistent)
        .await
        .unwrap();
    assert!(mp_on);
    assert!(ldac_off);
}

#[tokio::test]
async fn stock125_unsupported_feature_keys_are_ascii_snake_case() {
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl = Mm3aController::with_timing(
        Some(stock_mock.clone()),
        Some(stock_mock),
        ControllerTiming::fast_for_tests(),
    );
    stock_ctrl.probe_capabilities().await.unwrap();

    let expected_keys: Vec<(&str, CoreError)> = vec![
        (
            "input_source",
            stock_ctrl
                .set_input_source(InputSource::Usb)
                .await
                .unwrap_err(),
        ),
        (
            "status_snapshot",
            stock_ctrl.read_v2_snapshot("1.2.5").await.unwrap_err(),
        ),
        (
            "vu_telemetry",
            stock_ctrl.read_vu_telemetry().await.unwrap_err(),
        ),
        (
            "boot_config",
            stock_ctrl.read_boot_config().await.unwrap_err(),
        ),
        (
            "led_rgb",
            stock_ctrl
                .set_led_config(&LedConfig::default())
                .await
                .unwrap_err(),
        ),
        (
            "auto_sleep",
            stock_ctrl.set_auto_sleep(true).await.unwrap_err(),
        ),
        (
            "auto_sleep",
            stock_ctrl.set_sleep_timeout(600).await.unwrap_err(),
        ),
        (
            "lr_balance",
            stock_ctrl
                .set_lr_balance(-1.0, 0.0, true)
                .await
                .unwrap_err(),
        ),
        (
            "mono_downmix",
            stock_ctrl.set_mono_downmix(true).await.unwrap_err(),
        ),
        (
            "bt_game_mode",
            stock_ctrl.set_bt_game_mode(true).await.unwrap_err(),
        ),
        (
            "bt_advanced_ctrl",
            stock_ctrl.bt_enter_pairing().await.unwrap_err(),
        ),
        (
            "bt_multipoint_labs",
            stock_ctrl
                .set_multipoint_labs(true, true, true)
                .await
                .unwrap_err(),
        ),
        (
            "debug_ram_snapshot",
            stock_ctrl.debug_ram_snapshot(&[]).await.unwrap_err(),
        ),
    ];
    for (expected_key, err) in expected_keys {
        match err {
            CoreError::UnsupportedByFirmwareTrack { feature, .. } => {
                assert_eq!(feature, expected_key);
                assert!(
                    feature
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                    "feature 键必须是稳定 ASCII snake_case：{feature}"
                );
            }
            other => {
                panic!("期望 UnsupportedByFirmwareTrack({expected_key})，实际为 {other:?}")
            }
        }
    }
}

#[tokio::test]
async fn volume_commands_step_pre_gain_and_persistence_semantics() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    let caps = ctrl.probe_capabilities().await.unwrap();
    assert_eq!(caps.master_vol_max, 100);

    // 1. v2.2 精细主音量（0..=100）：相对步进钳位与 -100..=+100 边界
    assert_eq!(ctrl.step_master_volume(4, true).await.unwrap(), (14, false));
    assert_eq!(
        ctrl.step_master_volume(100, true).await.unwrap(),
        (100, false)
    );
    assert_eq!(
        ctrl.step_master_volume(-100, true).await.unwrap(),
        (0, false)
    );
    assert!(ctrl.step_master_volume(101, true).await.is_err());
    assert!(ctrl.step_master_volume(-101, true).await.is_err());
    assert!(ctrl.set_master_volume(101, None).await.is_err());

    assert_eq!(ctrl.toggle_mute().await.unwrap(), (0, true));
    assert_eq!(ctrl.step_master_volume(5, true).await.unwrap(), (5, false));

    // 零磨损临时写 LR 反转（nvram_write_count == 0）vs 持久写主音量（nvram_write_count == 1）
    ctrl.set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
        .await
        .unwrap();
    assert_eq!(mock.nvram_write_count(), 0);
    assert_eq!(
        ctrl.apply_volume_command(VolumeCommand::Absolute {
            level: 68,
            mute: MuteAction::Unmute,
            persistence: PersistenceMode::Persistent,
        })
        .await
        .unwrap(),
        (68, false)
    );
    assert_eq!(mock.nvram_write_count(), 1);
    let snap = ctrl.read_v2_snapshot("1.2.5-v2-full").await.unwrap();
    assert_eq!(snap.master_volume, 68);
    assert_eq!(snap.master_volume_max, 100);

    // 2. 旧版 v2.0/v2.1 16 档设备：必须按 live probe 约束在 0..=16 / -16..=+16，绝不放行 17。
    let legacy_mock =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_master_vol_max(16));
    let legacy_ctrl = Mm3aController::with_timing(
        Some(legacy_mock.clone()),
        Some(legacy_mock),
        ControllerTiming::fast_for_tests(),
    );
    let legacy_caps = legacy_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(legacy_caps.master_vol_max, 16);
    assert_eq!(
        legacy_ctrl.step_master_volume(16, true).await.unwrap(),
        (16, false)
    );
    assert_eq!(
        legacy_ctrl.step_master_volume(-16, true).await.unwrap(),
        (0, false)
    );
    assert!(legacy_ctrl.step_master_volume(17, true).await.is_err());
    assert!(legacy_ctrl.step_master_volume(-17, true).await.is_err());
    assert!(legacy_ctrl.set_master_volume(17, None).await.is_err());
    let legacy_snap = legacy_ctrl.read_v2_snapshot("1.2.5-v2-full").await.unwrap();
    assert_eq!(legacy_snap.master_volume_max, 16);

    // step_pre_gain_db 在 v2 上零磨损并严格钳位至 [-128.0, 0.0] dB
    let pg1 = ctrl
        .step_pre_gain_db(-3.5, PreGainWritePurpose::InteractiveVolume)
        .await
        .unwrap();
    assert!((pg1 - (-3.5)).abs() < 0.05);
    let pg2 = ctrl
        .step_pre_gain_db(10.0, PreGainWritePurpose::InteractiveVolume)
        .await
        .unwrap();
    assert!((pg2 - 0.0).abs() < 1e-4);

    // 原厂 Stock125 上 step_pre_gain_db (InteractiveVolume) 必须触发 FlashWearGuardBlocked
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl =
        Mm3aController::with_timing(Some(stock_mock), None, ControllerTiming::fast_for_tests());
    stock_ctrl.probe_capabilities().await.unwrap();
    assert!(matches!(
        stock_ctrl
            .step_pre_gain_db(-1.0, PreGainWritePurpose::InteractiveVolume)
            .await,
        Err(CoreError::FlashWearGuardBlocked { .. })
    ));
}

#[tokio::test]
async fn hid_0x3e_ram_snapshot_auto_arms_and_verifies_windows() {
    let dbg_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    let dbg_ctrl = Mm3aController::with_timing(
        Some(dbg_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    dbg_ctrl.probe_capabilities().await.unwrap();

    // 开机默认休眠：直接调用 ring_log / ram_peek 必须被拦截
    assert!(!dbg_ctrl.debug_agent_status().await.unwrap().armed);
    assert!(dbg_ctrl.debug_agent_ring_log().await.is_err());
    assert!(
        dbg_ctrl
            .debug_agent_ram_peek(0x0002_BBE0, 16)
            .await
            .is_err()
    );

    // debug_ram_snapshot 在 USB 下自动武装 HID 0x3E 并读取全部 5 个真实地址窗口 + rawHex
    let ram = dbg_ctrl.debug_ram_snapshot(&[]).await.unwrap();
    assert!(dbg_mock.debug_agent_armed());
    assert_eq!(ram.regions.len(), 5);
    let expected_windows = [
        (RamSnapshotRegion::V2CfgRam, 0x0002_BBE0_u32, 16_usize),
        (RamSnapshotRegion::SysState, 0x0004_E4EC_u32, 128_usize),
        (RamSnapshotRegion::VuMeters, 0x0001_4366_u32, 8_usize),
        (RamSnapshotRegion::BtTelemetry, 0x0004_1770_u32, 16_usize),
        (RamSnapshotRegion::RingLog, 0x0002_BBFA_u32, 6_usize),
    ];
    for ((expected_region, expected_addr, expected_size), entry) in
        expected_windows.into_iter().zip(&ram.regions)
    {
        assert_eq!(entry.region, expected_region);
        assert_eq!(entry.base_addr, expected_addr);
        assert_eq!(entry.size_bytes, expected_size);
        let raw_hex = entry
            .raw_hex
            .as_deref()
            .expect("USB 模式必须附带硬件 rawHex");
        assert_eq!(raw_hex.len(), expected_size * 2);
    }
    // V2CfgRam 前两字节必须是小端魔数 0x3256 ("V2" -> "5632")
    assert!(
        ram.regions[0]
            .raw_hex
            .as_deref()
            .unwrap()
            .starts_with("5632")
    );
}

#[tokio::test]
async fn w8_audit_regression_debug_ring_log_and_acm_i2c_audit() {
    let dbg_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    let dbg_ctrl = Mm3aController::with_timing(
        Some(dbg_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    dbg_ctrl.probe_capabilities().await.unwrap();
    dbg_ctrl.debug_agent_arm(true).await.unwrap();
    dbg_mock.push_debug_ring_event_for_test(0xA1);
    dbg_mock.push_debug_ring_event_for_test(0xB2);
    dbg_mock.push_debug_ring_event_for_test(V2_DBG_EVT_I2C_WRITE);

    let ram_all = dbg_ctrl.debug_ram_snapshot(&[]).await.unwrap();
    assert_eq!(ram_all.regions[4].region, RamSnapshotRegion::RingLog);
    let ring_entries_hex = ram_all.regions[4].summary["ringEntriesHex"]
        .as_str()
        .unwrap();
    assert!(
        ring_entries_hex.contains("a1b2d1"),
        "RingLog 必须完整保留前序事件而非被 0xE2 覆盖，实际为 {ring_entries_hex}"
    );
    let (_, post_ring) = dbg_mock.debug_ring_log();
    assert_eq!(post_ring, [V2_DBG_EVT_PEEK; 5]);

    let valid_write = AcmI2cWriteRequest {
        chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
        page: 0x00,
        reg: 0x0F,
        data: vec![0xCF],
        acknowledge_crossover_guard: true,
    };
    assert!(
        dbg_ctrl
            .debug_acm_i2c_write(&valid_write)
            .await
            .unwrap()
            .audited
    );

    dbg_mock.inject_acm_i2c_nack(ACM8625S_ADDR_MASTER_RIGHT, 0x00, 0x0F);
    assert!(
        dbg_ctrl
            .debug_acm_i2c_write(&valid_write)
            .await
            .unwrap_err()
            .is_acm_i2c_nack()
    );

    dbg_mock.inject_acm_i2c_guard_block(ACM8625S_ADDR_MASTER_RIGHT, 0x00, 0x0F);
    assert!(
        dbg_ctrl
            .debug_acm_i2c_write(&valid_write)
            .await
            .unwrap_err()
            .is_debug_guard_violation()
    );
}

#[tokio::test]
async fn w8_audit_regression_gaia_errors_and_persistence_gates() {
    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    ble_mock.set_input_source_for_test(InputSource::Bluetooth);
    let ble_ctrl = Mm3aController::with_timing(
        None,
        Some(ble_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ble_ctrl.probe_capabilities().await.unwrap();

    ble_mock.inject_gaia_error(
        GaiaFeature::UnifiedV2.request_byte(),
        gaia_ops::F31_BT_ENTER_PAIRING,
        GAIA_ERR_INVALID_PARAMETER,
    );
    assert!(matches!(
        ble_ctrl.bt_enter_pairing().await,
        Err(CoreError::Protocol(ProtocolError::GaiaDeviceError {
            feature: 0x3E,
            op: 0x0C,
            code: 0x05
        }))
    ));

    ble_mock.inject_gaia_error(
        GaiaFeature::UnifiedV2.request_byte(),
        gaia_ops::F31_BT_CLEAR_PDL,
        GAIA_ERR_NOT_SUPPORTED,
    );
    assert!(matches!(
        ble_ctrl.bt_clear_pdl().await,
        Err(CoreError::Protocol(ProtocolError::GaiaDeviceError {
            feature: 0x3E,
            op: 0x0D,
            code: 0x01
        }))
    ));

    ble_mock.inject_gaia_error(
        GaiaFeature::Eq.request_byte(),
        gaia_ops::F5_SET_EQ_PRESET,
        GAIA_ERR_INVALID_PARAMETER,
    );
    assert!(matches!(
        ble_ctrl.set_eq_preset(EqPreset::Music).await,
        Err(CoreError::Protocol(ProtocolError::GaiaDeviceError {
            feature: 0x0A,
            op: 0x03,
            code: 0x05
        }))
    ));
}

#[tokio::test]
async fn stock125_lr_reverse_is_temporary_only_over_ble_gaia() {
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl =
        Mm3aController::with_timing(None, Some(stock_mock), ControllerTiming::fast_for_tests());
    stock_ctrl.probe_capabilities().await.unwrap();
    assert!(matches!(
        stock_ctrl
            .set_lr_reverse_with_persistence(true, PersistenceMode::Persistent)
            .await,
        Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "lr_reverse_persistent",
            required: FirmwareTrack::V2Lite,
            current: FirmwareTrack::Stock125,
        })
    ));
    stock_ctrl
        .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
        .await
        .unwrap();
    stock_ctrl.set_lr_reverse(false).await.unwrap();
}

#[tokio::test]
async fn w8_audit_regression_persistence_and_ble_debug_gates() {
    let lite_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    let lite_ctrl = Mm3aController::with_timing(
        Some(lite_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    lite_ctrl.probe_capabilities().await.unwrap();
    assert!(matches!(
        lite_ctrl
            .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
            .await,
        Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "lr_reverse_temporary",
            required: FirmwareTrack::V2Full,
            current: FirmwareTrack::V2Lite,
        })
    ));
    lite_ctrl
        .set_lr_reverse_with_persistence(true, PersistenceMode::Persistent)
        .await
        .unwrap();
    assert_eq!(lite_mock.nvram_write_count(), 1);

    let full_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let full_ctrl = Mm3aController::with_timing(
        Some(full_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    full_ctrl.probe_capabilities().await.unwrap();
    full_ctrl
        .set_prompt_tone_with_persistence(true, 0, PersistenceMode::Temporary)
        .await
        .unwrap();
    assert_eq!(full_mock.nvram_write_count(), 0);
    assert!(
        full_ctrl
            .read_boot_config()
            .await
            .unwrap()
            .prompt_tone_muted
    );
    full_ctrl
        .set_prompt_tone_with_persistence(true, 0, PersistenceMode::Persistent)
        .await
        .unwrap();
    assert_eq!(full_mock.nvram_write_count(), 1);
    full_mock.simulate_reboot();
    assert!(
        full_ctrl
            .read_boot_config()
            .await
            .unwrap()
            .prompt_tone_muted
    );

    for track in [FirmwareTrack::V2Full, FirmwareTrack::V2Debug] {
        let ble_mock = Arc::new(InMemoryMockTransport::new(track));
        let ble_ctrl = Mm3aController::with_timing(
            None,
            Some(ble_mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ble_ctrl.probe_capabilities().await.unwrap();
        let err = ble_ctrl
            .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
            .await
            .unwrap_err();
        assert!(err.is_unsupported_capability());
        assert_eq!(ble_mock.nvram_write_count(), 0);
        ble_ctrl
            .set_lr_reverse_with_persistence(true, PersistenceMode::Persistent)
            .await
            .unwrap();
        assert_eq!(ble_mock.nvram_write_count(), 1);
    }

    let dbg_ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    let dbg_ble_ctrl =
        Mm3aController::with_timing(None, Some(dbg_ble_mock), ControllerTiming::fast_for_tests());
    dbg_ble_ctrl.probe_capabilities().await.unwrap();
    assert!(matches!(
        dbg_ble_ctrl.debug_ram_snapshot(&[]).await.unwrap_err(),
        CoreError::UnsupportedByFirmwareTrack {
            feature: "hid_debug_only",
            required: FirmwareTrack::V2Debug,
            current: FirmwareTrack::V2Debug,
        }
    ));
}

#[tokio::test]
async fn v2_lite_usb_feature_matrix_and_isolation() {
    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    let usb_ctrl = Mm3aController::with_timing(
        Some(usb_mock.clone()),
        Some(usb_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    let caps = usb_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(caps.track, FirmwareTrack::V2Lite);
    assert!(caps.supports_uac_master_vol);
    assert!(caps.supports_volatile_pre_gain);
    assert!(caps.supports_explicit_flash_save);
    assert!(caps.supports_hid_input_switch);
    assert!(caps.supports_hid_lr_reverse);
    assert!(caps.supports_ble_gaia_f23);
    assert!(!caps.has_stock_pre_gain_flash_wear_bug);
    assert!(!caps.supports_hid_master_vol);
    assert!(!caps.supports_hid_auto_sleep);
    assert!(!caps.supports_hid_led_rgb);
    assert!(!caps.supports_hid_snapshot);
    assert!(!caps.supports_hid_boot_config);
    assert!(!caps.supports_ble_gaia_f31);

    assert!(
        usb_ctrl
            .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    usb_ctrl
        .set_lr_reverse_with_persistence(true, PersistenceMode::Persistent)
        .await
        .unwrap();

    usb_ctrl.set_off_timer(true, 30).await.unwrap();
    usb_ctrl.set_off_timer(false, 0).await.unwrap();

    for step in 1_u8..=4 {
        usb_ctrl
            .set_pre_gain_db(-f32::from(step), PreGainWritePurpose::InteractiveVolume)
            .await
            .unwrap();
    }
    let bands: [PeqBand; 8] = std::array::from_fn(|i| {
        let idx = u8::try_from(i).unwrap();
        PeqBand {
            index: idx,
            freq_hz: 60 + u16::from(idx) * 200,
            q: 1.0,
            gain_db: if i == 0 { 2.0 } else { 0.0 },
            filter_type: FilterType::Peaking,
        }
    });
    assert!(
        usb_ctrl
            .apply_peq_bands(&bands, 48_000.0, true)
            .await
            .unwrap()
            <= 0.0
    );

    // 切离 USB 后主动卸载失效 HID，但保留健康 BLE 与 V2Lite 能力矩阵，后续连切无缝走 BLE F23。
    for src in [
        InputSource::Bluetooth,
        InputSource::Usb,
        InputSource::Aux,
        InputSource::Optical,
        InputSource::Coax,
    ] {
        usb_ctrl.set_input_source(src).await.unwrap();
    }
    assert_eq!(usb_ctrl.transport_status().await, (false, true));
    assert_eq!(usb_ctrl.track(), FirmwareTrack::V2Lite);
    assert!(!usb_ctrl.needs_capability_probe());
    let save_frames = usb_mock
        .hid_tx_log()
        .into_iter()
        .filter(|f| f[0] == 0x4B && f[1] == 0x01 && f[2] == HidCommand::EqSaveFlash as u8)
        .count();
    assert_eq!(save_frames, 1, "persist=true 仅允许单次 HID 0x01 刷盘");
}

#[tokio::test]
async fn v2_lite_rejects_v2_full_and_debug_exclusive_features() {
    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    let usb_ctrl = Mm3aController::with_timing(
        Some(usb_mock.clone()),
        Some(usb_mock),
        ControllerTiming::fast_for_tests(),
    );
    usb_ctrl.probe_capabilities().await.unwrap();

    assert!(
        usb_ctrl
            .set_master_volume(8, None)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .step_master_volume(1, true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .toggle_mute()
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .set_auto_sleep(true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .set_led_config(&LedConfig::from_mode(
                LedMode::VuRhythm,
                128,
                [0xFF, 0x80, 0x00],
                false,
            ))
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .set_mono_downmix(true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .set_lr_balance(0.5, 0.0, true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .set_bt_game_mode(true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .set_multipoint_labs(true, true, true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .set_boot_config(Some(InputSource::Usb), 0, 0)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .debug_agent_status()
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        usb_ctrl
            .debug_ram_snapshot(&[])
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
}

#[tokio::test]
async fn v2_lite_pure_ble_feature_matrix_and_isolation() {
    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    let ble_ctrl =
        Mm3aController::with_timing(None, Some(ble_mock), ControllerTiming::fast_for_tests());
    ble_ctrl.probe_capabilities().await.unwrap();
    for src in [
        InputSource::Aux,
        InputSource::Optical,
        InputSource::Coax,
        InputSource::Usb,
        InputSource::Bluetooth,
    ] {
        ble_ctrl.set_input_source(src).await.unwrap();
    }
    ble_ctrl
        .set_lr_reverse_with_persistence(false, PersistenceMode::Persistent)
        .await
        .unwrap();
    assert!(
        ble_ctrl
            .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(matches!(
        ble_ctrl.set_off_timer(true, 15).await.unwrap_err(),
        CoreError::HidNotConnected
    ));
}

/// 模拟真实 v2-full 固件在每次 F23 SET 后进入 950 ms 主循环黑洞（期间 GAIA 无响应，
/// 若切 USB 时 RAM `V2_FLAG_USB_KEEPALIVE` 未武装则模拟固件 `bt_off()` 永久断连）。
struct BlackoutFirmwareMockBle {
    inner: InMemoryMockTransport,
    connected: AtomicBool,
    blackout_until: Mutex<Option<Instant>>,
    f31_boot_read_count: AtomicUsize,
    f31_boot_write_count: AtomicUsize,
    usb_keepalive_armed: AtomicBool,
    simulate_f23_firmware_keepalive: bool,
    bt_off_triggered: AtomicBool,
}

impl BlackoutFirmwareMockBle {
    fn new(simulate_f23_firmware_keepalive: bool) -> Self {
        Self {
            inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
            connected: AtomicBool::new(true),
            blackout_until: Mutex::new(None),
            f31_boot_read_count: AtomicUsize::new(0),
            f31_boot_write_count: AtomicUsize::new(0),
            usb_keepalive_armed: AtomicBool::new(false),
            simulate_f23_firmware_keepalive,
            bt_off_triggered: AtomicBool::new(false),
        }
    }

    fn in_blackout(&self) -> bool {
        self.blackout_until
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some_and(|until| Instant::now() < until)
    }
}

impl BleTransport for BlackoutFirmwareMockBle {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        let pdu_vec = pdu.to_vec();
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            if self.in_blackout() {
                return Ok(());
            }
            if pdu_vec.len() >= 4
                && pdu_vec[2] == GaiaFeature::UnifiedV2.request_byte()
                && pdu_vec[3] == gaia_ops::F31_GET_BOOT_CONFIG
            {
                self.f31_boot_read_count.fetch_add(1, Ordering::AcqRel);
            }
            if pdu_vec.len() >= 7
                && pdu_vec[2] == GaiaFeature::UnifiedV2.request_byte()
                && pdu_vec[3] == gaia_ops::F31_SET_BOOT_CONFIG
            {
                self.f31_boot_write_count.fetch_add(1, Ordering::AcqRel);
                let flags_mask = pdu_vec[5];
                let flags_val = pdu_vec[6];
                if (flags_mask & V2_FLAG_USB_KEEPALIVE) != 0 {
                    self.usb_keepalive_armed
                        .store((flags_val & V2_FLAG_USB_KEEPALIVE) != 0, Ordering::Release);
                }
            }
            if pdu_vec.len() >= 5
                && pdu_vec[2] == GaiaFeature::AudioResource.request_byte()
                && pdu_vec[3] == gaia_ops::F23_SET_INPUT_SOURCE
                && pdu_vec[4] == InputSource::Usb.as_u8()
            {
                if self.simulate_f23_firmware_keepalive {
                    // 对齐实机 v2-full 固件 module_pop_guard.S::v2_f23_ble_usb_keepalive（W149-FW）：
                    // BLE F23 SET USB 路径内原子武装易失 USB 保活，不依赖宿主额外下发 F31 op 0x09。
                    self.usb_keepalive_armed.store(true, Ordering::Release);
                } else if !self.usb_keepalive_armed.load(Ordering::Acquire) {
                    // 未武装 USB 保活时模拟固件 bt_off() 主动断开 BLE。
                    self.bt_off_triggered.store(true, Ordering::Release);
                    self.connected.store(false, Ordering::Release);
                    return Err(TransportError::Disconnected);
                }
            }

            BleTransport::write_gaia(&self.inner, &pdu_vec).await?;

            if pdu_vec.len() >= 5
                && pdu_vec[2] == GaiaFeature::AudioResource.request_byte()
                && pdu_vec[3] == gaia_ops::F23_SET_INPUT_SOURCE
            {
                let blackout_ms = if pdu_vec[4] == InputSource::Bluetooth.as_u8() {
                    1_100
                } else {
                    950
                };
                *self
                    .blackout_until
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some(Instant::now() + Duration::from_millis(blackout_ms));
            }
            Ok(())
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
            let pkt = BleTransport::read_gaia_notification(&self.inner, 0).await?;
            if pkt.is_some() {
                return Ok(pkt);
            }
            if timeout_ms > 0 {
                tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
            }
            Ok(None)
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

#[tokio::test(start_paused = true)]
async fn pure_ble_rapid_20_switches_under_950ms_blackout_reuses_keepalive_without_disconnect() {
    let ble = Arc::new(BlackoutFirmwareMockBle::new(true));
    let ctrl = Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::default());
    assert!(ctrl.needs_capability_probe());
    let caps = ctrl.probe_capabilities().await.unwrap();
    assert_eq!(caps.track, FirmwareTrack::V2Full);
    assert!(!ctrl.needs_capability_probe());

    let sequence = [
        InputSource::Usb,
        InputSource::Aux,
        InputSource::Usb,
        InputSource::Optical,
        InputSource::Usb,
        InputSource::Coax,
        InputSource::Usb,
        InputSource::Bluetooth,
        InputSource::Usb,
        InputSource::Aux,
        InputSource::Optical,
        InputSource::Coax,
        InputSource::Usb,
        InputSource::Bluetooth,
        InputSource::Aux,
        InputSource::Usb,
        InputSource::Optical,
        InputSource::Bluetooth,
        InputSource::Coax,
        InputSource::Usb,
    ];
    assert_eq!(sequence.len(), 20);

    for target in sequence {
        ctrl.set_input_source(target)
            .await
            .unwrap_or_else(|err| panic!("切源至 {target:?} 不得失败：{err}"));
        assert!(ble.is_connected(), "切源至 {target:?} 后必须保持 BLE 在线");
        assert!(!ble.bt_off_triggered.load(Ordering::Acquire));
    }

    // 8 次切入 USB 均直接单包 F23 SET USB，0 次额外 F31 op 0x08/0x09，绝不污染 0x2BBE3 NVRAM 镜像！
    assert_eq!(ble.f31_boot_read_count.load(Ordering::Acquire), 0);
    assert_eq!(ble.f31_boot_write_count.load(Ordering::Acquire), 0);
    assert!(ble.usb_keepalive_armed.load(Ordering::Acquire));
    assert_eq!(ctrl.transport_status().await, (false, true));
    assert!(ctrl.is_in_input_switch_quiet_window());
}

#[tokio::test]
async fn bug_fw5_usb_only_without_keepalive_guards_live_bt_actions_while_allowing_persist_and_keepalive()
 {
    // 1. 纯 USB 有线模式（has_hid && !has_ble）且 usb_keepalive == false：
    //    硬件 BT 协议栈已下电，实时蓝牙栈命令（配对/清 PDL/临时游戏模式）必须以结构化错误干净拦截。
    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(usb_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    ctrl.probe_capabilities().await.unwrap();

    assert!(
        ctrl.bt_enter_pairing()
            .await
            .unwrap_err()
            .is_bt_stack_powered_down()
    );
    assert!(
        ctrl.bt_clear_pdl()
            .await
            .unwrap_err()
            .is_bt_stack_powered_down()
    );
    assert!(
        ctrl.set_bt_game_mode(true)
            .await
            .unwrap_err()
            .is_bt_stack_powered_down()
    );
    assert_eq!(usb_mock.bt_pairing_trigger_count(), 0);
    assert_eq!(usb_mock.bt_pdl_clear_count(), 0);

    // 2. 持久化写入（PersistenceMode::Persistent）仍允许落盘供下次蓝牙模式生效。
    let (gm_on, _) = ctrl
        .set_bt_game_mode_with_persistence(true, PersistenceMode::Persistent)
        .await
        .unwrap();
    assert!(gm_on);

    // 3. 开启 USB 蓝牙保活后，全部实时蓝牙操作立即放行。
    let _ = ctrl
        .set_boot_config_with_persistence(
            None,
            V2_FLAG_USB_KEEPALIVE,
            V2_FLAG_USB_KEEPALIVE,
            PersistenceMode::Persistent,
        )
        .await
        .unwrap();
    ctrl.bt_enter_pairing().await.unwrap();
    ctrl.bt_clear_pdl().await.unwrap();
    let (gm_off, _) = ctrl
        .set_bt_game_mode_with_persistence(false, PersistenceMode::Temporary)
        .await
        .unwrap();
    assert!(!gm_off);
    assert_eq!(usb_mock.bt_pairing_trigger_count(), 1);
    assert_eq!(usb_mock.bt_pdl_clear_count(), 1);

    // 4. 新建控制器连上已持久化开启 usb_keepalive 的硬件（本地尚未调用 read_boot_config）：
    //    主动查 HID 0x29 确认保活已开后直接放行，绝不误拦截。
    let fresh_ctrl = Mm3aController::with_timing(
        Some(usb_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    fresh_ctrl.probe_capabilities().await.unwrap();
    fresh_ctrl.bt_enter_pairing().await.unwrap();
    assert_eq!(usb_mock.bt_pairing_trigger_count(), 2);
}
