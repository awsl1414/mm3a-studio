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

    // 4. 全部安全前置条件满足时，端到端刷写完成 1,674 块、终块 908bff、>= 5 s 保连、commit_confirmed 回执并推送 Completed 进度。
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
    assert_eq!(report.blocks_written, 1_674);
    assert_eq!(report.final_ack_hex, "908bff");
    assert!(report.post_commit_hold_ms >= 5_000);
    assert!(matches!(
        rx.borrow().state,
        OtaState::Completed {
            blocks_written: 1_674
        }
    ));
    let receipt_text = std::fs::read_to_string(&receipt_ok).expect("应写入刷机回执");
    assert!(receipt_text.contains("\"commit_confirmed\""));
    let _ = std::fs::remove_file(&receipt_ok);
}

#[derive(Clone, Copy)]
enum RollbackFaultMode {
    CleanSuccess,
    F31SnapTimeout,
    F31SaveError,
    MonitorAckError,
}

struct RollbackMatrixBleTransport {
    inner: InMemoryMockTransport,
    fault: RollbackFaultMode,
    inject_dirty_off_band: bool,
    inject_stuck_mute_pre_gain: bool,
    pending_gaia_rsp: std::sync::Mutex<Option<Vec<u8>>>,
    gaia_tx_wire: std::sync::Mutex<Vec<Vec<u8>>>,
    ota_tx_count: AtomicU64,
}

impl RollbackMatrixBleTransport {
    async fn new_in_bluetooth_mode(
        track: FirmwareTrack,
        legacy_8band: bool,
        fault: RollbackFaultMode,
        inject_dirty_off_band: bool,
        inject_stuck_mute_pre_gain: bool,
    ) -> Self {
        let inner = InMemoryMockTransport::new(track).with_legacy_8band_v2full(legacy_8band);
        if track != FirmwareTrack::Stock125 {
            // 通过原始线协议帧 [00 1D 2E 02 00] 将设备切至 Bluetooth 源。
            use mm3a_transport::BleTransport;
            inner
                .write_gaia(&[0x00, 0x1D, 0x2E, 0x02, 0x00])
                .await
                .unwrap();
            let _ = inner.drain_stale_gaia_notifications(8).await.unwrap();
        }
        Self {
            inner,
            fault,
            inject_dirty_off_band,
            inject_stuck_mute_pre_gain,
            pending_gaia_rsp: std::sync::Mutex::new(None),
            gaia_tx_wire: std::sync::Mutex::new(Vec::new()),
            ota_tx_count: AtomicU64::new(0),
        }
    }

    fn build_f5_peq_all_response(&self) -> Vec<u8> {
        // 冻结线协议格式：00 1D 0B 05 00 07 <pre_gain_60th:i16 BE> <8 * 7B bands>
        let pre_gain_60th: i16 = if self.inject_stuck_mute_pre_gain {
            -7_680 // -128.0 dB * 60
        } else {
            0
        };
        let mut rsp = vec![0x00, 0x1D, 0x0B, 0x05, 0x00, 0x07];
        rsp.extend_from_slice(&pre_gain_60th.to_be_bytes());
        for idx in 0..8_u8 {
            let freq_hz: u16 = 1_000;
            let q_q12: u16 = 3_072; // 0.75 * 4096
            let ftype: u8 = if self.inject_dirty_off_band && idx == 3 {
                0xFF // Off (E-20 危险值)
            } else {
                0x00 // Peaking
            };
            let gain_60th: i16 = 0;
            rsp.extend_from_slice(&freq_hz.to_be_bytes());
            rsp.extend_from_slice(&q_q12.to_be_bytes());
            rsp.push(ftype);
            rsp.extend_from_slice(&gain_60th.to_be_bytes());
        }
        rsp
    }

    fn saw_f31_save_flash(&self) -> bool {
        self.gaia_tx_wire
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.as_slice() == [0x00, 0x1D, 0x3E, 0x10])
    }

    fn saw_monitor_preset(&self) -> bool {
        self.gaia_tx_wire
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.as_slice() == [0x00, 0x1D, 0x0A, 0x03, 0x00])
    }
}

impl mm3a_transport::BleTransport for RollbackMatrixBleTransport {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        let pdu_vec = pdu.to_vec();
        Box::pin(async move {
            self.gaia_tx_wire.lock().unwrap().push(pdu_vec.clone());
            // F5 0x0A05 读取 0..7 段 PEQ
            if pdu_vec.as_slice() == [0x00, 0x1D, 0x0A, 0x05] {
                *self.pending_gaia_rsp.lock().unwrap() = Some(self.build_f5_peq_all_response());
                return Ok(());
            }
            // F31 op 0x07 探测超时注入（CRIT-04 / FG-09）
            if matches!(self.fault, RollbackFaultMode::F31SnapTimeout)
                && pdu_vec.as_slice() == [0x00, 0x1D, 0x3E, 0x07]
            {
                return Ok(());
            }
            // F31 op 0x10 落盘错误注入
            if matches!(self.fault, RollbackFaultMode::F31SaveError)
                && pdu_vec.as_slice() == [0x00, 0x1D, 0x3E, 0x10]
            {
                *self.pending_gaia_rsp.lock().unwrap() = Some(vec![0x00, 0x1D, 0x3F, 0x90, 0x01]);
                return Ok(());
            }
            // F5 0x0A03 Monitor 预设 ACK 错误注入
            if matches!(self.fault, RollbackFaultMode::MonitorAckError)
                && pdu_vec.as_slice() == [0x00, 0x1D, 0x0A, 0x03, 0x00]
            {
                *self.pending_gaia_rsp.lock().unwrap() = Some(vec![0x00, 0x1D, 0x0B, 0x83, 0x01]);
                return Ok(());
            }
            self.inner.write_gaia(&pdu_vec).await
        })
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        let injected = self.pending_gaia_rsp.lock().unwrap().take();
        if let Some(rsp) = injected {
            return Box::pin(async move { Ok(Some(rsp)) });
        }
        self.inner.read_gaia_notification(timeout_ms)
    }

    fn write_ota<'a>(
        &'a self,
        chunk: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        self.ota_tx_count.fetch_add(1, Ordering::AcqRel);
        self.inner.write_ota(chunk)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        self.inner.read_ota_notification(timeout_ms)
    }

    fn negotiated_mtu(&self) -> usize {
        self.inner.negotiated_mtu()
    }

    fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
        mm3a_transport::BleTransport::identity(&self.inner)
    }

    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }

    fn disconnect(
        &self,
    ) -> mm3a_transport::BoxFuture<'_, Result<(), mm3a_transport::TransportError>> {
        self.inner.disconnect()
    }
}

fn bt_preflight_ctx(receipt_path: PathBuf) -> OtaPreFlightContext {
    OtaPreFlightContext {
        current_source: InputSource::Bluetooth,
        usb_cable_disconnected: true,
        ac_power_stable: true,
        receipt_path: Some(receipt_path),
    }
}

/// P0-04 / X-09 / CRIT-04 / FG-09（正向与多轨道）：
/// `-128 dB` 静音 `PRE_GAIN`、旧版 8 段 `V2Full` 与 `V2Lite` 回滚清洗行为校验。
#[tokio::test(start_paused = true)]
async fn p0_04_pre_rollback_nvram_sanitize_tracks_and_stuck_mute() {
    let stock_fot = build_default_synthetic_fot();
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    // 1. V2Full 18-band：仅 PRE_GAIN 处于 -128 dB（0..7 段全部干净）也必须重写 0 dB + F31 op 0x10 + Monitor。
    let ble_mute = Arc::new(
        RollbackMatrixBleTransport::new_in_bluetooth_mode(
            FirmwareTrack::V2Full,
            false,
            RollbackFaultMode::CleanSuccess,
            false,
            true,
        )
        .await,
    );
    let r1 = unique_receipt_path("p004-stuck-mute");
    let rep_mute = mm3a_core::run_ble_ota(
        ble_mute.clone(),
        &stock_fot,
        bt_preflight_ctx(r1.clone()),
        &cfg,
    )
    .await
    .expect("-128 dB PRE_GAIN 清洗后应安全完成回滚");
    assert_eq!(rep_mute.blocks_written, 1_674);
    assert!(ble_mute.saw_f31_save_flash());
    assert!(ble_mute.saw_monitor_preset());
    let _ = std::fs::remove_file(&r1);

    // 2. FG-09 #2：旧版 8 段 V2Full（COMPACT_CAP_PEQ_18BAND=0）不支持 F31 op 0x10，
    //    清洗脏 Off 段后不得发送 F31 op 0x10，而应直接切 Monitor 并完整刷写 1,674 块。
    let ble_legacy8 = Arc::new(
        RollbackMatrixBleTransport::new_in_bluetooth_mode(
            FirmwareTrack::V2Full,
            true,
            RollbackFaultMode::CleanSuccess,
            true,
            false,
        )
        .await,
    );
    let r3 = unique_receipt_path("p004-legacy-8band");
    let rep_legacy8 = mm3a_core::run_ble_ota(
        ble_legacy8.clone(),
        &stock_fot,
        bt_preflight_ctx(r3.clone()),
        &cfg,
    )
    .await
    .expect("旧版 8 段 V2Full 回滚不得因 F31 op 0x10 被误阻塞");
    assert_eq!(rep_legacy8.blocks_written, 1_674);
    assert!(!ble_legacy8.saw_f31_save_flash());
    assert!(ble_legacy8.saw_monitor_preset());
    let _ = std::fs::remove_file(&r3);

    // 3. V2Lite（蓝牙模式）含脏 Off 段 -> 清洗 0..7 段（不发 F31 op 0x10）+ 切 Monitor + 完整回滚 Stock 1.2.5。
    let ble_lite = Arc::new(
        RollbackMatrixBleTransport::new_in_bluetooth_mode(
            FirmwareTrack::V2Lite,
            false,
            RollbackFaultMode::CleanSuccess,
            true,
            false,
        )
        .await,
    );
    let r6 = unique_receipt_path("p004-v2lite");
    let rep_lite = mm3a_core::run_ble_ota(
        ble_lite.clone(),
        &stock_fot,
        bt_preflight_ctx(r6.clone()),
        &cfg,
    )
    .await
    .expect("V2Lite 蓝牙模式下回滚 Stock 1.2.5 应清洗成功并刷完");
    assert_eq!(rep_lite.blocks_written, 1_674);
    assert!(!ble_lite.saw_f31_save_flash());
    assert!(ble_lite.saw_monitor_preset());
    let _ = std::fs::remove_file(&r6);
}

/// P0-04 / X-09 / CRIT-04 / FG-09（Fail-Closed 负向异常矩阵）：
/// `F31 op 0x07` 超时、`F31 op 0x10` 报错与 `Monitor` ACK 失败一律 Fail-Closed 且 0 字节发往 `FF15`。
#[tokio::test(start_paused = true)]
async fn p0_04_pre_rollback_nvram_sanitize_failures_abort_with_zero_ff15_bytes() {
    let stock_fot = build_default_synthetic_fot();
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    let cases = [
        ("f31-timeout", RollbackFaultMode::F31SnapTimeout, true),
        ("save-err", RollbackFaultMode::F31SaveError, true),
        ("mon-err", RollbackFaultMode::MonitorAckError, false),
    ];

    for (tag, fault, dirty_off) in cases {
        let ble = Arc::new(
            RollbackMatrixBleTransport::new_in_bluetooth_mode(
                FirmwareTrack::V2Full,
                false,
                fault,
                dirty_off,
                false,
            )
            .await,
        );
        let receipt = unique_receipt_path(&format!("p004-{tag}"));
        let err = mm3a_core::run_ble_ota(
            ble.clone(),
            &stock_fot,
            bt_preflight_ctx(receipt.clone()),
            &cfg,
        )
        .await
        .expect_err("异常路径必须 Fail-Closed 中止回滚");
        assert!(
            matches!(err, OtaError::PreRollbackSanitizeFailed { .. }),
            "case={tag} 期望 PreRollbackSanitizeFailed，实际为 {err:?}"
        );
        assert_eq!(
            ble.ota_tx_count.load(Ordering::Acquire),
            0,
            "case={tag} 清洗失败后严禁向 FF15 发送任何字节"
        );
        let _ = std::fs::remove_file(&receipt);
    }
}
