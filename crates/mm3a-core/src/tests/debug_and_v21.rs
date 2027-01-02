//! v2.1 蓝牙进阶、AutoEQ/APO 与 v2-debug HID 0x3E/ACM I2C 安全护栏测试。

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use mm3a_protocol::constants::HID_REPORT_LEN;
use mm3a_protocol::{AutoEqOptions, FirmwareTrack, FrPoint, TargetCurveProfile};
use mm3a_transport::{HidTransport, InMemoryMockTransport, TransportError};

use crate::*;

#[tokio::test]
async fn v21_commands_multipoint_ldac_mutex_and_capability_gates() {
    // 1. 原厂 Stock125 上所有 v2.1 独占命令必须返回 UnsupportedByFirmwareTrack。
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl = Mm3aController::with_timing(
        Some(stock_mock.clone()),
        Some(stock_mock),
        ControllerTiming::fast_for_tests(),
    );
    stock_ctrl.probe_capabilities().await.unwrap();
    assert!(
        stock_ctrl
            .read_vu_telemetry()
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        stock_ctrl
            .set_lr_balance(-1.0, 0.0, true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        stock_ctrl
            .set_mono_downmix(true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        stock_ctrl
            .set_bt_game_mode(true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );
    assert!(
        stock_ctrl
            .set_multipoint_labs(true, true, true)
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );

    // 2. v2-full 完整 v2.1 闭环。
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl.probe_capabilities().await.unwrap();

    let (l, r) = ctrl.set_lr_balance(-1.5, -0.25, true).await.unwrap();
    assert!((l - (-1.5)).abs() < 1e-4);
    assert!((r - (-0.25)).abs() < 1e-4);
    assert!(ctrl.set_lr_balance(0.5, 0.0, true).await.is_err());
    assert!(ctrl.set_lr_balance(-25.0, 0.0, true).await.is_err());

    assert!(ctrl.set_mono_downmix(true).await.unwrap());
    assert_eq!(ctrl.set_bt_game_mode(true).await.unwrap(), (true, 60));

    ctrl.bt_enter_pairing().await.unwrap();
    ctrl.bt_clear_pdl().await.unwrap();
    assert_eq!(mock.bt_pairing_trigger_count(), 1);
    assert_eq!(mock.bt_pdl_clear_count(), 1);
}

#[tokio::test]
async fn multipoint_labs_ldac_mutex_and_hid_0x05_confirmation_gate() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl.probe_capabilities().await.unwrap();
    assert_eq!(ctrl.set_bt_game_mode(true).await.unwrap(), (true, 60));

    // 1. 蓝牙一拖二 Labs 风险确认与 LDAC 互斥护栏。
    // 未确认实验室风险必须拒绝。
    let err_unack = ctrl
        .set_multipoint_labs(true, false, true)
        .await
        .unwrap_err();
    assert!(err_unack.is_invalid_input());

    // 当前 LDAC 为开且 disable_ldac_automatically=false 必须触发互斥拒绝。
    let err_conflict = ctrl
        .set_multipoint_labs(true, true, false)
        .await
        .unwrap_err();
    assert!(err_conflict.is_multipoint_ldac_conflict());

    // 自动关闭 LDAC 并开启一拖二成功，之后遥测应反映 link_count=2、codec=AAC(2)、game_mode=true。
    assert_eq!(
        ctrl.set_multipoint_labs(true, true, true).await.unwrap(),
        (true, true)
    );
    let vu = ctrl.read_vu_telemetry().await.unwrap();
    assert_eq!(vu.bt_game_mode, Some(true));
    assert_eq!(vu.bt_latency_ms, Some(60));
    assert_eq!(vu.bt_link_count, Some(2));
    assert_eq!(vu.bt_codec, Some(2));

    // 一拖二开启期间尝试重新开启 LDAC 必须被互斥护栏拦截。
    assert!(
        ctrl.set_ldac(true)
            .await
            .unwrap_err()
            .is_multipoint_ldac_conflict()
    );

    // 关闭一拖二后允许重新开启 LDAC。
    assert_eq!(
        ctrl.set_multipoint_labs(false, false, false).await.unwrap(),
        (false, true)
    );
    ctrl.set_ldac(true).await.unwrap();

    // 4. HID 0x05 显式确认门控：未确认必拒，确认后发送精确帧 [4B, 01, 05, 01, 04]。
    let err_unconfirmed = ctrl
        .clear_bt_pair_and_power_off(ClearBtPairConfirmation::Unconfirmed)
        .await
        .unwrap_err();
    assert!(err_unconfirmed.is_dangerous_action_unconfirmed());

    let tx_before = mock.hid_tx_log().len();
    ctrl.clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
        .await
        .unwrap();
    let tx = mock.hid_tx_log();
    assert_eq!(tx.len(), tx_before + 1);
    assert_eq!(&tx[tx_before][..5], &[0x4B, 0x01, 0x05, 0x01, 0x04]);
}

#[tokio::test]
async fn autoeq_apo_and_v2debug_acm_guard_enforce_safety() {
    let ctrl = Mm3aController::with_timing(None, None, ControllerTiming::fast_for_tests());

    // AutoEQ 与 APO 导入导出保证 PRE_GAIN <= 0.0 dB。
    let measured: Vec<FrPoint> = (0..16)
        .map(|i| FrPoint {
            freq_hz: 40.0 * 1.45_f64.powi(i),
            spl_db: if i == 3 { 81.0 } else { 75.0 },
        })
        .collect();
    let sol = ctrl
        .solve_autoeq(
            &measured,
            TargetCurveProfile::Monitor,
            &AutoEqOptions::default(),
        )
        .unwrap();
    assert!(sol.recommended_pre_gain_db <= 0.0);

    let apo_text = "Preamp: +6.0 dB\nFilter 1: ON PK Fc 100 Hz Gain 4.0 dB Q 2.0\n";
    let imported = ctrl.import_apo(apo_text).unwrap();
    assert_eq!(imported.original_preamp_db, Some(6.0));
    assert!(imported.safe_pre_gain_db <= 0.0);
    let exported = ctrl.export_apo(&imported.bands, Some(3.0)).unwrap();
    assert!(exported.contains("Preamp: 0.00 dB"));

    // v2-full 上调用调试台接口必须报 UnsupportedByFirmwareTrack。
    let full_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let full_ctrl = Mm3aController::with_timing(
        Some(full_mock.clone()),
        Some(full_mock),
        ControllerTiming::fast_for_tests(),
    );
    full_ctrl.probe_capabilities().await.unwrap();
    assert!(
        full_ctrl
            .debug_ram_snapshot(&[])
            .await
            .unwrap_err()
            .is_unsupported_capability()
    );

    // v2-debug 上放行安全写入与只读 RAM 快照，拦截非法 I2C 地址与单路反相。
    let dbg_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    let dbg_ctrl = Mm3aController::with_timing(
        Some(dbg_mock.clone()),
        Some(dbg_mock),
        ControllerTiming::fast_for_tests(),
    );
    dbg_ctrl.probe_capabilities().await.unwrap();

    let snap = dbg_ctrl
        .debug_ram_snapshot(&[RamSnapshotRegion::SysState, RamSnapshotRegion::BtTelemetry])
        .await
        .unwrap();
    assert_eq!(snap.track, FirmwareTrack::V2Debug);
    assert_eq!(snap.regions.len(), 2);

    let bad_write = AcmI2cWriteRequest {
        chip_addr: 0x58,
        page: 0x04,
        reg: 0x20,
        data: vec![0xFF, 0x4B, 0x31, 0xF8],
        acknowledge_crossover_guard: true,
    };
    assert!(
        dbg_ctrl
            .debug_acm_i2c_write(&bad_write)
            .await
            .unwrap_err()
            .is_debug_guard_violation()
    );

    let valid_write = AcmI2cWriteRequest {
        chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
        page: 0x04,
        reg: 0x7C,
        data: vec![0x00, 0x80, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00],
        acknowledge_crossover_guard: true,
    };
    let wr_res = dbg_ctrl.debug_acm_i2c_write(&valid_write).await.unwrap();
    assert_eq!(wr_res.bytes_written, 8);
    assert!(wr_res.audited);
}

#[tokio::test]
async fn set_sleep_timeout_roundtrips_over_usb_hid_and_pure_ble_and_v2debug_acm_i2c_roundtrips() {
    // 1. USB HID 路径：set_sleep_timeout 下发 HID 0x2A 并在快照中反映真实值。
    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    let usb_ctrl = Mm3aController::with_timing(
        Some(usb_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    usb_ctrl.probe_capabilities().await.unwrap();
    usb_ctrl.set_auto_sleep(true).await.unwrap();
    usb_ctrl.set_sleep_timeout(900).await.unwrap();
    let snap = usb_ctrl.read_v2_snapshot("1.2.5-v2-debug").await.unwrap();
    assert!(snap.sleep.auto_sleep_enabled);
    assert_eq!(snap.sleep.timeout_sec, 900);

    // 2. v2-debug ACM8625S I2C 写入 + 读回真实寄存器表往返。
    let balance_bytes = vec![0x00, 0x80, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00];
    let wr = usb_ctrl
        .debug_acm_i2c_write(&AcmI2cWriteRequest {
            chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
            page: 0x04,
            reg: 0x7C,
            data: balance_bytes.clone(),
            acknowledge_crossover_guard: true,
        })
        .await
        .unwrap();
    assert_eq!(wr.bytes_written, 8);
    let rd = usb_ctrl
        .debug_acm_i2c_read(AcmI2cReadRequest {
            chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
            page: 0x04,
            reg: 0x7C,
            len: 8,
        })
        .await
        .unwrap();
    assert_eq!(rd.data, balance_bytes);

    // 3. 纯 BLE 路径：set_sleep_timeout 经 GAIA F31 op 0x01/0x02 更新超时秒数且保持 auto_sleep_enabled。
    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ble_ctrl =
        Mm3aController::with_timing(None, Some(ble_mock), ControllerTiming::fast_for_tests());
    ble_ctrl.probe_capabilities().await.unwrap();
    ble_ctrl.set_auto_sleep(true).await.unwrap();
    ble_ctrl.set_sleep_timeout(1_200).await.unwrap();
    let ble_snap = ble_ctrl.read_v2_snapshot("1.2.5-v2-full").await.unwrap();
    assert!(ble_snap.sleep.auto_sleep_enabled);
    assert_eq!(ble_snap.sleep.timeout_sec, 1_200);
}

#[tokio::test]
async fn vu_telemetry_never_pollutes_multipoint_or_ldac_mutex_state() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl.probe_capabilities().await.unwrap();

    // 1. 初始 LDAC=true：读取 VU 遥测不会干扰后续 LDAC 互斥检查（disable_ldac_automatically=false 必须拦截）。
    let _ = ctrl.read_vu_telemetry().await.unwrap();
    let conflict = ctrl
        .set_multipoint_labs(true, true, false)
        .await
        .unwrap_err();
    assert!(conflict.is_multipoint_ldac_conflict());

    // 2. 启用一拖二后（multipoint=true, ldac=false）：即使之后多次读取 VU 遥测，
    //    也绝不可因 bt_link_count 或活跃流编码覆写 multipoint_labs_enabled / ldac_enabled。
    let (mp_on, ldac_off) = ctrl.set_multipoint_labs(true, true, true).await.unwrap();
    assert!(mp_on && ldac_off);
    let _ = ctrl.read_vu_telemetry().await.unwrap();
    // 一拖二仍处于开启状态，尝试重新打开 LDAC 必须被互斥护栏拒绝！
    let ldac_conflict = ctrl.set_ldac(true).await.unwrap_err();
    assert!(ldac_conflict.is_multipoint_ldac_conflict());

    // 3. 在仅设置底层设备 LDAC=false（未读 VU）的场景下，resolve_ldac_enabled_fail_closed
    //    必须从 0x3C sub 4 准确读出 LDAC=false，放行 disable_ldac_automatically=false。
    let fresh_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    fresh_mock.set_ldac_enabled_for_test(false);
    let fresh_ctrl =
        Mm3aController::with_timing(Some(fresh_mock), None, ControllerTiming::fast_for_tests());
    fresh_ctrl.probe_capabilities().await.unwrap();
    let (multipoint_enabled, ldac_is_off) = fresh_ctrl
        .set_multipoint_labs(true, true, false)
        .await
        .unwrap();
    assert!(multipoint_enabled && ldac_is_off);
}

#[tokio::test]
async fn hid_i2c_reinit_commands_use_extended_read_timeout() {
    use mm3a_transport::{BoxFuture, PhysicalDeviceIdentity};

    struct TimeoutSpyHid {
        inner: InMemoryMockTransport,
        observed_timeouts: Mutex<Vec<u64>>,
    }

    impl HidTransport for TimeoutSpyHid {
        fn write_report<'a>(
            &'a self,
            frame: &'a [u8; HID_REPORT_LEN],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            HidTransport::write_report(&self.inner, frame)
        }

        fn read_report(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
            self.observed_timeouts
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(timeout_ms);
            HidTransport::read_report(&self.inner, timeout_ms)
        }

        fn drain_stale_reports(
            &self,
            max_reads: usize,
        ) -> BoxFuture<'_, Result<usize, TransportError>> {
            HidTransport::drain_stale_reports(&self.inner, max_reads)
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            HidTransport::identity(&self.inner)
        }
    }

    let spy = Arc::new(TimeoutSpyHid {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        observed_timeouts: Mutex::new(Vec::new()),
    });
    let timing = ControllerTiming {
        query_gap_ms: 0,
        peq_band_delay_ms: 0,
        eq_preset_settle_ms: 0,
        flash_commit_settle_ms: 0,
        open_or_wake_settle_ms: 0,
        ..ControllerTiming::default()
    };
    let ctrl = Mm3aController::with_timing(Some(spy.clone()), None, timing);
    ctrl.probe_capabilities().await.unwrap();

    spy.observed_timeouts.lock().unwrap().clear();
    let mono = ctrl.set_mono_downmix(true).await.unwrap();
    assert!(mono);
    let mono_timeouts = spy.observed_timeouts.lock().unwrap().clone();
    assert!(
        mono_timeouts.iter().any(|&t| t >= 1_200),
        "USB HID mono_downmix 读回超时必须 >= 1,200 ms，实际：{mono_timeouts:?}"
    );

    spy.observed_timeouts.lock().unwrap().clear();
    ctrl.set_lr_reverse(true).await.unwrap();
    let lr_timeouts = spy.observed_timeouts.lock().unwrap().clone();
    assert!(
        lr_timeouts.iter().any(|&t| t >= 1_200),
        "USB HID lr_reverse 读回超时必须 >= 1,200 ms，实际：{lr_timeouts:?}"
    );
}

#[tokio::test]
async fn debug_acm_i2c_write_tolerates_concurrent_c15_ep0_event_after_0xd1_and_still_rejects_nack()
{
    use mm3a_transport::{BoxFuture, PhysicalDeviceIdentity};

    struct ConcurrentEp0Hid {
        inner: InMemoryMockTransport,
        inject_ep0_after_i2c_write: AtomicBool,
    }

    impl HidTransport for ConcurrentEp0Hid {
        fn write_report<'a>(
            &'a self,
            frame: &'a [u8; HID_REPORT_LEN],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            let is_i2c_write = frame[1] == mm3a_protocol::constants::HID_OP_WRITE
                && frame[2] == mm3a_protocol::HidCommand::AcousticCalib.as_u8()
                && frame[4] == crate::debug_guard::HID_DEBUG_SUBOP_ACM_I2C_WRITE;
            let frame_copy = *frame;
            Box::pin(async move {
                HidTransport::write_report(&self.inner, &frame_copy).await?;
                if is_i2c_write && self.inject_ep0_after_i2c_write.load(Ordering::Acquire) {
                    // 模拟并发 USB C15 EP0 事件（0xC1）紧随 0xD1/0xDE 入环。
                    self.inner.push_debug_ring_event_for_test(0xC1);
                }
                Ok(())
            })
        }

        fn read_report(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
            HidTransport::read_report(&self.inner, timeout_ms)
        }

        fn drain_stale_reports(
            &self,
            max_reads: usize,
        ) -> BoxFuture<'_, Result<usize, TransportError>> {
            HidTransport::drain_stale_reports(&self.inner, max_reads)
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            HidTransport::identity(&self.inner)
        }
    }

    let hid = Arc::new(ConcurrentEp0Hid {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Debug),
        inject_ep0_after_i2c_write: AtomicBool::new(true),
    });
    let ctrl =
        Mm3aController::with_timing(Some(hid.clone()), None, ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.unwrap();

    let req = AcmI2cWriteRequest {
        chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
        page: 0x00,
        reg: 0x40,
        data: vec![0x12],
        acknowledge_crossover_guard: true,
    };
    let res = ctrl
        .debug_acm_i2c_write(&req)
        .await
        .expect("0xD1 后紧跟并发 C15 0xC1 时仍应判定写成功");
    assert!(res.audited);

    // 若窗口内出现 0xDE NACK（即使紧跟 0xC1），仍必须严格报 AcmI2cNack。
    hid.inner
        .inject_acm_i2c_nack(ACM8625S_ADDR_MASTER_RIGHT, 0x00, 0x41);
    let nack_req = AcmI2cWriteRequest {
        chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
        page: 0x00,
        reg: 0x41,
        data: vec![0x34],
        acknowledge_crossover_guard: true,
    };
    let nack_err = ctrl.debug_acm_i2c_write(&nack_req).await.unwrap_err();
    assert!(nack_err.is_acm_i2c_nack());
}

#[tokio::test]
async fn hid_debug_only_error_message_specifies_usb_without_self_contradiction() {
    let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    let ctrl = Mm3aController::with_timing(None, Some(ble), ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.unwrap();

    let err = ctrl.debug_agent_status().await.unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("USB-C"),
        "纯 BLE 调调试代理必须明确提示需要 USB-C 连接，实际：{msg}"
    );
    assert!(
        !msg.contains("需要固件轨道 V2Debug"),
        "不得出现自相矛盾的轨道提示，实际：{msg}"
    );
}

#[derive(Clone, Copy)]
enum Vu3BTestMode {
    Supported,
    Timeout,
    ShortMismatch,
}

struct Vu3BControlHid {
    inner: InMemoryMockTransport,
    mode: Mutex<Vu3BTestMode>,
    arm_drop_next_3b: std::sync::atomic::AtomicBool,
    drop_next_3b: std::sync::atomic::AtomicBool,
    vu3b_tx_count: std::sync::atomic::AtomicUsize,
    vu26_tx_count: std::sync::atomic::AtomicUsize,
    inject_short_rsp: std::sync::atomic::AtomicBool,
}

impl Vu3BControlHid {
    fn new(mode: Vu3BTestMode) -> Self {
        Self {
            inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
            mode: Mutex::new(mode),
            arm_drop_next_3b: std::sync::atomic::AtomicBool::new(false),
            drop_next_3b: std::sync::atomic::AtomicBool::new(false),
            vu3b_tx_count: std::sync::atomic::AtomicUsize::new(0),
            vu26_tx_count: std::sync::atomic::AtomicUsize::new(0),
            inject_short_rsp: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

impl mm3a_transport::HidTransport for Vu3BControlHid {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; mm3a_protocol::constants::HID_REPORT_LEN],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        use std::sync::atomic::Ordering;

        use mm3a_protocol::HidCommand;
        use mm3a_protocol::constants::{HID_OP_READ, HID_REPORT_ID, HID_SNAPSHOT_PAGE_VU};

        if frame[0] == HID_REPORT_ID
            && frame[1] == HID_OP_READ
            && frame[2] == HidCommand::VuTelemetry.as_u8()
        {
            self.vu3b_tx_count.fetch_add(1, Ordering::AcqRel);
            let mode = *self.mode.lock().unwrap();
            match mode {
                Vu3BTestMode::Timeout => {
                    self.drop_next_3b.store(true, Ordering::Release);
                    return Box::pin(async { Ok(()) });
                }
                Vu3BTestMode::ShortMismatch => {
                    self.inject_short_rsp.store(true, Ordering::Release);
                    return Box::pin(async { Ok(()) });
                }
                Vu3BTestMode::Supported => {
                    if self.arm_drop_next_3b.swap(false, Ordering::AcqRel) {
                        self.drop_next_3b.store(true, Ordering::Release);
                        return Box::pin(async { Ok(()) });
                    }
                }
            }
        } else if frame[0] == HID_REPORT_ID
            && frame[1] == HID_OP_READ
            && frame[2] == HidCommand::StatusSnapshot.as_u8()
            && frame[3] >= 1
            && frame[4] == HID_SNAPSHOT_PAGE_VU
        {
            self.vu26_tx_count.fetch_add(1, Ordering::AcqRel);
        }
        self.inner.write_report(frame)
    }

    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<
        '_,
        Result<
            Option<[u8; mm3a_protocol::constants::HID_REPORT_LEN]>,
            mm3a_transport::TransportError,
        >,
    > {
        use std::sync::atomic::Ordering;

        use mm3a_protocol::HidCommand;
        use mm3a_protocol::constants::{HID_OP_READ, HID_REPORT_ID, HID_REPORT_LEN};

        if self.inject_short_rsp.swap(false, Ordering::AcqRel) {
            let mut rsp = [0_u8; HID_REPORT_LEN];
            rsp[0] = HID_REPORT_ID;
            rsp[1] = HID_OP_READ;
            rsp[2] = HidCommand::VuTelemetry.as_u8();
            rsp[3] = 2;
            return Box::pin(async move { Ok(Some(rsp)) });
        }
        if self.drop_next_3b.swap(false, Ordering::AcqRel) {
            return Box::pin(async { Ok(None) });
        }
        self.inner.read_report(timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::PhysicalDeviceIdentity> {
        mm3a_transport::HidTransport::identity(&self.inner)
    }
}

#[tokio::test]
async fn read_vu_telemetry_caches_v20_missing_0x3b_and_resets_on_reattach() {
    use std::sync::atomic::Ordering;

    // 1. Stock125 与 V2Lite 在入口直接按能力轨道拒绝，绝不发 0x3B 或 0x26。
    for track in [FirmwareTrack::Stock125, FirmwareTrack::V2Lite] {
        let mock = Arc::new(InMemoryMockTransport::new(track));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();
        let before = mock.hid_tx_log().len();
        assert!(matches!(
            ctrl.read_vu_telemetry().await,
            Err(CoreError::UnsupportedByFirmwareTrack { .. })
        ));
        assert_eq!(mock.hid_tx_log().len(), before);
    }

    // 2. v2.0（0x3B 超时、0x26 page=1 正常）：首次探测 0x3B 后缓存为不支持，后续零额外 0x3B 帧。
    let v20 = Arc::new(Vu3BControlHid::new(Vu3BTestMode::Timeout));
    let ctrl =
        Mm3aController::with_timing(Some(v20.clone()), None, ControllerTiming::fast_for_tests());
    ctrl.probe_capabilities().await.unwrap();
    v20.vu26_tx_count.store(0, Ordering::Release);

    let _ = ctrl.read_vu_telemetry().await.unwrap();
    assert_eq!(v20.vu3b_tx_count.load(Ordering::Acquire), 1);
    assert_eq!(v20.vu26_tx_count.load(Ordering::Acquire), 1);

    let _ = ctrl.read_vu_telemetry().await.unwrap();
    let _ = ctrl.read_vu_telemetry().await.unwrap();
    assert_eq!(
        v20.vu3b_tx_count.load(Ordering::Acquire),
        1,
        "缓存后不得再次发送 HID 0x3B 触发 250 ms 超时"
    );
    assert_eq!(v20.vu26_tx_count.load(Ordering::Acquire), 3);

    // 3. 热插拔重挂 USB HID 后必须清空缓存并重新探测。
    ctrl.attach_hid(v20.clone()).await;
    ctrl.probe_capabilities().await.unwrap();
    v20.vu26_tx_count.store(0, Ordering::Release);
    let _ = ctrl.read_vu_telemetry().await.unwrap();
    assert_eq!(v20.vu3b_tx_count.load(Ordering::Acquire), 2);
    assert_eq!(v20.vu26_tx_count.load(Ordering::Acquire), 1);

    // 4. v2.0 短错包回应（expected_cmd == actual_cmd）同样立即缓存为不支持。
    let v20_short = Arc::new(Vu3BControlHid::new(Vu3BTestMode::ShortMismatch));
    ctrl.attach_hid(v20_short.clone()).await;
    ctrl.probe_capabilities().await.unwrap();
    let _ = ctrl.read_vu_telemetry().await.unwrap();
    let _ = ctrl.read_vu_telemetry().await.unwrap();
    assert_eq!(v20_short.vu3b_tx_count.load(Ordering::Acquire), 1);

    // 5. v2.1 已确认支持后，偶发单次 0x3B 超时仅本次回退 0x26 page=1，不永久禁用 0x3B。
    let v21 = Arc::new(Vu3BControlHid::new(Vu3BTestMode::Supported));
    ctrl.attach_hid(v21.clone()).await;
    ctrl.probe_capabilities().await.unwrap();
    v21.vu26_tx_count.store(0, Ordering::Release);

    let _ = ctrl.read_vu_telemetry().await.unwrap();
    assert_eq!(v21.vu3b_tx_count.load(Ordering::Acquire), 1);
    assert_eq!(v21.vu26_tx_count.load(Ordering::Acquire), 0);

    v21.arm_drop_next_3b.store(true, Ordering::Release);
    let _ = ctrl.read_vu_telemetry().await.unwrap();
    assert_eq!(v21.vu3b_tx_count.load(Ordering::Acquire), 2);
    assert_eq!(v21.vu26_tx_count.load(Ordering::Acquire), 1);

    let _ = ctrl.read_vu_telemetry().await.unwrap();
    assert_eq!(v21.vu3b_tx_count.load(Ordering::Acquire), 3);
    assert_eq!(v21.vu26_tx_count.load(Ordering::Acquire), 1);
}
