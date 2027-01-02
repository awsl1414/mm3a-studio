//! PEQ 防爆音回滚、Flash 磨损防护与预增益测试。

use std::sync::Arc;
use std::sync::atomic::Ordering;

use mm3a_protocol::constants::{HID_REPORT_LEN, PRE_GAIN_MUTE_Q88};
use mm3a_protocol::{FilterType, FirmwareTrack, HidCommand, PeqBand};
use mm3a_transport::{InMemoryMockTransport, TransportError};

use super::make_valid_bands;
use crate::*;

#[tokio::test]
async fn flash_wear_guard_blocks_rapid_0x23_on_stock125_and_allows_on_v2() {
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl = Mm3aController::with_timing(
        Some(stock_mock.clone()),
        Some(stock_mock),
        ControllerTiming::fast_for_tests(),
    );
    let caps = stock_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(caps.track, FirmwareTrack::Stock125);

    assert!(matches!(
        stock_ctrl
            .set_pre_gain_db(-10.0, PreGainWritePurpose::InteractiveVolume)
            .await,
        Err(CoreError::FlashWearGuardBlocked { .. })
    ));

    stock_ctrl
        .set_pre_gain_db(-3.0, PreGainWritePurpose::PeqHeadroom)
        .await
        .unwrap();
    assert!(matches!(
        stock_ctrl
            .set_pre_gain_db(-3.5, PreGainWritePurpose::PeqHeadroom)
            .await,
        Err(CoreError::FlashWearGuardBlocked { .. })
    ));

    for track in [
        FirmwareTrack::V2Lite,
        FirmwareTrack::V2Full,
        FirmwareTrack::V2Debug,
    ] {
        let v2_mock = Arc::new(InMemoryMockTransport::new(track));
        let v2_ctrl = Mm3aController::with_timing(
            Some(v2_mock.clone()),
            Some(v2_mock),
            ControllerTiming::fast_for_tests(),
        );
        v2_ctrl.probe_capabilities().await.unwrap();
        for step in 0..8_i16 {
            v2_ctrl
                .set_pre_gain_db(-f32::from(step), PreGainWritePurpose::InteractiveVolume)
                .await
                .unwrap();
        }
    }
}

#[tokio::test]
async fn apply_peq_bands_validates_indices_sends_single_0x01_and_restores_on_mid_failure() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl.probe_capabilities().await.unwrap();

    // 预设初始 PRE_GAIN = -2.0 dB (-120 in 1/60 dB)。
    ctrl.set_pre_gain_db(-2.0, PreGainWritePurpose::InteractiveVolume)
        .await
        .unwrap();
    assert_eq!(mock.current_pre_gain_60th(), -120);

    // 1. 重复索引必须在前置校验阶段直接拒收，不产生任何硬件写入。
    let mut dup_bands = make_valid_bands();
    dup_bands[3].index = 2;
    assert!(matches!(
        ctrl.apply_peq_bands(&dup_bands, 48_000.0, true).await,
        Err(CoreError::InvalidPeqBands { .. })
    ));

    // 2. 注入第 4 段写入失败：必须自动恢复进入前的 -2.0 dB，绝不残留 -128 dB 静音。
    mock.fail_peq_band_write(Some(4));
    let valid_bands = make_valid_bands();
    assert!(matches!(
        ctrl.apply_peq_bands(&valid_bands, 48_000.0, true).await,
        Err(CoreError::Transport(TransportError::Timeout { .. }))
    ));
    assert_eq!(mock.current_pre_gain_60th(), -120);

    // 3. 解除故障注入：正常写入并验证 v2 仅发送单次 HID 0x01（不再发多余 0x04）。
    mock.fail_peq_band_write(None);
    let log_before = mock.hid_tx_log().len();
    let headroom = ctrl
        .apply_peq_bands(&valid_bands, 48_000.0, true)
        .await
        .unwrap();
    assert!((-4.1..=-3.95).contains(&headroom));

    let tx = &mock.hid_tx_log()[log_before..];
    // V2Full 具备 18 段硬件能力：下发 8 段会自动补齐 8..=17 为 Off，彻底清除旧 18 段残留。
    // 序列：0x23 GET + 0x23 duck(-128dB) + 18×0x09 + 0x23 restore + 0x23 GET 对账 + 单次 0x01
    assert_eq!(tx.len(), 23);
    assert_eq!(tx[1][2], HidCommand::PreGain.as_u8());
    assert_eq!(i16::from_le_bytes([tx[1][4], tx[1][5]]), PRE_GAIN_MUTE_Q88);
    assert_eq!(tx[22][2], HidCommand::EqSaveFlash.as_u8());
    assert!(
        tx.iter()
            .all(|f| f[2] != HidCommand::OffsetSaveFlash.as_u8())
    );

    // 4. 完整读回 18 段并验证 8..=17 均为 Off，同时验证纯 BLE 18 段写入 + F31 op 0x10 刷盘与旧版 v2-full 降级为 8 段。
    let readback = ctrl.read_all_peq_bands().await.unwrap();
    assert_eq!(readback.len(), 18);
    assert_eq!(readback[8].filter_type, FilterType::Off);
    assert_eq!(readback[17].filter_type, FilterType::Off);

    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ble_ctrl = Mm3aController::with_timing(
        None,
        Some(ble_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    let ble_caps = ble_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(ble_caps.max_peq_bands, 18);
    let mut bands_18: Vec<PeqBand> = (0..18_u8)
        .map(|i| PeqBand {
            index: i,
            freq_hz: 40 + u16::from(i) * 120,
            q: 1.5,
            gain_db: if i == 17 { -2.5 } else { 0.0 },
            filter_type: FilterType::Peaking,
        })
        .collect();
    bands_18[9].gain_db = 3.0;
    let ble_pg = ble_ctrl
        .apply_peq_bands(&bands_18, 48_000.0, true)
        .await
        .unwrap();
    assert!((-3.1..=-2.4).contains(&ble_pg), "got {ble_pg}");
    assert_eq!(ble_mock.nvram_write_count(), 1);
    let ble_readback = ble_ctrl.read_all_peq_bands().await.unwrap();
    assert_eq!(ble_readback.len(), 18);
    assert!((ble_readback[9].gain_db - 3.0).abs() < 0.05);
    assert!((ble_readback[17].gain_db - (-2.5)).abs() < 0.05);

    let legacy_usb =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_legacy_8band_v2full(true));
    let legacy_ctrl =
        Mm3aController::with_timing(Some(legacy_usb), None, ControllerTiming::fast_for_tests());
    let legacy_caps = legacy_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(legacy_caps.track, FirmwareTrack::V2Full);
    assert_eq!(legacy_caps.max_peq_bands, 8);
    assert!(matches!(
        legacy_ctrl
            .apply_peq_bands(&bands_18, 48_000.0, false)
            .await,
        Err(CoreError::InvalidPeqBandCount {
            expected: 8,
            actual: 18
        })
    ));
}

#[tokio::test]
async fn stock125_master_volume_and_mute_return_flash_wear_guard_blocked() {
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl = Mm3aController::with_timing(
        Some(stock_mock.clone()),
        Some(stock_mock),
        ControllerTiming::fast_for_tests(),
    );
    stock_ctrl.probe_capabilities().await.unwrap();

    assert!(matches!(
        stock_ctrl.set_master_volume(10, None).await,
        Err(CoreError::FlashWearGuardBlocked { .. })
    ));
    assert!(matches!(
        stock_ctrl.set_master_volume(10, Some(true)).await,
        Err(CoreError::FlashWearGuardBlocked { .. })
    ));

    // v2-lite 具备 UAC FU2 且无原厂 Flash 磨损缺陷，仅缺少 HID 0x24，应报 UnsupportedByFirmwareTrack。
    let lite_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    let lite_ctrl = Mm3aController::with_timing(
        Some(lite_mock.clone()),
        Some(lite_mock),
        ControllerTiming::fast_for_tests(),
    );
    lite_ctrl.probe_capabilities().await.unwrap();
    assert!(matches!(
        lite_ctrl.set_master_volume(10, None).await,
        Err(CoreError::UnsupportedByFirmwareTrack { .. })
    ));
}

#[tokio::test]
async fn apply_peq_bands_restores_prev_pre_gain_when_final_reconcile_fails() {
    use mm3a_transport::{BoxFuture, HidTransport, PhysicalDeviceIdentity};
    use std::sync::atomic::AtomicUsize;

    /// 包装 `InMemoryMockTransport`，仅令第二次 `HID 0x23 GET`（末尾余量写后对账）超时。
    struct FailSecondPreGainRead {
        inner: Arc<InMemoryMockTransport>,
        pre_gain_reads: AtomicUsize,
    }

    impl HidTransport for FailSecondPreGainRead {
        fn write_report<'a>(
            &'a self,
            frame: &'a [u8; HID_REPORT_LEN],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            Box::pin(async move {
                if frame[1] == mm3a_protocol::constants::HID_OP_READ
                    && frame[2] == HidCommand::PreGain.as_u8()
                {
                    let n = self.pre_gain_reads.fetch_add(1, Ordering::SeqCst);
                    if n == 2 {
                        // 第 0 次为初始 set_pre_gain 对账，第 1 次为 duck 前读取，第 2 次为末尾余量对账：吞掉该读请求触发超时。
                        return Ok(());
                    }
                }
                self.inner.write_report(frame).await
            })
        }

        fn read_report(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
            self.inner.read_report(timeout_ms)
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            HidTransport::identity(self.inner.as_ref())
        }
    }

    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let wrapped = Arc::new(FailSecondPreGainRead {
        inner: mock.clone(),
        pre_gain_reads: AtomicUsize::new(0),
    });
    let ctrl = Mm3aController::with_timing(Some(wrapped), None, ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.unwrap();

    ctrl.set_pre_gain_db(-2.0, PreGainWritePurpose::InteractiveVolume)
        .await
        .unwrap();
    assert_eq!(mock.current_pre_gain_60th(), -120);

    let bands = make_valid_bands();
    let err = ctrl
        .apply_peq_bands(&bands, 48_000.0, true)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        CoreError::Transport(TransportError::Timeout { .. })
    ));
    // 末尾 write_pre_gain_and_reconcile 失败后必须自动恢复进入前的 -2.0 dB，绝不残留 -128 dB 静音。
    assert_eq!(mock.current_pre_gain_60th(), -120);
}

#[tokio::test]
async fn apply_peq_bands_with_pre_gain_writes_conservative_pre_gain_before_usb_flash_save() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl =
        Mm3aController::with_timing(Some(mock.clone()), None, ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.unwrap();

    let mut bands: Vec<PeqBand> = (0..18)
        .map(|idx| PeqBand::flat(idx, 60 + u16::from(idx) * 200))
        .collect();
    bands[0].gain_db = 4.0;

    let applied = ctrl
        .apply_peq_bands_with_pre_gain(&bands, 48_000.0, Some(-10.0), true)
        .await
        .unwrap();
    assert!((applied - (-10.0)).abs() < 1e-4);
    assert_eq!(mock.current_pre_gain_60th(), -600);

    // 严格核验线序：最终 -10.0 dB PRE_GAIN 写入必须早于单次 HID 0x01 EqSaveFlash 落盘。
    let tx = mock.hid_tx_log();
    let save_positions: Vec<usize> = tx
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            f[1] == mm3a_protocol::constants::HID_OP_WRITE
                && f[2] == mm3a_protocol::HidCommand::EqSaveFlash.as_u8()
        })
        .map(|(i, _)| i)
        .collect();
    assert_eq!(save_positions.len(), 1, "应仅发送单次 HID 0x01 落盘");
    let save_pos = save_positions[0];

    let final_pg_write_pos = tx
        .iter()
        .enumerate()
        .rev()
        .find(|(_, f)| {
            f[1] == mm3a_protocol::constants::HID_OP_WRITE
                && f[2] == mm3a_protocol::HidCommand::PreGain.as_u8()
        })
        .map(|(i, _)| i)
        .expect("必须存在 PRE_GAIN 写入帧");
    assert!(
        final_pg_write_pos < save_pos,
        "最终 PRE_GAIN ({final_pg_write_pos}) 必须在 HID 0x01 ({save_pos}) 之前写入"
    );
}

#[tokio::test]
async fn apply_peq_bands_ble_18band_ducks_index7_and_applies_conservative_pre_gain_on_final_frame()
{
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl =
        Mm3aController::with_timing(None, Some(mock.clone()), ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.unwrap();

    let mut bands: Vec<PeqBand> = (0..18)
        .map(|idx| PeqBand::flat(idx, 60 + u16::from(idx) * 200))
        .collect();
    bands[0].gain_db = 4.0;

    let applied = ctrl
        .apply_peq_bands_with_pre_gain(&bands, 48_000.0, Some(-10.0), true)
        .await
        .unwrap();
    assert!((applied - (-10.0)).abs() < 1e-4);
    assert_eq!(mock.current_pre_gain_60th(), -600);

    let f5_frames: Vec<(f32, PeqBand, bool)> = mock
        .gaia_tx_log()
        .into_iter()
        .filter_map(|pdu| mm3a_protocol::gaia::decode_f5_peq_band_request_ext(&pdu).ok())
        .collect();
    assert_eq!(f5_frames.len(), 18, "纯 BLE 应连续下发全部 18 段 PEQ");

    // 越过触发固件 stock_eq_apply 的第 8 段（index=7）及前 17 段期间必须携带防削波预闪避预增益。
    let (pg_idx7, band_idx7, _) = f5_frames[7];
    assert_eq!(band_idx7.index, 7);
    assert!(
        pg_idx7 <= -22.0,
        "index=7 中间帧应携带预闪避预增益（<= -22 dB），实际为 {pg_idx7} dB"
    );
    for (idx, (pg, band, _)) in f5_frames.iter().enumerate().take(17) {
        assert_eq!(usize::from(band.index), idx);
        assert!(
            *pg <= -22.0,
            "第 {idx} 段中间帧应携带预闪避预增益，实际为 {pg} dB"
        );
    }

    // 末帧（index=17）恢复最终保守手动预增益 -10.0 dB，绝不静默丢弃。
    let (pg_last, band_last, _) = f5_frames[17];
    assert_eq!(band_last.index, 17);
    assert!(
        (pg_last - (-10.0)).abs() < 0.05,
        "末帧必须恢复最终 -10.0 dB 预增益，实际为 {pg_last} dB"
    );
}

#[tokio::test]
async fn stock125_ble_apply_peq_activates_custom_preset_and_sanitizes_off_slots() {
    for track in [FirmwareTrack::Stock125, FirmwareTrack::V2Lite] {
        let mock = Arc::new(InMemoryMockTransport::new(track));
        let ctrl = Mm3aController::with_timing(
            None,
            Some(mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        mock.set_input_source_for_test(mm3a_protocol::InputSource::Bluetooth);
        ctrl.probe_capabilities().await.unwrap();
        assert_eq!(
            ctrl.read_device_snapshot("1.2.5").await.unwrap().eq_preset,
            mm3a_protocol::EqPreset::Monitor
        );

        let mut bands = make_valid_bands();
        bands[2] = PeqBand::off(2);
        // 仅传 6 段验证 6..7 补齐也不会生成 Off (0xFF)
        let short_bands = &bands[..6];
        ctrl.apply_peq_bands(short_bands, 48_000.0, true)
            .await
            .unwrap();

        let tx_log = mock.gaia_tx_log();
        let f5_bands: Vec<(f32, PeqBand, bool)> = tx_log
            .iter()
            .filter_map(|pdu| mm3a_protocol::gaia::decode_f5_peq_band_request_ext(pdu).ok())
            .collect();
        assert_eq!(f5_bands.len(), 8);
        for (_, b, _) in &f5_bands {
            assert_ne!(
                b.filter_type,
                FilterType::Off,
                "{track:?} 段 {} 不得发送 Off (0xFF)",
                b.index
            );
        }
        assert_eq!(f5_bands[2].1.filter_type, FilterType::Peaking);
        assert_eq!(f5_bands[2].1.freq_hz, 1_000);
        assert!((f5_bands[2].1.q - 0.75).abs() < 0.01);
        assert_eq!(f5_bands[6].1.filter_type, FilterType::Peaking);
        assert_eq!(f5_bands[7].1.filter_type, FilterType::Peaking);

        // 写完 Band 7 后必须补发 F5 0x0A03 0x3F 激活 CustomPeq
        let last_f5_band_pos = tx_log
            .iter()
            .rposition(|pdu| mm3a_protocol::gaia::decode_f5_peq_band_request_ext(pdu).is_ok())
            .unwrap();
        let activate_pos = tx_log
            .iter()
            .rposition(|pdu| {
                pdu == &mm3a_protocol::gaia::f5_set_eq_preset(mm3a_protocol::EqPreset::CustomPeq)
            })
            .expect("Stock125/V2Lite 纯 BLE 应用 PEQ 后必须补发 F5 0x0A03 0x3F");
        assert!(activate_pos > last_f5_band_pos);
        assert_eq!(
            ctrl.read_device_snapshot("1.2.5").await.unwrap().eq_preset,
            mm3a_protocol::EqPreset::CustomPeq
        );
    }
}

#[tokio::test]
async fn stock125_usb_apply_peq_never_writes_minus_128db_mute_to_flash() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let ctrl =
        Mm3aController::with_timing(Some(mock.clone()), None, ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.unwrap();

    let mut bands = make_valid_bands();
    bands[3] = PeqBand::off(3);
    let log_before = mock.hid_tx_log().len();
    let final_pg = ctrl.apply_peq_bands(&bands, 48_000.0, true).await.unwrap();
    assert!((-4.1..=-3.95).contains(&final_pg));

    let tx = &mock.hid_tx_log()[log_before..];
    for frame in tx {
        if frame[1] == mm3a_protocol::constants::HID_OP_WRITE
            && frame[2] == HidCommand::PreGain.as_u8()
        {
            let q88 = i16::from_le_bytes([frame[4], frame[5]]);
            assert_ne!(
                q88, PRE_GAIN_MUTE_Q88,
                "Stock125 USB apply_peq 严禁向 HID 0x23 写入 -128.0 dB 落盘 Flash"
            );
        }
        if frame[1] == mm3a_protocol::constants::HID_OP_WRITE
            && frame[2] == HidCommand::PeqBand.as_u8()
        {
            assert_ne!(
                frame[14],
                FilterType::Off.as_u8(),
                "Stock125 USB HID 0x09 段 {} 严禁发送 Off",
                frame[5]
            );
        }
    }
    let pg_writes = tx
        .iter()
        .filter(|f| {
            f[1] == mm3a_protocol::constants::HID_OP_WRITE && f[2] == HidCommand::PreGain.as_u8()
        })
        .count();
    assert_eq!(
        pg_writes, 1,
        "Stock125 USB apply_peq 仅应写入 1 次最终 PRE_GAIN"
    );
}

#[tokio::test(start_paused = true)]
async fn read_all_peq_bands_spaces_consecutive_hid_reads_cooperatively() {
    use std::sync::Mutex;
    use tokio::time::Instant;

    use mm3a_transport::{BoxFuture, HidTransport, PhysicalDeviceIdentity};

    struct TimestampSpyHid {
        inner: InMemoryMockTransport,
        peq_read_times: Mutex<Vec<Instant>>,
    }

    impl HidTransport for TimestampSpyHid {
        fn write_report<'a>(
            &'a self,
            frame: &'a [u8; HID_REPORT_LEN],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            if frame[0] == 0x4B
                && frame[1] == mm3a_protocol::constants::HID_OP_READ
                && frame[2] == HidCommand::PeqBand.as_u8()
            {
                self.peq_read_times
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(Instant::now());
            }
            self.inner.write_report(frame)
        }

        fn read_report(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
            self.inner.read_report(timeout_ms)
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            HidTransport::identity(&self.inner)
        }
    }

    assert_eq!(
        ControllerTiming::default().peq_read_gap_ms,
        crate::session::DEFAULT_PEQ_READ_GAP_MS
    );
    assert_eq!(ControllerTiming::default().peq_read_gap_ms, 6);
    assert_eq!(ControllerTiming::fast_for_tests().peq_read_gap_ms, 0);

    let spy = Arc::new(TimestampSpyHid {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        peq_read_times: Mutex::new(Vec::new()),
    });
    let mut timing = ControllerTiming::fast_for_tests();
    timing.peq_read_gap_ms = 4;
    let ctrl = Mm3aController::with_timing(Some(spy.clone()), None, timing);
    ctrl.probe_capabilities().await.unwrap();

    let bands = ctrl.read_all_peq_bands().await.unwrap();
    assert_eq!(bands.len(), 18);

    let times = spy
        .peq_read_times
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(times.len(), 18);
    let span = times[17].saturating_duration_since(times[0]);
    assert!(
        span >= std::time::Duration::from_millis(55),
        "18 段 PEQ 协作回读总跨度应覆盖 17 个让步间隔（预期 >=55ms），实际：{span:?}"
    );
}
