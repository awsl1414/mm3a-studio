//! `mm3a-core` 独立黑盒集成测试：`apply_peq_bands` 异常回滚与 `BLE FF15 OTA` 安全门禁。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use mm3a_core::{
    ControllerTiming, CoreError, Mm3aController, OtaConfig, OtaError, OtaPreFlightContext,
    OtaProgress, OtaState, PreGainWritePurpose,
};
use mm3a_fot::build_default_synthetic_fot;
use mm3a_protocol::constants::PRE_GAIN_MUTE_Q88;
use mm3a_protocol::{FilterType, FirmwareTrack, InputSource, PeqBand, q88_to_sixtieth_db};
use mm3a_transport::InMemoryMockTransport;
use tokio::sync::watch;

static RECEIPT_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_receipt_path(tag: &str) -> PathBuf {
    let seq = RECEIPT_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "mm3a-core-it-ota-{}-{tag}-{seq}.json",
        std::process::id()
    ))
}

fn make_8_bands() -> Vec<PeqBand> {
    (0..8)
        .map(|i| PeqBand {
            index: i,
            freq_hz: 120 * u16::from(i + 1),
            q: 1.0,
            gain_db: if i == 1 { 3.0 } else { 0.0 },
            filter_type: FilterType::Peaking,
        })
        .collect()
}

#[tokio::test]
async fn apply_peq_bands_rolls_back_previous_pre_gain_on_mid_write_failure() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl =
        Mm3aController::with_timing(Some(mock.clone()), None, ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.expect("探测应成功");

    // 设定一个已知非零 PRE_GAIN 作为回滚基线。
    ctrl.set_pre_gain_db(-4.5, PreGainWritePurpose::PeqHeadroom)
        .await
        .expect("写入基线 PRE_GAIN 应成功");
    let baseline_60th = mock.current_pre_gain_60th();
    assert_ne!(baseline_60th, q88_to_sixtieth_db(PRE_GAIN_MUTE_Q88));

    // 在第 3 段写入时注入传输失败，控制器必须恢复到基线而非留在 -128 dB 静音态。
    mock.fail_peq_band_write(Some(3));
    let err = ctrl
        .apply_peq_bands(&make_8_bands(), 48_000.0, true)
        .await
        .expect_err("第 3 段写入失败必须返回错误");
    assert!(matches!(err, CoreError::Transport(_)));
    assert_eq!(
        mock.current_pre_gain_60th(),
        baseline_60th,
        "异常回滚必须恢复写入前的 PRE_GAIN，严禁遗留 -128 dB 静音态"
    );

    // 乱序/重复索引必须在触及传输层之前显式拒绝。
    let mut bad_order = make_8_bands();
    bad_order.swap(0, 1);
    assert!(matches!(
        ctrl.apply_peq_bands(&bad_order, 48_000.0, false).await,
        Err(CoreError::InvalidPeqBands { .. })
    ));
}

#[tokio::test(start_paused = true)]
async fn ble_ff15_ota_driver_gates_block_usb_online_and_aux_mode() {
    let fot = build_default_synthetic_fot();
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    // 1. 物理 USB HID 仍挂载时，即便 ctx 声称 usb_cable_disconnected=true 也必须硬拦截。
    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let usb_ctrl = Mm3aController::with_timing(
        Some(usb_mock.clone()),
        Some(usb_mock),
        ControllerTiming::fast_for_tests(),
    );
    let receipt_usb = unique_receipt_path("usb-attached");
    let ctx_claiming_unplugged = OtaPreFlightContext {
        current_source: InputSource::Bluetooth,
        usb_cable_disconnected: true,
        ac_power_stable: true,
        receipt_path: Some(receipt_usb.clone()),
    };
    let err_usb = usb_ctrl
        .flash_fot_ble(&fot, ctx_claiming_unplugged, &cfg, None)
        .await
        .expect_err("物理 USB 仍挂载必须拦截 BLE OTA");
    assert!(matches!(
        err_usb,
        CoreError::Ota(OtaError::UsbCableStillConnected)
    ));
    let _ = std::fs::remove_file(&receipt_usb);

    // 2. 纯 BLE 下处于 AUX 模式必须硬拦截。
    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let ble_ctrl =
        Mm3aController::with_timing(None, Some(ble_mock), ControllerTiming::fast_for_tests());
    let receipt_aux = unique_receipt_path("aux-mode");
    let ctx_aux = OtaPreFlightContext {
        current_source: InputSource::Aux,
        usb_cable_disconnected: true,
        ac_power_stable: true,
        receipt_path: Some(receipt_aux.clone()),
    };
    let err_aux = ble_ctrl
        .flash_fot_ble(&fot, ctx_aux, &cfg, None)
        .await
        .expect_err("AUX 模式必须拦截 BLE OTA");
    assert!(matches!(
        err_aux,
        CoreError::Ota(OtaError::NotInBluetoothMode {
            actual: InputSource::Aux
        })
    ));
    let _ = std::fs::remove_file(&receipt_aux);

    // 3. ctx 显式声明 USB 未拔线同样硬拦截。
    let receipt_plugged = unique_receipt_path("usb-flag");
    let ctx_plugged = OtaPreFlightContext {
        current_source: InputSource::Bluetooth,
        usb_cable_disconnected: false,
        ac_power_stable: true,
        receipt_path: Some(receipt_plugged.clone()),
    };
    let err_plugged = ble_ctrl
        .flash_fot_ble(&fot, ctx_plugged, &cfg, None)
        .await
        .expect_err("usb_cable_disconnected=false 必须拦截 BLE OTA");
    assert!(matches!(
        err_plugged,
        CoreError::Ota(OtaError::UsbCableStillConnected)
    ));
    let _ = std::fs::remove_file(&receipt_plugged);

    // 4. 全部安全前置条件满足时，端到端刷写完成并推送 Completed 进度。
    let receipt_ok = unique_receipt_path("happy");
    let ctx_ok = OtaPreFlightContext {
        current_source: InputSource::Bluetooth,
        usb_cable_disconnected: true,
        ac_power_stable: true,
        receipt_path: Some(receipt_ok.clone()),
    };
    let (tx, rx) = watch::channel(OtaProgress::default());
    let report = ble_ctrl
        .flash_fot_ble(&fot, ctx_ok, &cfg, Some(tx))
        .await
        .expect("满足全部安全前置条件后 OTA 应完成");
    assert!(report.blocks_written > 0);
    assert!(matches!(rx.borrow().state, OtaState::Completed { .. }));
    let _ = std::fs::remove_file(&receipt_ok);
}
