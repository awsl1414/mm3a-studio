//! 异步 BLE FF15 OTA 刷写、低 MTU、收据与断连驱逐测试。

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use mm3a_fot::build_default_synthetic_fot;
use mm3a_protocol::{FirmwareTrack, InputSource};
use mm3a_transport::{BleTransport, InMemoryMockTransport, TransportError};
use tokio::sync::watch;

use super::unique_receipt_path;
use crate::*;

#[tokio::test(start_paused = true)]
async fn async_ota_enforces_preflight_receipt_fsync_watch_progress_and_uncancelable_hold() {
    let fot = build_default_synthetic_fot();
    let receipt_path = unique_receipt_path("ok");

    // 1. 校验交流供电与回执路径预检。
    let valid_cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };
    assert!(matches!(
        validate_ota_preflight(
            &fot,
            &OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: false,
                receipt_path: Some(receipt_path.clone()),
            },
            &valid_cfg
        ),
        Err(OtaError::AcPowerUnstable)
    ));
    assert!(matches!(
        validate_ota_preflight(
            &fot,
            &OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: None,
            },
            &valid_cfg
        ),
        Err(OtaError::MissingReceiptPath)
    ));

    // 2. 完整异步 OTA：验证 GAIA CORE 核验、fsync 回执落盘、watch 实时进度与 >= 5 s 保连。
    let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let (tx, rx) = watch::channel(OtaProgress::default());
    let ctx = OtaPreFlightContext {
        current_source: InputSource::Bluetooth,
        usb_cable_disconnected: true,
        ac_power_stable: true,
        receipt_path: Some(receipt_path.clone()),
    };

    let report = run_ble_ota_with_progress(ble.clone(), &fot, ctx, &valid_cfg, Some(tx))
        .await
        .unwrap();
    assert_eq!(report.blocks_written, 1_674);
    assert_eq!(report.device_model, "MOONDROP MM3A");
    assert_eq!(report.final_ack_hex, "908bff");
    assert_eq!(rx.borrow().blocks_sent, 1_674);
    assert!(matches!(
        rx.borrow().state,
        OtaState::Completed {
            blocks_written: 1_674
        }
    ));
    let receipt_content = std::fs::read_to_string(&receipt_path).unwrap();
    assert!(receipt_content.contains("commit_confirmed"));
    let _ = std::fs::remove_file(&receipt_path);

    let hold = ble
        .post_commit_hold_duration()
        .expect("必须在收到 90 8B FF 之后才允许断连");
    assert!(
        hold >= Duration::from_millis(5_000),
        "期望提交后保持 >= 5000 ms，实际为 {hold:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn async_ota_post_commit_hold_guard_survives_outer_task_cancellation() {
    let fot = build_default_synthetic_fot();
    let valid_cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    // 取消安全验证：收到 90 8B FF 进入 HoldingPostCommit 后立即取消外层任务，
    // 独立保连守卫必须继续维持连接 >= 5,000 ms 绝不提前断开。
    let cancel_receipt = unique_receipt_path("cancel");
    let cancel_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let (cancel_tx, mut cancel_rx) = watch::channel(OtaProgress::default());
    let cancel_ctx = OtaPreFlightContext {
        current_source: InputSource::Bluetooth,
        usb_cable_disconnected: true,
        ac_power_stable: true,
        receipt_path: Some(cancel_receipt.clone()),
    };

    let ble_for_task = cancel_ble.clone();
    let fot_for_task = fot.clone();
    let cfg_for_task = valid_cfg.clone();
    let outer_handle = tokio::spawn(async move {
        run_ble_ota_with_progress(
            ble_for_task,
            &fot_for_task,
            cancel_ctx,
            &cfg_for_task,
            Some(cancel_tx),
        )
        .await
    });

    // 等待进入 HoldingPostCommit 后立即 abort 外层任务。
    loop {
        cancel_rx.changed().await.unwrap();
        if matches!(cancel_rx.borrow().state, OtaState::HoldingPostCommit { .. }) {
            outer_handle.abort();
            break;
        }
    }
    let _ = outer_handle.await;

    // 推进虚拟时钟 4,500 ms：连接必须仍保持不断开！
    tokio::time::advance(Duration::from_millis(4_500)).await;
    tokio::task::yield_now().await;
    assert!(
        cancel_ble.is_connected(),
        "外层任务取消后 4.5 s 内绝不允许主动断开 BLE 连接"
    );
    assert!(cancel_ble.ble_disconnected_at().is_none());

    // 再推进 1,000 ms（累计 5.5 s >= 5.0 s）：保连期满后守卫安全收尾并发布 Completed 终态（CRIT-03）。
    tokio::time::advance(Duration::from_millis(1_000)).await;
    tokio::task::yield_now().await;
    let cancel_hold = cancel_ble
        .post_commit_hold_duration()
        .expect("保连期满后守卫应安全收尾");
    assert!(cancel_hold >= Duration::from_millis(5_000));
    assert!(
        matches!(
            cancel_rx.borrow().state,
            OtaState::Completed {
                blocks_written: 1_674
            }
        ),
        "外层取消后保连守卫结束时必须发布 Completed 终态，防止订阅端卡死在 HoldingPostCommit，实际为 {:?}",
        cancel_rx.borrow().state
    );
    let _ = std::fs::remove_file(&cancel_receipt);
}

#[tokio::test(start_paused = true)]
async fn async_ota_handles_low_mtu_wrong_ack_seq_error_codes_and_core_model_mismatch() {
    let fot = build_default_synthetic_fot();
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    // 1. GAIA CORE 型号不匹配必须刷前拦截。
    let wrong_model_ble = Arc::new(
        InMemoryMockTransport::new(FirmwareTrack::Stock125)
            .with_device_model_name("MOONDROP littlewhite"),
    );
    let r1 = unique_receipt_path("wrong-model");
    assert!(matches!(
        run_ble_ota(
            wrong_model_ble,
            &fot,
            OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: Some(r1.clone()),
            },
            &cfg
        )
        .await,
        Err(OtaError::CoreModelMismatch { .. })
    ));
    let _ = std::fs::remove_file(&r1);

    // 2. 低 MTU（23 -> 20 B 载荷）完整 1,674 块刷写成功。
    let low_mtu_ble =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125).with_negotiated_mtu(23));
    let r2 = unique_receipt_path("low-mtu");
    let rep = run_ble_ota(
        low_mtu_ble,
        &fot,
        OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(r2.clone()),
        },
        &cfg,
    )
    .await
    .unwrap();
    assert_eq!(rep.blocks_written, 1_674);
    let _ = std::fs::remove_file(&r2);

    // 3. 注入第 5 块错序 ACK 与第 3 块读回 CRC 错误（0x0B）。
    let wrong_seq_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    wrong_seq_ble.inject_ota_wrong_ack_seq(5, 0xEE);
    let r3 = unique_receipt_path("wrong-seq");
    assert!(matches!(
        run_ble_ota(
            wrong_seq_ble,
            &fot,
            OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: Some(r3.clone()),
            },
            &cfg
        )
        .await,
        Err(OtaError::Machine(
            mm3a_fot::OtaMachineError::BlockSeqMismatch { block: 5, .. }
        ))
    ));
    let _ = std::fs::remove_file(&r3);

    let err_code_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    err_code_ble.inject_ota_block_error(3, 0x0B);
    let r4 = unique_receipt_path("err-0b");
    assert!(matches!(
        run_ble_ota(
            err_code_ble,
            &fot,
            OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: Some(r4.clone()),
            },
            &cfg
        )
        .await,
        Err(OtaError::Machine(mm3a_fot::OtaMachineError::DeviceError {
            block: Some(3),
            code: mm3a_fot::OtaDeviceErrorCode::ReadbackCrcMismatch
        }))
    ));
    let _ = std::fs::remove_file(&r4);
}

#[tokio::test(start_paused = true)]
async fn flash_fot_ble_rejects_when_hid_attached_even_if_ctx_claims_disconnected() {
    let fot = build_default_synthetic_fot();
    let receipt_path = unique_receipt_path("usb-still-attached");
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        ControllerTiming::fast_for_tests(),
    );

    let err = ctrl
        .flash_fot_ble(
            &fot,
            OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: Some(receipt_path.clone()),
            },
            &cfg,
            None,
        )
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        CoreError::Ota(OtaError::UsbCableStillConnected)
    ));

    // 真正卸载 HID 句柄后，纯 BLE OTA 允许放行并成功完成。
    ctrl.detach_hid().await;
    assert_eq!(ctrl.transport_status().await, (false, true));
    let report = ctrl
        .flash_fot_ble(
            &fot,
            OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: Some(receipt_path.clone()),
            },
            &cfg,
            None,
        )
        .await
        .unwrap();
    assert_eq!(report.blocks_written, 1_674);
    let _ = std::fs::remove_file(&receipt_path);
}

#[tokio::test(start_paused = true)]
async fn async_ota_post_commit_hold_guard_executes_even_when_receipt_path_is_unwritable() {
    let fot = build_default_synthetic_fot();
    let receipt_path = unique_receipt_path("unwritable-commit");
    let cfg = OtaConfig {
        // 使用 1 ms 节流让 start_paused 虚拟时钟在块传输期间让出调度权，便于中途替换回执路径为目录。
        packet_pacing_ms: 1,
        ..OtaConfig::default()
    };
    let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let (tx, mut rx) = watch::channel(OtaProgress::default());
    let ctx = OtaPreFlightContext {
        current_source: InputSource::Bluetooth,
        usb_cable_disconnected: true,
        ac_power_stable: true,
        receipt_path: Some(receipt_path.clone()),
    };

    let ble_task = ble.clone();
    let fot_task = fot.clone();
    let ota_handle = tokio::spawn(async move {
        run_ble_ota_with_progress(ble_task, &fot_task, ctx, &cfg, Some(tx)).await
    });

    // 待 transfer_pending 回执落盘后（首个让出点位于 Authenticating 之后），将目标文件替换为同名目录，
    // 使收到 90 8B FF 后的 commit_confirmed 落盘必然失败。
    loop {
        rx.changed().await.unwrap();
        if matches!(
            rx.borrow().state,
            OtaState::ReceiptSynced
                | OtaState::Authenticating
                | OtaState::Handshaking
                | OtaState::StreamingBlocks { .. }
        ) {
            let _ = std::fs::remove_file(&receipt_path);
            std::fs::create_dir(&receipt_path).unwrap();
            break;
        }
    }

    let res = ota_handle.await.unwrap();
    let _ = std::fs::remove_dir_all(&receipt_path);
    assert!(
        matches!(res, Err(OtaError::ReceiptIo { .. })),
        "回执落盘失败应显式返回 ReceiptIo，实际为 {res:?}"
    );
    let hold = ble
        .post_commit_hold_duration()
        .expect("即使回执写入失败，也必须在保连满 >= 5 s 后才断开 BLE");
    assert!(
        hold >= Duration::from_millis(5_000),
        "期望保连 >= 5000 ms，实际为 {hold:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn ble_ff15_ota_v2_lite_flash_and_stock_125_rollback_e2e_with_post_commit_hold() {
    use mm3a_fot::{builtin_patch_bundle, detect_fot_profile_from_bytes, repack_fot, unpack_fot};

    let stock_fot = build_default_synthetic_fot();
    let unpacked = unpack_fot(&stock_fot).unwrap();
    let mut lite_xcod = unpacked.xcod;
    // 真实官方 1.2.5 基线的 29 处代码洞全零；合成镜像默认填充 0x55，构造 v2-lite 镜像前须清零代码洞以通过未覆盖洞位全零校验。
    for cave in &mm3a_fot::baseline_manifest().unwrap().code_caves {
        let (start, end_incl) = cave.xcod_range().unwrap();
        lite_xcod[start..=end_incl].fill(0);
    }
    let lite_bundle = builtin_patch_bundle("v2-lite", false).unwrap();
    for chunk in &lite_bundle.patches {
        let start = chunk.xcod_offset as usize;
        let end = start + chunk.patch_bytes.len();
        lite_xcod[start..end].copy_from_slice(&chunk.patch_bytes);
    }
    let v2_lite_fot = repack_fot(&stock_fot, &lite_xcod, Some(&unpacked.xres)).unwrap();
    assert_eq!(
        detect_fot_profile_from_bytes(&v2_lite_fot).unwrap(),
        (Some("v2-lite"), false)
    );

    // 1. 误标高通 1.2.2（1,701,412 B）必须被预检直接拦截
    let mut bad_122 = vec![0_u8; 1_701_412];
    bad_122[..8].copy_from_slice(b"APPUHDR5");
    let receipt_bad = unique_receipt_path("v2-lite-bad-122");
    let err_122 = validate_ota_preflight(
        &bad_122,
        &OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(receipt_bad),
        },
        &OtaConfig::default(),
    )
    .unwrap_err();
    assert!(matches!(
        err_122,
        OtaError::InvalidFotImage(mm3a_fot::FotError::MislabeledQualcommImage { .. })
    ));

    // 2. 刷入 v2-lite：完整 1,674 块 + 终块 90 8B FF + >= 5 s 保连 + commit_confirmed 回执
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };
    let receipt_up = unique_receipt_path("v2-lite-upgrade");
    let ble_up = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let rep_up = run_ble_ota(
        ble_up.clone(),
        &v2_lite_fot,
        OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(receipt_up.clone()),
        },
        &cfg,
    )
    .await
    .unwrap();
    assert_eq!(rep_up.blocks_written, 1_674);
    assert_eq!(rep_up.final_ack_hex, "908bff");
    assert!(rep_up.post_commit_hold_ms >= 5_000);
    assert!(
        ble_up.post_commit_hold_duration().unwrap() >= Duration::from_millis(5_000),
        "刷入 v2-lite 后保连时长必须 >= 5 s"
    );
    let receipt_up_text = std::fs::read_to_string(&receipt_up).unwrap();
    assert!(receipt_up_text.contains("\"commit_confirmed\""));
    let _ = std::fs::remove_file(&receipt_up);

    // 3. 回滚至官方 1.2.5：真实硬件须处于蓝牙输入源，完整 1,674 块 + 终块 90 8B FF + >= 5 s 保连
    let receipt_rb = unique_receipt_path("v2-lite-rollback");
    let ble_rb = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    ble_rb
        .write_gaia(&mm3a_protocol::gaia::f23_set_input_source(
            InputSource::Bluetooth,
        ))
        .await
        .unwrap();
    let _ = ble_rb.drain_stale_gaia_notifications(8).await.unwrap();
    let rep_rb = run_ble_ota(
        ble_rb.clone(),
        &stock_fot,
        OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(receipt_rb.clone()),
        },
        &cfg,
    )
    .await
    .unwrap();
    assert_eq!(rep_rb.blocks_written, 1_674);
    assert_eq!(rep_rb.final_ack_hex, "908bff");
    assert!(
        ble_rb.post_commit_hold_duration().unwrap() >= Duration::from_millis(5_000),
        "回滚 1.2.5 后保连时长必须 >= 5 s"
    );
    let receipt_rb_text = std::fs::read_to_string(&receipt_rb).unwrap();
    assert!(receipt_rb_text.contains("\"commit_confirmed\""));
    let _ = std::fs::remove_file(&receipt_rb);
}

#[test]
fn ota_default_config_uses_corebluetooth_safe_packet_pacing() {
    let cfg = OtaConfig::default();
    assert_eq!(cfg.packet_pacing_ms, ota::OTA_DEFAULT_PACKET_PACING_MS);
    assert_eq!(cfg.packet_pacing_ms, 20);
}

#[tokio::test]
async fn flash_fot_ble_evicts_handle_when_write_ota_times_out_and_disconnects() {
    use mm3a_transport::{BleDeviceIdentity, BleTransport, BoxFuture};
    use std::sync::atomic::AtomicBool;

    struct TimeoutOtaBleTransport {
        inner: InMemoryMockTransport,
        connected: AtomicBool,
    }

    impl TimeoutOtaBleTransport {
        fn new() -> Self {
            let inner = InMemoryMockTransport::new(FirmwareTrack::V2Full);
            inner.set_input_source_for_test(InputSource::Bluetooth);
            Self {
                inner,
                connected: AtomicBool::new(true),
            }
        }
    }

    impl BleTransport for TimeoutOtaBleTransport {
        fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            BleTransport::write_gaia(&self.inner, pdu)
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            BleTransport::read_gaia_notification(&self.inner, timeout_ms)
        }

        fn write_ota<'a>(&'a self, _data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            Box::pin(async move {
                self.connected.store(false, Ordering::Release);
                Err(TransportError::Timeout { timeout_ms: 10_000 })
            })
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

    let ble = Arc::new(TimeoutOtaBleTransport::new());
    let ctrl = Mm3aController::with_timing(None, Some(ble), ControllerTiming::fast_for_tests());
    let fot = build_default_synthetic_fot();
    let receipt_path = unique_receipt_path("write-ota-timeout");
    let ctx = OtaPreFlightContext {
        current_source: InputSource::Bluetooth,
        usb_cable_disconnected: true,
        ac_power_stable: true,
        receipt_path: Some(receipt_path.clone()),
    };
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    let err = ctrl.flash_fot_ble(&fot, ctx, &cfg, None).await.unwrap_err();
    assert!(matches!(
        err,
        CoreError::Ota(OtaError::Transport(TransportError::Timeout {
            timeout_ms: 10_000
        }))
    ));
    assert_eq!(
        ctrl.transport_status().await,
        (false, false),
        "write_ota 超时断连后必须立即驱逐陈旧 BLE 句柄，绝不锁死后续重连"
    );
    let _ = std::fs::remove_file(&receipt_path);
}

struct DirtyPeqBleTransport {
    inner: InMemoryMockTransport,
    tx_order: std::sync::Mutex<Vec<String>>,
    pending_gaia_rsp: std::sync::Mutex<Option<Vec<u8>>>,
    gaia_timeout: bool,
    dirty_band_idx: u8,
    rewritten_bands: std::sync::Mutex<Vec<mm3a_protocol::PeqBand>>,
    auth_sent: std::sync::atomic::AtomicBool,
}

impl BleTransport for DirtyPeqBleTransport {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), TransportError>> {
        use mm3a_protocol::{EqPreset, PeqBand, gaia};
        Box::pin(async move {
            if self.gaia_timeout
                && pdu.len() >= 4
                && pdu[2] == mm3a_protocol::GaiaFeature::Eq.request_byte()
            {
                return Err(TransportError::Timeout { timeout_ms: 500 });
            }
            if pdu.len() >= 4
                && pdu[2] == mm3a_protocol::GaiaFeature::Eq.request_byte()
                && pdu[3] == gaia::gaia_ops::F5_GET_PEQ_ALL
            {
                self.tx_order.lock().unwrap().push("f5_get_peq".to_owned());
                let mut payload = vec![0x00, 0x07, 0x00, 0x00];
                for idx in 0..8_u8 {
                    let band = if idx == self.dirty_band_idx {
                        PeqBand::off(idx)
                    } else {
                        PeqBand::flat(idx, 1000)
                    };
                    payload.extend_from_slice(&band.freq_hz.to_be_bytes());
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let q_q12 = (f64::from(band.q) * 4096.0).round() as u16;
                    payload.extend_from_slice(&q_q12.to_be_bytes());
                    payload.push(band.filter_type.to_internal_byte());
                    payload.extend_from_slice(&0_i16.to_be_bytes());
                }
                let mut rsp = vec![
                    0x00,
                    0x1D,
                    mm3a_protocol::GaiaFeature::Eq.response_byte(),
                    gaia::gaia_ops::F5_GET_PEQ_ALL,
                ];
                rsp.extend_from_slice(&payload);
                *self.pending_gaia_rsp.lock().unwrap() = Some(rsp);
                return Ok(());
            }
            if let Ok((_, band, _)) = gaia::decode_f5_peq_band_request_ext(pdu) {
                self.tx_order
                    .lock()
                    .unwrap()
                    .push(format!("f5_set_band_{}", band.index));
                self.rewritten_bands.lock().unwrap().push(band);
            } else if pdu == gaia::f31_eq_save_flash().as_slice() {
                self.tx_order.lock().unwrap().push("f31_save".to_owned());
            } else if pdu == gaia::f5_set_eq_preset(EqPreset::Monitor).as_slice() {
                self.tx_order
                    .lock()
                    .unwrap()
                    .push("f5_set_monitor".to_owned());
            }
            self.inner.write_gaia(pdu).await
        })
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        let injected = self.pending_gaia_rsp.lock().unwrap().take();
        if let Some(rsp) = injected {
            return Box::pin(async move { Ok(Some(rsp)) });
        }
        self.inner.read_gaia_notification(timeout_ms)
    }

    fn write_ota<'a>(
        &'a self,
        chunk: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), TransportError>> {
        if !self.auth_sent.swap(true, Ordering::SeqCst) {
            self.tx_order.lock().unwrap().push("ota_auth".to_owned());
        }
        self.inner.write_ota(chunk)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.inner.read_ota_notification(timeout_ms)
    }

    fn negotiated_mtu(&self) -> usize {
        self.inner.negotiated_mtu()
    }

    fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
        BleTransport::identity(&self.inner)
    }

    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }

    fn disconnect(&self) -> mm3a_transport::BoxFuture<'_, Result<(), TransportError>> {
        self.inner.disconnect()
    }
}

#[tokio::test(start_paused = true)]
async fn rollback_ota_sanitizes_dirty_off_bands_and_switches_to_monitor_before_auth() {
    use mm3a_protocol::FilterType;
    use std::sync::Mutex;

    let fot = build_default_synthetic_fot();
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    let receipt_ok = unique_receipt_path("pre-rollback-sanitize");
    let inner_ok = InMemoryMockTransport::new(FirmwareTrack::V2Full);
    inner_ok
        .write_gaia(&mm3a_protocol::gaia::f23_set_input_source(
            InputSource::Bluetooth,
        ))
        .await
        .unwrap();
    let _ = inner_ok.drain_stale_gaia_notifications(8).await.unwrap();
    let ble_ok = Arc::new(DirtyPeqBleTransport {
        inner: inner_ok,
        tx_order: Mutex::new(Vec::new()),
        pending_gaia_rsp: Mutex::new(None),
        gaia_timeout: false,
        dirty_band_idx: 2,
        rewritten_bands: Mutex::new(Vec::new()),
        auth_sent: std::sync::atomic::AtomicBool::new(false),
    });
    let rep = run_ble_ota(
        ble_ok.clone(),
        &fot,
        OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(receipt_ok.clone()),
        },
        &cfg,
    )
    .await
    .unwrap();
    assert_eq!(rep.blocks_written, 1_674);
    let _ = std::fs::remove_file(&receipt_ok);

    let order = ble_ok.tx_order.lock().unwrap().clone();
    let auth_pos = order.iter().position(|s| s == "ota_auth").unwrap();
    let monitor_pos = order
        .iter()
        .position(|s| s == "f5_set_monitor")
        .expect("回滚前必须发送 F5 0x0A03 0x00 (Monitor)");
    let save_pos = order
        .iter()
        .position(|s| s == "f31_save")
        .expect("V2Full 清洗脏段后必须发 F31 op 0x10 落盘");
    assert!(monitor_pos < auth_pos);
    assert!(save_pos < monitor_pos);
    {
        let rewritten = ble_ok.rewritten_bands.lock().unwrap();
        assert_eq!(rewritten.len(), 8);
        assert!(rewritten.iter().all(|b| b.filter_type != FilterType::Off));
        assert_eq!(rewritten[2].filter_type, FilterType::Peaking);
    }

    let receipt_fail = unique_receipt_path("pre-rollback-fail");
    let inner_fail = InMemoryMockTransport::new(FirmwareTrack::V2Full);
    inner_fail
        .write_gaia(&mm3a_protocol::gaia::f23_set_input_source(
            InputSource::Bluetooth,
        ))
        .await
        .unwrap();
    let _ = inner_fail.drain_stale_gaia_notifications(8).await.unwrap();
    let ble_fail = Arc::new(DirtyPeqBleTransport {
        inner: inner_fail,
        tx_order: Mutex::new(Vec::new()),
        pending_gaia_rsp: Mutex::new(None),
        gaia_timeout: true,
        dirty_band_idx: 2,
        rewritten_bands: Mutex::new(Vec::new()),
        auth_sent: std::sync::atomic::AtomicBool::new(false),
    });
    let err = run_ble_ota(
        ble_fail.clone(),
        &fot,
        OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(receipt_fail.clone()),
        },
        &cfg,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, OtaError::PreRollbackSanitizeFailed { .. }));
    assert!(!ble_fail.auth_sent.load(Ordering::SeqCst));
    let _ = std::fs::remove_file(&receipt_fail);
}
