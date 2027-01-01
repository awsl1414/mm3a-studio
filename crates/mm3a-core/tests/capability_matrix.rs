//! `mm3a-core` 独立黑盒集成测试：原厂 `1.2.5`、`v2-lite` 与 `v2-full` 能力向量自适应矩阵。

use std::sync::Arc;

use mm3a_core::{ControllerTiming, CoreError, Mm3aController, PreGainWritePurpose};
use mm3a_protocol::{FilterType, FirmwareTrack, HidCommand, InputSource, PeqBand, PersistenceMode};
use mm3a_transport::InMemoryMockTransport;

fn make_bands(count: usize) -> Vec<PeqBand> {
    (0..count)
        .map(|i| {
            let idx = u8::try_from(i).expect("频段索引应在 u8 范围内");
            PeqBand {
                index: idx,
                freq_hz: (60 + u16::from(idx) * 200).min(18_000),
                q: 1.4,
                gain_db: if i == 2 { 3.5 } else { 0.0 },
                filter_type: FilterType::Peaking,
            }
        })
        .collect()
}

#[tokio::test]
async fn stock125_blocks_interactive_hid_0x23_and_master_volume_flash_wear() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        ControllerTiming::fast_for_tests(),
    );
    let caps = ctrl.probe_capabilities().await.expect("原厂探测应成功");
    assert_eq!(caps.track, FirmwareTrack::Stock125);
    assert_eq!(caps.master_vol_max, 16);
    assert!(caps.has_stock_pre_gain_flash_wear_bug);

    let err_vol = ctrl
        .set_pre_gain_db(-6.0, PreGainWritePurpose::InteractiveVolume)
        .await
        .expect_err("原厂 1.2.5 交互式 HID 0x23 必须被磨损防护硬拦截");
    assert!(err_vol.is_flash_protection_blocked());
    assert!(matches!(err_vol, CoreError::FlashWearGuardBlocked { .. }));

    let err_step = ctrl
        .step_pre_gain_db(-1.0, PreGainWritePurpose::InteractiveVolume)
        .await
        .expect_err("原厂 1.2.5 步进 HID 0x23 必须被磨损防护硬拦截");
    assert!(err_step.is_flash_protection_blocked());

    let err_master = ctrl
        .set_master_volume(8, None)
        .await
        .expect_err("原厂 1.2.5 无易失主音量，必须触发磨损防护");
    assert!(err_master.is_flash_protection_blocked());

    let err_mute = ctrl
        .toggle_mute()
        .await
        .expect_err("原厂 1.2.5 静音翻转必须触发磨损防护");
    assert!(err_mute.is_flash_protection_blocked());

    // PeqHeadroom 首次允许，但 500 ms 内第二次写入必须限频拦截。
    ctrl.set_pre_gain_db(-3.0, PreGainWritePurpose::PeqHeadroom)
        .await
        .expect("首次 PeqHeadroom 写入应放行");
    let err_rapid = ctrl
        .set_pre_gain_db(-4.0, PreGainWritePurpose::PeqHeadroom)
        .await
        .expect_err("高频 PeqHeadroom 写入必须被限频拦截");
    assert!(err_rapid.is_flash_protection_blocked());

    // 原厂 1.2.5 的 BLE GAIA F30 仅写 RAM（TemporaryOnly）：默认与 Temporary 放行，Persistent 明确拒绝。
    let lr_persist_err = ctrl
        .set_lr_reverse_with_persistence(true, PersistenceMode::Persistent)
        .await
        .expect_err("原厂 1.2.5 必须拦截持久 LrReverse");
    assert!(matches!(
        lr_persist_err,
        CoreError::UnsupportedByFirmwareTrack {
            feature: "lr_reverse_persistent",
            required: FirmwareTrack::V2Lite,
            current: FirmwareTrack::Stock125,
        }
    ));
    ctrl.set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
        .await
        .expect("原厂 1.2.5 纯 RAM 临时 LrReverse 应放行");
    ctrl.set_lr_reverse(false)
        .await
        .expect("原厂 1.2.5 默认 LrReverse 应走 Temporary 并放行");
}

#[tokio::test]
async fn v2_lite_blocks_18band_peq_and_temporary_lr_reverse() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    let caps = ctrl.probe_capabilities().await.expect("v2-lite 探测应成功");
    assert_eq!(caps.track, FirmwareTrack::V2Lite);
    assert_eq!(caps.max_peq_bands, 8);

    // 18 段 PEQ 必须被明确拒绝为 InvalidPeqBandCount。
    let bands18 = make_bands(18);
    let band_err = ctrl
        .apply_peq_bands(&bands18, 48_000.0, false)
        .await
        .expect_err("v2-lite 必须拦截 18 段 PEQ");
    assert!(matches!(
        band_err,
        CoreError::InvalidPeqBandCount {
            expected: 8,
            actual: 18
        }
    ));

    // 临时 L/R 反转必须被拒收，持久模式放行。
    let lr_tmp_err = ctrl
        .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
        .await
        .expect_err("v2-lite 必须拦截临时 LrReverse");
    assert!(lr_tmp_err.is_unsupported_capability());
    assert_eq!(mock.nvram_write_count(), 0);

    ctrl.set_lr_reverse_with_persistence(true, PersistenceMode::Persistent)
        .await
        .expect("v2-lite 持久 LrReverse 应放行");
    assert_eq!(mock.nvram_write_count(), 1);

    // 输入源切换可用。
    ctrl.set_input_source(InputSource::Optical)
        .await
        .expect("v2-lite 切源应放行");
}

#[tokio::test]
async fn v2_full_allows_18band_peq_temporary_and_persistent_with_readback_reconciliation() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl =
        Mm3aController::with_timing(Some(mock.clone()), None, ControllerTiming::fast_for_tests());
    let caps = ctrl.probe_capabilities().await.expect("v2-full 探测应成功");
    assert_eq!(caps.track, FirmwareTrack::V2Full);
    assert_eq!(caps.max_peq_bands, 18);

    let bands18 = make_bands(18);

    // 1. 临时模式（persist=false）：不发送 HID 0x01 EqSaveFlash，但写后回读 18 段全部对账一致。
    let tmp_pg = ctrl
        .apply_peq_bands(&bands18, 48_000.0, false)
        .await
        .expect("v2-full 18 段临时写入应成功");
    assert!(tmp_pg <= 0.0);
    let saves_after_tmp = mock
        .hid_tx_log()
        .into_iter()
        .filter(|f| f[0] == 0x4B && f[1] == 0x01 && f[2] == HidCommand::EqSaveFlash as u8)
        .count();
    assert_eq!(saves_after_tmp, 0);

    let readback_tmp = ctrl
        .read_all_peq_bands()
        .await
        .expect("18 段回读对账应成功");
    assert_eq!(readback_tmp.len(), 18);
    assert_eq!(readback_tmp[2].freq_hz, bands18[2].freq_hz);
    assert!((readback_tmp[2].gain_db - bands18[2].gain_db).abs() < 0.05);

    // 2. 持久模式（persist=true）：仅发送单次 HID 0x01 EqSaveFlash 并通过回读对账。
    let persist_pg = ctrl
        .apply_peq_bands_with_pre_gain(&bands18, 48_000.0, Some(-6.0), true)
        .await
        .expect("v2-full 18 段持久写入应成功");
    assert!(persist_pg <= -6.0);
    let saves_after_persist = mock
        .hid_tx_log()
        .into_iter()
        .filter(|f| f[0] == 0x4B && f[1] == 0x01 && f[2] == HidCommand::EqSaveFlash as u8)
        .count();
    assert_eq!(saves_after_persist, 1);

    let readback_persist = ctrl
        .read_all_peq_bands()
        .await
        .expect("持久写入后 18 段回读对账应成功");
    assert_eq!(readback_persist.len(), 18);
    assert!((readback_persist[2].gain_db - bands18[2].gain_db).abs() < 0.05);
}

#[tokio::test]
async fn w115a_raw_hid_guardrails_block_controlled_writes() {
    use mm3a_protocol::DebugCommand;

    // P0-03: RawHid 写入 0x23 / 0x3D 必须被拦截且不发任何 HID 帧。
    for track in [FirmwareTrack::Stock125, FirmwareTrack::V2Debug] {
        let mock = Arc::new(InMemoryMockTransport::new(track));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        let _ = ctrl.probe_capabilities().await.unwrap();
        let before_tx = mock.hid_tx_log().len();

        let err_pg = ctrl
            .execute_debug_hid(&DebugCommand::RawHid {
                op: 0x01,
                cmd: 0x23,
                payload: vec![0x00, 0x04],
            })
            .await
            .unwrap_err();
        assert!(matches!(
            err_pg,
            CoreError::Protocol(_) | CoreError::UnsupportedByFirmwareTrack { .. }
        ));
        let err_i2c = ctrl
            .execute_debug_hid(&DebugCommand::RawHid {
                op: 0x01,
                cmd: 0x3D,
                payload: vec![0x04, 0x58, 0x06, 0xB0, 0x04, 0, 0, 0, 0],
            })
            .await
            .unwrap_err();
        assert!(matches!(
            err_i2c,
            CoreError::Protocol(_) | CoreError::UnsupportedByFirmwareTrack { .. }
        ));
        assert_eq!(mock.hid_tx_log().len(), before_tx);
    }
}

#[tokio::test]
async fn w115a_core_guardrail_and_snapshot_regressions() {
    use mm3a_core::PreGainWritePurpose;

    // P0-04: 持久开启一拖二 Labs 后重连全新控制器，调 set_ldac(true) 必须被拦截（非 BT 态 Guard v2 Fail-Closed，BT 态及双通返回冲突）。
    let shared_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl_a = Mm3aController::with_timing(
        Some(shared_mock.clone()),
        Some(shared_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl_a.probe_capabilities().await.unwrap();
    let (mp_on, _) = ctrl_a.set_multipoint_labs(true, true, true).await.unwrap();
    assert!(mp_on);
    let ctrl_b_usb_bg = Mm3aController::with_timing(
        None,
        Some(shared_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl_b_usb_bg.probe_capabilities().await.unwrap();
    let non_bt_err = ctrl_b_usb_bg.set_ldac(true).await.unwrap_err();
    assert!(non_bt_err.is_ble_guard_non_bt_rejected());

    ctrl_a
        .set_input_source(InputSource::Bluetooth)
        .await
        .unwrap();
    let ctrl_b_bt = Mm3aController::with_timing(
        None,
        Some(shared_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl_b_bt.probe_capabilities().await.unwrap();
    let ldac_err = ctrl_b_bt.set_ldac(true).await.unwrap_err();
    assert!(ldac_err.is_multipoint_ldac_conflict());

    // P1-01: Stock125 纯 USB 快照必须真实回读 HID 0x23 PRE_GAIN 而非假 0.0。
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl = Mm3aController::with_timing(
        Some(stock_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    stock_ctrl.probe_capabilities().await.unwrap();
    stock_ctrl
        .set_pre_gain_db(-6.0, PreGainWritePurpose::PeqHeadroom)
        .await
        .unwrap();
    let snap = stock_ctrl.read_device_snapshot("1.2.5").await.unwrap();
    assert!(
        (snap.pre_gain_db - (-6.0)).abs() < 0.1,
        "Stock125 纯 USB 必须回读真实 PRE_GAIN，实际为 {}",
        snap.pre_gain_db
    );

    // P2-01: 双通道断开后 set_input_source 必须返回 NoTransportConnected 而非轨道不支持。
    let v2_ctrl = Mm3aController::with_timing(
        Some(shared_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    v2_ctrl.probe_capabilities().await.unwrap();
    v2_ctrl.detach_hid().await;
    let src_err = v2_ctrl
        .set_input_source(InputSource::Usb)
        .await
        .unwrap_err();
    assert!(matches!(src_err, CoreError::NoTransportConnected));

    // P2-03: Stock125 纯 BLE 下 set_pre_gain_db 报 HidNotConnected 不得消耗 500ms 磨损限频配额。
    let stock_ble_ctrl = Mm3aController::with_timing(
        None,
        Some(stock_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    stock_ble_ctrl.probe_capabilities().await.unwrap();
    assert!(matches!(
        stock_ble_ctrl
            .set_pre_gain_db(-3.0, PreGainWritePurpose::PeqHeadroom)
            .await,
        Err(CoreError::HidNotConnected)
    ));
    stock_ble_ctrl.attach_hid(stock_mock).await;
    stock_ble_ctrl.probe_capabilities().await.unwrap();
    assert!(
        stock_ble_ctrl
            .set_pre_gain_db(-3.0, PreGainWritePurpose::PeqHeadroom)
            .await
            .is_ok(),
        "HidNotConnected 不得污染原厂 500ms 磨损限频配额"
    );
}
