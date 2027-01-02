//! 纯 BLE F31/F23 切源、重试退避、保活与断连驱逐测试。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use mm3a_protocol::{EqPreset, FirmwareTrack, InputSource, PersistenceMode};
use mm3a_transport::{BleTransport, InMemoryMockTransport, TransportError};

use crate::*;

#[tokio::test]
async fn set_lr_reverse_ble_fallback_errors_on_timeout_instead_of_ok() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    mock.set_ble_gaia_timeout(true);
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        ControllerTiming::fast_for_tests(),
    );
    // Stock125 上 HID 0x30 不可用，自动回退 BLE F30；超时必须显式报错。
    assert!(matches!(
        ctrl.set_lr_reverse(true).await,
        Err(CoreError::BleResponseTimeout { .. })
    ));
}

#[tokio::test]
async fn ble_only_f31_boot_config_volume_led_and_sleep_roundtrip() {
    let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::new(None, Some(ble));
    let caps = ctrl
        .probe_capabilities()
        .await
        .expect("纯 BLE v2-full 探测应成功");
    assert!(caps.supports_ble_gaia_f31);
    assert_eq!(caps.master_vol_max, 100);

    let boot_cfg = ctrl
        .read_boot_config()
        .await
        .expect("纯 BLE 应经 GAIA F31 op 0x08 读取开机配置");
    assert_eq!(boot_cfg.boot_default_source, None);

    ctrl.set_master_volume(73, Some(false))
        .await
        .expect("纯 BLE F31 设置精细主音量应成功");
    ctrl.set_led_config(&mm3a_protocol::LedConfig::from_mode(
        mm3a_protocol::LedMode::VuRhythm,
        64,
        [56, 189, 248],
        false,
    ))
    .await
    .expect("纯 BLE F31 设置 LED VU 律动应成功");
    ctrl.set_auto_sleep(true)
        .await
        .expect("纯 BLE F31 设置自动休眠应成功");

    let snap = ctrl
        .read_v2_snapshot("1.2.5-v2")
        .await
        .expect("纯 BLE F31 op 0x07 快照读回应成功");
    assert_eq!(snap.master_volume, 73);
    assert_eq!(snap.master_volume_max, 100);
    assert!(!snap.muted);
    assert_eq!(snap.led.mode, mm3a_protocol::LedMode::VuRhythm);
    assert!(!snap.led.custom_rgb_enabled);
    assert_eq!(snap.led.brightness, 64);
    assert_eq!((snap.led.r, snap.led.g, snap.led.b), (56, 189, 248));
    assert!(snap.sleep.auto_sleep_enabled);

    // 旧版 16 档纯 BLE 固件：探测 master_vol_max == 16，拒绝 17 档写入。
    let legacy_ble =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_master_vol_max(16));
    let legacy_ctrl = Mm3aController::new(None, Some(legacy_ble));
    let legacy_caps = legacy_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(legacy_caps.master_vol_max, 16);
    assert!(legacy_ctrl.set_master_volume(17, None).await.is_err());
    let legacy_snap = legacy_ctrl.read_v2_snapshot("1.2.5-v2").await.unwrap();
    assert_eq!(legacy_snap.master_volume_max, 16);
}

#[tokio::test]
async fn ble_only_stock125_and_v2lite_probe_preserve_meta_and_read_live_snapshot() {
    // 模拟真实原厂 1.2.5 纯 BLE 行为：F31/F23 静默无回包，F0 返回型号与版本，
    // F5/F14/F16/F30 返回真实只读状态。
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    // 预设为实机观测到的组合态：CustomPeq(0x3F)、LDAC 开、提示音未静音、L/R 未互换。
    BleTransport::write_gaia(
        &*stock_mock,
        &mm3a_protocol::gaia::f5_set_eq_preset(EqPreset::CustomPeq),
    )
    .await
    .unwrap();
    let _ = BleTransport::read_gaia_notification(&*stock_mock, 50).await;
    BleTransport::write_gaia(&*stock_mock, &mm3a_protocol::gaia::f16_set_ldac(true))
        .await
        .unwrap();
    let _ = BleTransport::read_gaia_notification(&*stock_mock, 50).await;

    let stock_ctrl =
        Mm3aController::with_timing(None, Some(stock_mock), ControllerTiming::fast_for_tests());
    let caps = stock_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(caps.track, FirmwareTrack::Stock125);
    assert!(caps.has_stock_pre_gain_flash_wear_bug);
    assert_eq!(
        stock_ctrl.probed_model_name().as_deref(),
        Some("MOONDROP MM3A")
    );
    assert_eq!(
        stock_ctrl.probed_firmware_version().as_deref(),
        Some("1.2.5")
    );

    let snap = stock_ctrl.read_device_snapshot("fallback").await.unwrap();
    assert_eq!(snap.track, FirmwareTrack::Stock125);
    assert_eq!(snap.firmware_version, "1.2.5");
    assert_eq!(snap.source, InputSource::Bluetooth);
    assert_eq!(snap.internal_mode, InputSource::Bluetooth.internal_mode());
    assert_eq!(snap.eq_preset, EqPreset::CustomPeq);
    assert!(snap.ldac_hires);
    assert!(!snap.lr_reverse);
    assert!(!snap.prompt_tone_muted);

    // 验证 BLE 必回包超时策略：生产默认 250 ms 放宽至 1,000 ms，测试 50 ms 保持 50 ms。
    assert_eq!(
        probe::ble_mandatory_read_timeout_ms(session::DEFAULT_HID_READ_TIMEOUT_MS),
        1_000
    );
    assert_eq!(probe::ble_mandatory_read_timeout_ms(50), 50);
    assert_eq!(probe::ble_mandatory_read_timeout_ms(1_500), 1_500);

    // 模拟 v2-lite 纯 BLE：F31 静默、F23 返回真实输入源、F30/F5/F14/F16 完整回读。
    let lite_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    BleTransport::write_gaia(
        &*lite_mock,
        &mm3a_protocol::gaia::f23_set_input_source(InputSource::Optical),
    )
    .await
    .unwrap();
    let _ = BleTransport::read_gaia_notification(&*lite_mock, 50).await;

    let lite_ctrl =
        Mm3aController::with_timing(None, Some(lite_mock), ControllerTiming::fast_for_tests());
    let lite_caps = lite_ctrl.probe_capabilities().await.unwrap();
    assert_eq!(lite_caps.track, FirmwareTrack::V2Lite);
    let lite_snap = lite_ctrl
        .read_device_snapshot("1.2.5-v2-lite")
        .await
        .unwrap();
    assert_eq!(lite_snap.track, FirmwareTrack::V2Lite);
    assert_eq!(lite_snap.source, InputSource::Optical);
    assert_eq!(
        lite_snap.internal_mode,
        InputSource::Optical.internal_mode()
    );

    // disconnect_ble 清空已探测元数据并断开 BLE 句柄。
    stock_ctrl.disconnect_ble().await;
    assert_eq!(stock_ctrl.probed_model_name(), None);
    assert_eq!(stock_ctrl.probed_firmware_version(), None);
    assert_eq!(stock_ctrl.transport_status().await, (false, false));
}

#[tokio::test]
async fn ble_f23_set_accepts_four_byte_empty_payload_ack_on_v2_lite_and_full() {
    for track in [FirmwareTrack::V2Lite, FirmwareTrack::V2Full] {
        let mock = Arc::new(InMemoryMockTransport::new(track));
        let ctrl = Mm3aController::with_timing(
            None,
            Some(mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        let caps = ctrl.probe_capabilities().await.unwrap();
        assert_eq!(caps.track, track);

        // InMemoryMockTransport 现按实机固件发送 4 字节空载荷 ACK (00 1D 2F 02)。
        ctrl.set_input_source(InputSource::Aux).await.unwrap();
        let snap = ctrl.read_device_snapshot("1.2.5").await.unwrap();
        assert_eq!(snap.source, InputSource::Aux);

        ctrl.set_input_source(InputSource::Bluetooth).await.unwrap();
        let snap_bt = ctrl.read_device_snapshot("1.2.5").await.unwrap();
        assert_eq!(snap_bt.source, InputSource::Bluetooth);
    }
}

struct DelayedStaleBleTransport {
    inner: Arc<InMemoryMockTransport>,
    pending_delay_ms: std::sync::Mutex<u64>,
    injected_before_match: std::sync::Mutex<std::collections::VecDeque<Vec<u8>>>,
}

impl BleTransport for DelayedStaleBleTransport {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        use mm3a_protocol::{GaiaFeature, gaia_ops};
        Box::pin(async move {
            let is_i2c_reinit = (pdu.len() >= 4
                && pdu[2] == GaiaFeature::LrReverse.request_byte()
                && pdu[3] == gaia_ops::F30_SET_LR_REVERSE)
                || (pdu.len() >= 6
                    && pdu[2] == GaiaFeature::UnifiedV2.request_byte()
                    && pdu[3] == gaia_ops::F31_ACOUSTIC_CAL);
            *self
                .pending_delay_ms
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                if is_i2c_reinit { 600 } else { 0 };
            BleTransport::write_gaia(&*self.inner, pdu).await
        })
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        Box::pin(async move {
            // 仅在真正等待响应时注入迟到包（timeout_ms == 0 的写前排空不消耗它们，
            // 用于精确模拟「写入后、目标回包前」到达的迟到通知）。
            if timeout_ms > 0
                && let Some(stale) = self
                    .injected_before_match
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pop_front()
            {
                return Ok(Some(stale));
            }
            let delay_ms = if timeout_ms > 0 {
                std::mem::take(
                    &mut *self
                        .pending_delay_ms
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                )
            } else {
                0
            };
            if delay_ms > 0 {
                if delay_ms > timeout_ms {
                    tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
                    return Ok(None);
                }
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            BleTransport::read_gaia_notification(&*self.inner, timeout_ms).await
        })
    }

    fn write_ota<'a>(
        &'a self,
        data: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        BleTransport::write_ota(&*self.inner, data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        BleTransport::read_ota_notification(&*self.inner, timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
        BleTransport::identity(&*self.inner)
    }

    fn negotiated_mtu(&self) -> usize {
        BleTransport::negotiated_mtu(&*self.inner)
    }

    fn is_connected(&self) -> bool {
        BleTransport::is_connected(&*self.inner)
    }

    fn disconnect(
        &self,
    ) -> mm3a_transport::BoxFuture<'_, Result<(), mm3a_transport::TransportError>> {
        BleTransport::disconnect(&*self.inner)
    }
}

struct V2LiteM1BleTransport {
    inner: Arc<InMemoryMockTransport>,
    in_bt_mode: std::sync::Mutex<bool>,
    blocked_attempts: std::sync::Mutex<Vec<(u8, u8)>>,
}

impl BleTransport for V2LiteM1BleTransport {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        use mm3a_protocol::GaiaFeature;
        use mm3a_protocol::constants::BLE_ATT_ERR_INSUFFICIENT_AUTH;
        use mm3a_transport::TransportError;

        Box::pin(async move {
            let is_bt = *self
                .in_bt_mode
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let allowed_non_bt_f0 = pdu.len() == 4
                && pdu[2] == GaiaFeature::Core.request_byte()
                && matches!(
                    pdu[3],
                    mm3a_protocol::gaia_ops::F0_GET_API_FEATURES
                        | mm3a_protocol::gaia_ops::F0_GET_DEVICE_NAME
                        | mm3a_protocol::gaia_ops::F0_GET_FIRMWARE_VERSION
                );
            let allowed_non_bt = pdu.len() >= 4
                && (pdu[2] == GaiaFeature::AudioResource.request_byte() || allowed_non_bt_f0);
            if !is_bt && !allowed_non_bt {
                self.blocked_attempts
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((pdu[2], pdu[3]));
                return Err(TransportError::BleAttRejected {
                    att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                    operation: "GAIA_RX_1101",
                    hint: "v2-lite M1+C1 非蓝牙背景态仅放行 F23 与 4 B 只读 F0 CORE",
                });
            }
            if pdu.len() >= 5
                && pdu[2] == GaiaFeature::AudioResource.request_byte()
                && pdu[3] == mm3a_protocol::gaia_ops::F23_SET_INPUT_SOURCE
            {
                *self
                    .in_bt_mode
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    pdu[4] == InputSource::Bluetooth.as_u8();
            }
            BleTransport::write_gaia(&*self.inner, pdu).await
        })
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        BleTransport::read_gaia_notification(&*self.inner, timeout_ms)
    }

    fn write_ota<'a>(
        &'a self,
        data: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        BleTransport::write_ota(&*self.inner, data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        BleTransport::read_ota_notification(&*self.inner, timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
        BleTransport::identity(&*self.inner)
    }

    fn negotiated_mtu(&self) -> usize {
        BleTransport::negotiated_mtu(&*self.inner)
    }

    fn is_connected(&self) -> bool {
        BleTransport::is_connected(&*self.inner)
    }

    fn disconnect(
        &self,
    ) -> mm3a_transport::BoxFuture<'_, Result<(), mm3a_transport::TransportError>> {
        BleTransport::disconnect(&*self.inner)
    }
}

#[tokio::test(start_paused = true)]
async fn ble_i2c_reinit_commands_succeed_past_250ms_and_skip_stale_notifications() {
    let inner = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let delayed = Arc::new(DelayedStaleBleTransport {
        inner: inner.clone(),
        pending_delay_ms: std::sync::Mutex::new(0),
        injected_before_match: std::sync::Mutex::new(std::collections::VecDeque::new()),
    });
    // 使用生产默认 ControllerTiming（含 2,500 ms BLE I2C 重初始化超时）。
    let ctrl =
        Mm3aController::with_timing(None, Some(delayed.clone()), ControllerTiming::default());
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );

    // 1. 600 ms 慢速 F30 SET LR_REVERSE 与 F31 op 0x0F (LR_BALANCE / MONO_DOWNMIX off) 均须成功。
    ctrl.set_lr_reverse(true).await.unwrap();
    let (l_db, r_db) = ctrl.set_lr_balance(-1.5, -3.0, false).await.unwrap();
    assert!((l_db - (-1.5)).abs() < 0.05);
    assert!((r_db - (-3.0)).abs() < 0.05);
    assert!(ctrl.set_mono_downmix(true).await.unwrap());
    assert!(!ctrl.set_mono_downmix(false).await.unwrap());

    // 2. 在 MONO_DOWNMIX 请求后、真实回包前注入不匹配的 F30 与 F31 op 0x0F sub=0x01 迟到包，
    //    确认被安全跳过而不污染目标指令。
    {
        let mut q = delayed
            .injected_before_match
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        q.push_back(vec![0x00, 0x1D, 0x3D, 0x02, 0xFF, 0x01]);
        q.push_back(vec![0x00, 0x1D, 0x3F, 0x0F, 0x01, 0x00, 0x00, 0x00, 0x00]);
    }
    assert!(ctrl.set_mono_downmix(true).await.unwrap());

    // 3. 在快照查询前注入迟到的 F30 通知，确认快照仍能精准读回真实状态。
    delayed
        .injected_before_match
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push_back(vec![0x00, 0x1D, 0x3D, 0x02, 0xFF, 0x01]);
    let snap = ctrl.read_device_snapshot("1.2.5").await.unwrap();
    assert!(snap.lr_reverse);
    assert_eq!(snap.track, FirmwareTrack::V2Full);

    // 4. 有界防死循环保护：超过 64 条无关通知洪泛时有界退出返回超时，不无限自旋。
    {
        let mut q = delayed
            .injected_before_match
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for _ in 0..80 {
            q.push_back(vec![0x00, 0x1D, 0x3D, 0x02, 0xFF, 0x00]);
        }
    }
    let flood_err = ctrl.read_device_snapshot("1.2.5").await.unwrap_err();
    assert!(matches!(flood_err, CoreError::BleResponseTimeout { .. }));
}

#[tokio::test]
async fn v2_lite_non_bt_snapshot_handles_m1_blocked_non_f23_queries_gracefully() {
    let inner = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    let lite_m1 = Arc::new(V2LiteM1BleTransport {
        inner: inner.clone(),
        in_bt_mode: std::sync::Mutex::new(true),
        blocked_attempts: std::sync::Mutex::new(Vec::new()),
    });
    let ctrl = Mm3aController::with_timing(
        None,
        Some(lite_m1.clone()),
        ControllerTiming::fast_for_tests(),
    );
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Lite
    );

    // 切入 Aux 非蓝牙背景态：M1+C1 仅放行 F23 与 4 B 只读 F0 CORE，拦截 F5/F14/F16/F30。
    ctrl.set_input_source(InputSource::Aux).await.unwrap();
    let aux_snap = ctrl.read_device_snapshot("1.2.5-v2-lite").await.unwrap();
    assert_eq!(aux_snap.track, FirmwareTrack::V2Lite);
    assert_eq!(aux_snap.source, InputSource::Aux);
    assert_eq!(aux_snap.internal_mode, InputSource::Aux.internal_mode());
    assert!(
        lite_m1
            .blocked_attempts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_empty(),
        "v2-lite 确认处于 Aux 非蓝牙背景态后不应再发送被 M1+C1 拦截的 F5/F14/F16/F30 查询"
    );

    // 切回蓝牙后立即恢复完整只读快照采集。
    ctrl.set_input_source(InputSource::Bluetooth).await.unwrap();
    ctrl.set_eq_preset(EqPreset::Music).await.unwrap();
    let bt_snap = ctrl.read_device_snapshot("1.2.5-v2-lite").await.unwrap();
    assert_eq!(bt_snap.source, InputSource::Bluetooth);
    assert_eq!(bt_snap.eq_preset, EqPreset::Music);
}

struct RecordingF23BleTransport {
    inner: Arc<InMemoryMockTransport>,
    remaining_in_progress: std::sync::Mutex<usize>,
    recorded_pdus: std::sync::Mutex<Vec<Vec<u8>>>,
    injected_responses: std::sync::Mutex<std::collections::VecDeque<Vec<u8>>>,
    disconnected_after_f23_writes: std::sync::Mutex<Option<usize>>,
    f23_write_count: std::sync::Mutex<usize>,
    connected: AtomicBool,
}

impl RecordingF23BleTransport {
    fn new(track: FirmwareTrack, in_progress_count: usize) -> Self {
        Self {
            inner: Arc::new(InMemoryMockTransport::new(track)),
            remaining_in_progress: std::sync::Mutex::new(in_progress_count),
            recorded_pdus: std::sync::Mutex::new(Vec::new()),
            injected_responses: std::sync::Mutex::new(std::collections::VecDeque::new()),
            disconnected_after_f23_writes: std::sync::Mutex::new(None),
            f23_write_count: std::sync::Mutex::new(0),
            connected: AtomicBool::new(true),
        }
    }

    fn recorded(&self) -> Vec<Vec<u8>> {
        self.recorded_pdus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl BleTransport for RecordingF23BleTransport {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), TransportError>> {
        use mm3a_protocol::{GaiaFeature, gaia_ops};
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            self.recorded_pdus
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(pdu.to_vec());

            let is_f23_set = pdu.len() >= 4
                && pdu[2] == GaiaFeature::AudioResource.request_byte()
                && pdu[3] == gaia_ops::F23_SET_INPUT_SOURCE;
            if is_f23_set {
                let count = {
                    let mut c = self
                        .f23_write_count
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    *c += 1;
                    *c
                };
                let drop_threshold = *self
                    .disconnected_after_f23_writes
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if drop_threshold.is_some_and(|n| count >= n) {
                    self.connected.store(false, Ordering::Release);
                    return Err(TransportError::Disconnected);
                }
                let inject_busy = {
                    let mut rem = self
                        .remaining_in_progress
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if *rem > 0 {
                        *rem -= 1;
                        true
                    } else {
                        false
                    }
                };
                if inject_busy {
                    self.injected_responses
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push_back(vec![
                            0x00,
                            0x1D,
                            GaiaFeature::AudioResource.response_byte(),
                            gaia_ops::F23_SET_INPUT_SOURCE
                                | mm3a_protocol::constants::GAIA_OP_ERROR_BIT,
                            mm3a_protocol::constants::GAIA_ERR_IN_PROGRESS,
                        ]);
                    return Ok(());
                }
            }
            BleTransport::write_gaia(&*self.inner, pdu).await
        })
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            if let Some(pkt) = self
                .injected_responses
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop_front()
            {
                return Ok(Some(pkt));
            }
            BleTransport::read_gaia_notification(&*self.inner, timeout_ms).await
        })
    }

    fn write_ota<'a>(
        &'a self,
        data: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), TransportError>> {
        BleTransport::write_ota(&*self.inner, data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        BleTransport::read_ota_notification(&*self.inner, timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
        BleTransport::identity(&*self.inner)
    }

    fn negotiated_mtu(&self) -> usize {
        BleTransport::negotiated_mtu(&*self.inner)
    }

    fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    fn disconnect(&self) -> mm3a_transport::BoxFuture<'_, Result<(), TransportError>> {
        Box::pin(async move {
            self.connected.store(false, Ordering::Release);
            BleTransport::disconnect(&*self.inner).await
        })
    }
}

#[tokio::test]
async fn ble_f23_set_retries_on_gaia_0x07_in_progress_and_succeeds_on_third_attempt() {
    let ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 2));
    let ctrl =
        Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::fast_for_tests());
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );

    ctrl.set_input_source(InputSource::Optical).await.unwrap();
    let f23_count = ble
        .recorded()
        .iter()
        .filter(|p| {
            p.len() >= 4
                && p[2] == mm3a_protocol::GaiaFeature::AudioResource.request_byte()
                && p[3] == mm3a_protocol::gaia_ops::F23_SET_INPUT_SOURCE
        })
        .count();
    assert_eq!(f23_count, 3, "前两次返回 0x07 IN_PROGRESS，第 3 次成功");
    let snap = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    assert_eq!(snap.source, InputSource::Optical);
}

#[tokio::test]
async fn ble_f23_set_fails_cleanly_after_five_consecutive_0x07_in_progress() {
    let ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 10));
    let ctrl =
        Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::fast_for_tests());
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );

    let err = ctrl.set_input_source(InputSource::Coax).await.unwrap_err();
    assert!(matches!(
        err,
        CoreError::Protocol(mm3a_protocol::ProtocolError::GaiaOperationInProgress { .. })
    ));
    let f23_count = ble
        .recorded()
        .iter()
        .filter(|p| {
            p.len() >= 4
                && p[2] == mm3a_protocol::GaiaFeature::AudioResource.request_byte()
                && p[3] == mm3a_protocol::gaia_ops::F23_SET_INPUT_SOURCE
        })
        .count();
    assert_eq!(f23_count, 4, "1 次首发 + 3 次有界重试 = 4 次，严禁死循环");
}

#[tokio::test]
async fn pure_ble_v2_full_switch_to_usb_relies_on_fw_f23_volatile_keepalive_without_dirtying_boot_cfg()
 {
    use mm3a_protocol::{GaiaFeature, gaia_ops};

    let ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 0));
    let ctrl =
        Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::fast_for_tests());
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );

    // 先设置开机默认源与提示音静音，并确保 V2_FLAG_USB_KEEPALIVE 初始为 false。
    let before = ctrl
        .set_boot_config_with_persistence(
            Some(InputSource::Aux),
            mm3a_protocol::V2_FLAG_PROMPT_TONE_MUTED | mm3a_protocol::V2_FLAG_USB_KEEPALIVE,
            mm3a_protocol::V2_FLAG_PROMPT_TONE_MUTED,
            PersistenceMode::Persistent,
        )
        .await
        .unwrap();
    assert!(!before.usb_keepalive_enabled());
    assert_eq!(before.boot_default_source, Some(InputSource::Aux));
    assert!(before.prompt_tone_muted);

    ble.recorded_pdus
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();

    // BUG-FW2 宿主配套修复：纯 BLE 切至 USB DAC 直接单包发送 F23 SET(Usb)，
    // 由固件 v2_f23_ble_usb_keepalive 原子武装易失位（0x2BBDF bit 3），
    // 严禁下发 F31 op 0x09 persist=0 污染 0x2BBE3 NVRAM 镜像导致后续持久保存泄漏。
    ctrl.set_input_source(InputSource::Usb).await.unwrap();

    let recorded = ble.recorded();
    let seq: Vec<(u8, u8)> = recorded
        .iter()
        .filter(|p| p.len() >= 4)
        .map(|p| (p[2], p[3]))
        .collect();
    assert_eq!(
        seq,
        vec![(
            GaiaFeature::AudioResource.request_byte(),
            gaia_ops::F23_SET_INPUT_SOURCE
        )]
    );

    let (ram_armed, _, _) = ctrl.volatile_bt_session_state_for_test().await;
    assert!(
        ram_armed,
        "纯 BLE F23 SET USB 成功后本地会话应标记易失 USB 保活已武装"
    );

    let after = ctrl.read_boot_config().await.unwrap();
    assert!(
        !after.usb_keepalive_enabled(),
        "纯 BLE 切 USB 不得污染 v2_cfg_t.flags bit5（防止后续 LED/休眠保存将其永久泄漏至 Flash 0xC0）"
    );
    assert_eq!(
        after.boot_default_source,
        Some(InputSource::Aux),
        "纯 BLE 切 USB 不得覆盖既有开机默认输入源"
    );
    assert!(
        after.prompt_tone_muted,
        "纯 BLE 切 USB 不得覆盖既有提示音静音位"
    );
}

#[tokio::test]
async fn bug_host1_attach_detach_hid_and_set_ldac_reset_volatile_bt_session_state() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl.probe_capabilities().await.unwrap();

    // 1. 在双链路上武装 usb_keepalive_ram_armed、multipoint_labs_enabled 与 ldac_enabled。
    let _ = ctrl
        .set_boot_config_with_persistence(
            None,
            mm3a_protocol::V2_FLAG_USB_KEEPALIVE,
            mm3a_protocol::V2_FLAG_USB_KEEPALIVE,
            PersistenceMode::Temporary,
        )
        .await
        .unwrap();
    let _ = ctrl.set_multipoint_labs(true, true, true).await.unwrap();
    assert_eq!(
        ctrl.volatile_bt_session_state_for_test().await,
        (true, true, Some(false))
    );

    // 2. attach_hid() 必须同步重置 usb_keepalive_ram_armed = false（修复 BUG-HOST1 #1）。
    ctrl.attach_hid(mock.clone()).await;
    assert_eq!(
        ctrl.volatile_bt_session_state_for_test().await,
        (false, false, None),
        "attach_hid 必须清零全部易失蓝牙会话状态含 usb_keepalive_ram_armed"
    );
    ctrl.probe_capabilities().await.unwrap();

    // 3. 重新武装后 detach_hid() 退回纯 BLE：必须清零全部三项状态（修复 BUG-HOST1 #2）。
    let _ = ctrl
        .set_boot_config_with_persistence(
            None,
            mm3a_protocol::V2_FLAG_USB_KEEPALIVE,
            mm3a_protocol::V2_FLAG_USB_KEEPALIVE,
            PersistenceMode::Temporary,
        )
        .await
        .unwrap();
    let _ = ctrl.set_multipoint_labs(true, true, true).await.unwrap();
    assert_eq!(
        ctrl.volatile_bt_session_state_for_test().await,
        (true, true, Some(false))
    );
    ctrl.detach_hid().await;
    assert_eq!(
        ctrl.volatile_bt_session_state_for_test().await,
        (false, false, None),
        "detach_hid 退回纯 BLE 时必须清零 multipoint/ldac/usb_keepalive_ram_armed"
    );

    // 4. 纯 BLE 下关闭一拖二、武装 usb_keepalive 后调用 set_ldac(true)（触发固件 sw_reset_kick(4) 重启）：
    //    必须清零 usb_keepalive_ram_armed 与 multipoint_labs_enabled（修复 BUG-HOST1 #3）。
    mock.set_input_source_for_test(InputSource::Bluetooth);
    ctrl.probe_capabilities().await.unwrap();
    let _ = ctrl.set_multipoint_labs(false, false, false).await.unwrap();
    ctrl.set_input_source(InputSource::Usb).await.unwrap();
    assert!(ctrl.volatile_bt_session_state_for_test().await.0);
    mock.set_input_source_for_test(InputSource::Bluetooth);
    ctrl.set_ldac(true).await.unwrap();
    assert_eq!(
        ctrl.volatile_bt_session_state_for_test().await,
        (false, false, Some(true)),
        "GAIA F16 SET 触发整机重启后必须清零 usb_keepalive_ram_armed 与 multipoint_labs_enabled"
    );
}

#[tokio::test]
async fn bug_h2_v2_full_pure_ble_static_config_cache_cuts_poll_pdus_and_invalidates_cleanly() {
    use mm3a_protocol::{GaiaFeature, gaia_ops};

    let ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 0));
    let ctrl =
        Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.unwrap();

    ctrl.set_auto_sleep(true).await.unwrap();
    ctrl.set_sleep_timeout(900).await.unwrap();
    let _ = ctrl
        .set_boot_config_with_persistence(
            Some(InputSource::Optical),
            mm3a_protocol::V2_FLAG_PROMPT_TONE_MUTED,
            mm3a_protocol::V2_FLAG_PROMPT_TONE_MUTED,
            PersistenceMode::Persistent,
        )
        .await
        .unwrap();
    ctrl.invalidate_ble_static_cache().await;
    ble.recorded_pdus
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();

    let take_ops = || -> Vec<(u8, u8)> {
        let mut guard = ble
            .recorded_pdus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ops = guard
            .iter()
            .filter(|p| p.len() >= 4)
            .map(|p| (p[2], p[3]))
            .collect();
        guard.clear();
        ops
    };

    // 1. 缓存冷启首次快照：拉取 op 0x07 + op 0x01 + op 0x08（3 次 GATT）。
    let snap1 = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    assert!(snap1.sleep.auto_sleep_enabled);
    assert_eq!(snap1.sleep.timeout_sec, 900);
    assert_eq!(snap1.boot_default_source, Some(InputSource::Optical));
    assert!(snap1.prompt_tone_muted);
    assert_eq!(
        take_ops(),
        vec![
            (
                GaiaFeature::UnifiedV2.request_byte(),
                gaia_ops::F31_GET_COMPACT_SNAPSHOT
            ),
            (
                GaiaFeature::UnifiedV2.request_byte(),
                gaia_ops::F31_GET_AUTO_SLEEP
            ),
            (
                GaiaFeature::UnifiedV2.request_byte(),
                gaia_ops::F31_GET_BOOT_CONFIG
            ),
        ]
    );

    // 2. 缓存命中：连续两次后台快照仅发单包 op 0x07（0 次 op 0x01/0x08）且数据完全一致。
    let snap2 = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    let snap3 = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    assert_eq!(snap2.sleep.timeout_sec, 900);
    assert_eq!(snap2.boot_default_source, Some(InputSource::Optical));
    assert!(snap3.prompt_tone_muted);
    assert_eq!(
        take_ops(),
        vec![
            (
                GaiaFeature::UnifiedV2.request_byte(),
                gaia_ops::F31_GET_COMPACT_SNAPSHOT
            ),
            (
                GaiaFeature::UnifiedV2.request_byte(),
                gaia_ops::F31_GET_COMPACT_SNAPSHOT
            ),
        ],
        "命中纯 BLE 静态配置缓存时每次快照仅允许发送单包 op 0x07"
    );

    // 3. 写命令复用缓存并刷新最新值：set_sleep_timeout(1200) 无需再发冗余 op 0x01。
    ctrl.set_sleep_timeout(1_200).await.unwrap();
    assert_eq!(
        take_ops(),
        vec![(
            GaiaFeature::UnifiedV2.request_byte(),
            gaia_ops::F31_SET_AUTO_SLEEP
        )],
        "缓存命中时 set_sleep_timeout 不应重复查询 op 0x01"
    );
    let snap4 = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    assert_eq!(snap4.sleep.timeout_sec, 1_200);
    let _ = take_ops();

    // 4. 休眠/唤醒代际推进自动使缓存失效，下次快照必须重拉 op 0x01 与 op 0x08。
    let _ = ctrl.invalidate_for_sleep();
    let _ = ctrl.reactivate();
    let _ = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    assert_eq!(
        take_ops().len(),
        3,
        "休眠唤醒代际推进后必须重新拉取静态配置"
    );
}

#[tokio::test]
async fn bug_h2_stock125_pure_ble_static_config_cache_cuts_poll_pdus_and_invalidates_cleanly() {
    use mm3a_protocol::{GaiaFeature, gaia_ops};

    let stock_ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::Stock125, 0));
    let stock_ctrl = Mm3aController::with_timing(
        None,
        Some(stock_ble.clone()),
        ControllerTiming::fast_for_tests(),
    );
    stock_ctrl.probe_capabilities().await.unwrap();

    let cold_snap = stock_ctrl.read_device_snapshot("1.2.5").await.unwrap();
    stock_ble
        .recorded_pdus
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();

    let warm_snap = stock_ctrl.read_device_snapshot("1.2.5").await.unwrap();
    let stock_warm_ops: Vec<(u8, u8)> = stock_ble
        .recorded()
        .iter()
        .filter(|p| p.len() >= 4)
        .map(|p| (p[2], p[3]))
        .collect();
    assert_eq!(
        stock_warm_ops,
        vec![(GaiaFeature::Eq.request_byte(), gaia_ops::F5_GET_EQ_PRESET)],
        "Stock125 纯 BLE 命中静态缓存后背景快照仅应发单包 F5 GET"
    );
    assert_eq!(warm_snap.lr_reverse, cold_snap.lr_reverse);
    assert_eq!(warm_snap.prompt_tone_muted, cold_snap.prompt_tone_muted);
    assert_eq!(warm_snap.ldac_hires, cold_snap.ldac_hires);

    // 写命令与显式缓存失效必须触发重拉，且读回更新后的硬件值。
    stock_ctrl.set_lr_reverse(true).await.unwrap();
    stock_ctrl.set_prompt_tone(true, 0).await.unwrap();
    stock_ble
        .recorded_pdus
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    let after_write = stock_ctrl.read_device_snapshot("1.2.5").await.unwrap();
    assert!(after_write.lr_reverse);
    assert!(after_write.prompt_tone_muted);
    let after_write_ops: Vec<(u8, u8)> = stock_ble
        .recorded()
        .iter()
        .filter(|p| p.len() >= 4)
        .map(|p| (p[2], p[3]))
        .collect();
    assert!(
        after_write_ops.contains(&(
            GaiaFeature::PromptTone.request_byte(),
            gaia_ops::F14_GET_PROMPT_TONE
        )),
        "set_prompt_tone 写后必须失效 legacy_prompt_tone_muted 并重拉 F14：{after_write_ops:?}"
    );

    stock_ctrl.invalidate_ble_static_cache().await;
    stock_ble
        .recorded_pdus
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    let _ = stock_ctrl.read_device_snapshot("1.2.5").await.unwrap();
    let after_inv_ops: Vec<(u8, u8)> = stock_ble
        .recorded()
        .iter()
        .filter(|p| p.len() >= 4)
        .map(|p| (p[2], p[3]))
        .collect();
    assert!(
        after_inv_ops.contains(&(
            GaiaFeature::LrReverse.request_byte(),
            gaia_ops::F30_GET_LR_REVERSE
        )) && after_inv_ops.contains(&(GaiaFeature::Ldac.request_byte(), gaia_ops::F16_GET_LDAC)),
        "invalidate_ble_static_cache 后必须完整重拉 F30/F14/F16：{after_inv_ops:?}"
    );
}

#[tokio::test]
async fn usb_hid_switch_to_usb_does_not_touch_f31_or_boot_config() {
    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(usb_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );
    let before = ctrl.read_boot_config().await.unwrap();
    assert!(!before.usb_keepalive_enabled());

    ctrl.set_input_source(InputSource::Usb).await.unwrap();

    let after = ctrl.read_boot_config().await.unwrap();
    assert!(
        !after.usb_keepalive_enabled(),
        "USB HID 切至 USB 不应额外改写 boot_config 的 USB 保活位"
    );
}

#[tokio::test(start_paused = true)]
async fn ble_switch_enforces_pacing_cooldown_and_evicts_handle_on_disconnect() {
    let ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 0));
    let mut timing = ControllerTiming::fast_for_tests();
    timing.input_switch_settle_ms = 40;
    let ctrl = Mm3aController::with_timing(None, Some(ble.clone()), timing);
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );

    let started = tokio::time::Instant::now();
    ctrl.set_input_source(InputSource::Aux).await.unwrap();
    ctrl.set_input_source(InputSource::Optical).await.unwrap();
    assert!(
        started.elapsed() >= Duration::from_millis(35),
        "连续 BLE F23 切源之间必须强制遵守最小冷却间隔"
    );
    assert!(
        session::should_backoff_background_poll(),
        "切源后必须刷新用户操作退避时间戳，避免后台 VU/快照轮询与切源过渡期冲突"
    );

    // 下一次 F23 写入触发 BLE 断连 -> 立即驱逐陈旧 BLE 句柄，不再滞留死引用。
    *ble.disconnected_after_f23_writes
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(3);
    let err = ctrl.set_input_source(InputSource::Coax).await.unwrap_err();
    assert!(matches!(
        err,
        CoreError::Transport(TransportError::Disconnected)
    ));
    assert_eq!(
        ctrl.transport_status().await,
        (false, false),
        "真实 BLE 断连后必须立即从会话驱逐陈旧 BLE 句柄"
    );
}

#[tokio::test]
async fn detach_and_replace_ble_explicitly_disconnects_previous_handle() {
    let first = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let second = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        None,
        Some(first.clone()),
        ControllerTiming::fast_for_tests(),
    );

    assert!(mm3a_transport::BleTransport::is_connected(&*first));
    ctrl.attach_ble(second.clone()).await;
    assert!(
        !mm3a_transport::BleTransport::is_connected(&*first),
        "attach_ble 替换旧 BLE 句柄时必须主动 disconnect 释放旧外设连接"
    );
    assert!(mm3a_transport::BleTransport::is_connected(&*second));

    ctrl.detach_ble().await;
    assert!(
        !mm3a_transport::BleTransport::is_connected(&*second),
        "detach_ble 必须显式 disconnect 释放底层 BLE 外设连接"
    );
    assert_eq!(ctrl.transport_status().await, (false, false));
}

#[tokio::test]
async fn pure_ble_switch_immediately_returns_disconnected_when_link_drops() {
    use std::sync::atomic::AtomicUsize;

    use mm3a_transport::{BleDeviceIdentity, BoxFuture};

    struct DroppingBleTransport {
        inner: InMemoryMockTransport,
        connected: AtomicBool,
        f23_write_count: AtomicUsize,
    }

    impl DroppingBleTransport {
        fn new() -> Self {
            Self {
                inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
                connected: AtomicBool::new(true),
                f23_write_count: AtomicUsize::new(0),
            }
        }
    }

    impl BleTransport for DroppingBleTransport {
        fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            let pdu_vec = pdu.to_vec();
            Box::pin(async move {
                if !self.connected.load(Ordering::Acquire) {
                    return Err(TransportError::Disconnected);
                }
                if pdu_vec.len() >= 4
                    && pdu_vec[2] == mm3a_protocol::GaiaFeature::AudioResource.request_byte()
                {
                    self.f23_write_count.fetch_add(1, Ordering::AcqRel);
                    // 模拟发送 F23 后底层链路立即断开（无响应且 connected 翻 false）。
                    self.connected.store(false, Ordering::Release);
                    return Ok(());
                }
                BleTransport::write_gaia(&self.inner, &pdu_vec).await
            })
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            Box::pin(async move {
                if !self.connected.load(Ordering::Acquire) {
                    return Ok(None);
                }
                BleTransport::read_gaia_notification(&self.inner, timeout_ms).await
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

    let ble = Arc::new(DroppingBleTransport::new());
    let ctrl =
        Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.unwrap();

    let err = ctrl.set_input_source(InputSource::Aux).await.unwrap_err();
    assert!(matches!(
        err,
        CoreError::Transport(TransportError::Disconnected)
    ));
    assert_eq!(
        ble.f23_write_count.load(Ordering::Acquire),
        1,
        "底层已真断连时必须立刻中止，严禁盲目重试"
    );
    assert_eq!(ctrl.transport_status().await, (false, false));
}

#[tokio::test]
async fn dual_transport_rapid_usb_to_aux_to_optical_detaches_hid_preserves_ble_and_capabilities() {
    let hid_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ble_mock = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 0));
    let ctrl = Mm3aController::with_timing(
        Some(hid_mock.clone()),
        Some(ble_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );
    assert_eq!(ctrl.transport_status().await, (true, true));
    assert!(!ctrl.needs_capability_probe());

    let hid_writes_before = hid_mock.hid_tx_log().len();

    // 第 1 次点击 USB -> AUX：经 HID 0x2D 下发后立即主动卸载失效 HID，但保留 BLE 与已探测能力。
    ctrl.set_input_source(InputSource::Aux).await.unwrap();
    assert_eq!(
        hid_mock.hid_tx_log().len(),
        hid_writes_before + 1,
        "第 1 次离开 USB 应经 HID 0x2D 下发"
    );
    assert_eq!(
        ctrl.transport_status().await,
        (false, true),
        "离开 USB 后必须立即释放死 HID 句柄并保留健康 BLE"
    );
    assert_eq!(ctrl.track(), FirmwareTrack::V2Full);
    assert!(
        !ctrl.needs_capability_probe(),
        "双链路退 USB 时物理设备未变，不得清空能力矩阵或要求复探"
    );
    assert_eq!(ble_mock.recorded().len(), 0);

    // 第 2 次快速点击 AUX -> 光纤：直接走健康 BLE GAIA F23，零误差、零死 HID 写入。
    ctrl.set_input_source(InputSource::Optical).await.unwrap();
    assert_eq!(
        hid_mock.hid_tx_log().len(),
        hid_writes_before + 1,
        "第 2 次切源绝不得再写向已失效 HID 句柄"
    );
    assert_eq!(ctrl.transport_status().await, (false, true));
    assert_eq!(
        ble_mock.recorded(),
        vec![mm3a_protocol::gaia::f23_set_input_source(
            InputSource::Optical
        )]
    );
}

#[tokio::test]
async fn dead_hid_handle_transparently_fails_over_to_healthy_ble_within_same_call() {
    use mm3a_transport::{BoxFuture, HidTransport, PhysicalDeviceIdentity};

    struct FailingHidTransport {
        inner: InMemoryMockTransport,
        fail_writes_with_disconnect: bool,
        write_attempts: std::sync::atomic::AtomicUsize,
    }

    impl HidTransport for FailingHidTransport {
        fn write_report<'a>(
            &'a self,
            frame: &'a [u8; 64],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            let is_input_switch = frame[0] == 0x4B && frame[1] == 0x01 && frame[2] == 0x2D;
            Box::pin(async move {
                if is_input_switch {
                    self.write_attempts.fetch_add(1, Ordering::AcqRel);
                    return if self.fail_writes_with_disconnect {
                        Err(TransportError::Disconnected)
                    } else {
                        Err(TransportError::Io {
                            message: "HID 写入失败：设备句柄已物理断开".to_owned(),
                        })
                    };
                }
                HidTransport::write_report(&self.inner, frame).await
            })
        }

        fn read_report(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; 64]>, TransportError>> {
            HidTransport::read_report(&self.inner, timeout_ms)
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            HidTransport::identity(&self.inner)
        }
    }

    for fail_with_disconnect in [false, true] {
        let failing_hid = Arc::new(FailingHidTransport {
            inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
            fail_writes_with_disconnect: fail_with_disconnect,
            write_attempts: std::sync::atomic::AtomicUsize::new(0),
        });
        let healthy_ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 0));
        let ctrl = Mm3aController::with_timing(
            Some(failing_hid.clone()),
            Some(healthy_ble.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();

        // 单次调用内 HID 写失败必须仅驱逐 HID 并当场透明回落 BLE F23，零报错零断联。
        ctrl.set_input_source(InputSource::Aux).await.unwrap();
        assert_eq!(failing_hid.write_attempts.load(Ordering::Acquire), 1);
        assert_eq!(ctrl.transport_status().await, (false, true));
        assert_eq!(ctrl.track(), FirmwareTrack::V2Full);
        assert!(!ctrl.needs_capability_probe());
        assert_eq!(
            healthy_ble.recorded(),
            vec![mm3a_protocol::gaia::f23_set_input_source(InputSource::Aux)]
        );
    }

    // 纯 USB（无 BLE）遇到死 HID 时，返回带 Hid 通道标记的错误，绝不误标为 BLE 错误。
    let pure_dead_hid = Arc::new(FailingHidTransport {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        fail_writes_with_disconnect: true,
        write_attempts: std::sync::atomic::AtomicUsize::new(0),
    });
    let pure_usb_ctrl = Mm3aController::with_timing(
        Some(pure_dead_hid),
        None,
        ControllerTiming::fast_for_tests(),
    );
    pure_usb_ctrl.probe_capabilities().await.unwrap();
    let err = pure_usb_ctrl
        .set_input_source(InputSource::Aux)
        .await
        .unwrap_err();
    assert!(err.is_hid_transport_error());
    assert!(!err.is_ble_transport_error());
    assert_eq!(
        err.transport_channel(),
        Some(crate::error::TransportChannel::Hid)
    );
}

#[tokio::test(start_paused = true)]
async fn ble_input_switch_cooldown_sleep_does_not_block_concurrent_status_or_volume_ops() {
    let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let mut timing = ControllerTiming::fast_for_tests();
    timing.input_switch_settle_ms = 200;
    let ctrl = Arc::new(Mm3aController::with_timing(None, Some(ble), timing));
    ctrl.probe_capabilities().await.unwrap();

    // 第 1 次 BLE 切源立即完成并记录冷却起点。
    ctrl.set_input_source(InputSource::Aux).await.unwrap();

    // 第 2 次 BLE 切源进入 200 ms 冷却期；期间不得持有 session.state 大锁。
    let switch_ctrl = Arc::clone(&ctrl);
    let switch_task =
        tokio::spawn(async move { switch_ctrl.set_input_source(InputSource::Optical).await });

    // 让 switch_task 进入锁外冷却 sleep，再发起并发快照与音量查询。
    tokio::task::yield_now().await;
    let concurrent_start = tokio::time::Instant::now();
    let snap = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    ctrl.set_master_volume(18, Some(false)).await.unwrap();
    let concurrent_elapsed = concurrent_start.elapsed();

    assert_eq!(snap.track, FirmwareTrack::V2Full);
    assert!(
        concurrent_elapsed < Duration::from_millis(50),
        "BLE 切源冷却等待不得持有 session.state 大锁，但并发操作阻塞了 {concurrent_elapsed:?}"
    );

    switch_task.await.unwrap().unwrap();
    assert!(
        concurrent_start.elapsed() >= Duration::from_millis(190),
        "第 2 次 BLE 切源仍须完整遵守 200 ms 硬件冷却间隔"
    );
}
