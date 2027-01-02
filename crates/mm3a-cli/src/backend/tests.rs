//! `DeviceBackend` 异步契约与退避等待回归测试（覆盖 `e6a15a1` 统一异步运行时安全等待）。

use std::sync::Arc;
use std::time::Instant;

use mm3a_core::{ControllerTiming, Mm3aController};
use mm3a_protocol::{EqPreset, FirmwareTrack, InputSource, gaia};
use mm3a_transport::{GaiaTransport, InMemoryMockTransport};

use super::{DeviceBackend, DirectBackend, MockBackend, PreGainPurposeArg};
use crate::error::CliErrorCode;

#[tokio::test]
async fn direct_backend_all_mutation_methods_succeed_with_mock_controller() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock),
        ControllerTiming::fast_for_tests(),
    );
    let mut backend = DirectBackend::with_controller(ctrl);

    // 需 HID 的操作与声明 timeoutAppliedViaHid 的休眠超时必须在切离 USB（触发 HID 释放）前完成。
    let pg = backend
        .set_pre_gain(-4.5, PreGainPurposeArg::PeqHeadroom)
        .await
        .unwrap();
    assert_eq!(pg.action, "set_pre_gain");
    assert!(pg.applied);
    assert_ne!(pg.transport_frame_hex, "");
    assert!((pg.snapshot.pre_gain_db - (-4.5)).abs() < 0.05);

    let sleep_tmo = backend.set_sleep(true, 900).await.unwrap();
    assert_eq!(sleep_tmo["timeoutSec"], 900);
    assert_eq!(sleep_tmo["timeoutAppliedViaHid"], true);
    assert_eq!(sleep_tmo["snapshot"]["sleep"]["timeout_sec"], 900);

    // 切离 USB 至 Optical 会主动释放失活的 HID 句柄，仅保留健康 BLE 通道；后续 BLE 写操作须无缝成功。
    let src = backend.set_source(InputSource::Optical).await.unwrap();
    assert_eq!(src.backend, "direct");
    assert_eq!(src.track, FirmwareTrack::V2Full);
    assert_eq!(src.action, "set_source");
    assert!(src.applied);
    assert_ne!(src.transport_frame_hex, "");
    assert_eq!(src.snapshot.source, InputSource::Optical);

    let lr = backend.set_lr(true).await.unwrap();
    assert_eq!(lr.action, "set_lr");
    assert!(lr.applied);
    assert_ne!(lr.transport_frame_hex, "");
    assert!(lr.snapshot.lr_reverse);

    let vol = backend.set_volume(13, Some(false)).await.unwrap();
    assert_eq!(vol.action, "set_volume");
    assert!(vol.applied);
    assert_ne!(vol.transport_frame_hex, "");
    assert_eq!(vol.snapshot.master_volume, 13);
    assert!(!vol.snapshot.muted);

    let mute = backend.set_mute(true).await.unwrap();
    assert_eq!(mute.action, "set_mute");
    assert!(mute.applied);
    assert_ne!(mute.transport_frame_hex, "");
    assert!(mute.snapshot.muted);

    let sleep = backend.set_auto_sleep(true).await.unwrap();
    assert_eq!(sleep.action, "set_auto_sleep");
    assert!(sleep.applied);
    assert_ne!(sleep.transport_frame_hex, "");
    assert!(sleep.snapshot.sleep.auto_sleep_enabled);

    let eq = backend.set_eq_preset(EqPreset::Music).await.unwrap();
    assert_eq!(eq.action, "set_eq_preset");
    assert!(eq.applied);
    assert_ne!(eq.transport_frame_hex, "");
    assert_eq!(eq.snapshot.eq_preset, EqPreset::Music);

    // 验证 MockBackend::set_multipoint_labs 当 LDAC 已关闭且 disable_ldac_automatically=false 时仍传 force_disable_ldac=true 成功。
    let mut mock_be = MockBackend::new(FirmwareTrack::V2Full);
    mock_be.set_ldac(false).await.unwrap();
    let mp = mock_be
        .set_multipoint_labs(true, true, false)
        .await
        .unwrap();
    assert_eq!(mp["enabled"], true);
    assert_eq!(mp["ldacDisabled"], true);

    backend.shutdown().await;
}

#[tokio::test]
async fn direct_backend_stock125_enforces_flash_guard_and_disconnected_is_fail_closed() {
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl = Mm3aController::with_timing(
        Some(stock_mock.clone()),
        Some(stock_mock),
        ControllerTiming::fast_for_tests(),
    );
    let mut stock_backend = DirectBackend::with_controller(stock_ctrl);

    let vol_err = stock_backend.set_volume(10, None).await.unwrap_err();
    assert_eq!(vol_err.code, CliErrorCode::FlashProtectionBlocked);

    let mute_err = stock_backend.set_mute(true).await.unwrap_err();
    assert_eq!(mute_err.code, CliErrorCode::FlashProtectionBlocked);

    let pg_err = stock_backend
        .set_pre_gain(-6.0, PreGainPurposeArg::Volume)
        .await
        .unwrap_err();
    assert_eq!(pg_err.code, CliErrorCode::FlashProtectionBlocked);

    // 原厂支持的 EQ 预设与 BLE F30 声道互换仍应返回 Ok(DeviceMutationResult)。
    let eq = stock_backend.set_eq_preset(EqPreset::Cinema).await.unwrap();
    assert!(eq.applied);
    let lr = stock_backend.set_lr(true).await.unwrap();
    assert!(lr.applied);

    // 无传输句柄时严格 Fail-Closed 返回 DEVICE_NOT_FOUND。
    let mut empty_backend = DirectBackend::with_controller(Mm3aController::new(None, None));
    let err = empty_backend.probe().await.unwrap_err();
    assert_eq!(err.code, CliErrorCode::DeviceNotFound);
}

#[tokio::test]
async fn direct_backend_ble_only_stock125_probe_and_snapshot_work_on_unified_runtime() {
    let stock_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let _ = stock_ble
        .write_gaia(&gaia::f5_set_eq_preset(EqPreset::CustomPeq))
        .await;
    let _ = stock_ble.read_gaia_notification(50).await;
    let _ = stock_ble.write_gaia(&gaia::f16_set_ldac(true)).await;
    let _ = stock_ble.read_gaia_notification(50).await;

    let mut backend = DirectBackend::with_controller(Mm3aController::with_timing(
        None,
        Some(stock_ble),
        ControllerTiming::fast_for_tests(),
    ));

    let probe = backend.probe().await.unwrap();
    assert_eq!(probe.backend, "direct");
    assert_eq!(probe.track, FirmwareTrack::Stock125);
    assert_eq!(probe.model_name.as_deref(), Some("MOONDROP MM3A"));
    assert_eq!(probe.firmware_version.as_deref(), Some("1.2.5"));
    assert!(probe.capabilities.has_stock_pre_gain_flash_wear_bug);

    let snap = backend.snapshot().await.unwrap();
    assert_eq!(snap.track, FirmwareTrack::Stock125);
    assert_eq!(snap.firmware_version, "1.2.5");
    assert_eq!(snap.source, InputSource::Bluetooth);
    assert_eq!(snap.eq_preset, EqPreset::CustomPeq);
    assert!(snap.ldac_hires);
    assert!(!snap.lr_reverse);
    assert!(!snap.prompt_tone_muted);

    backend.shutdown().await;
}

/// 回归 `e6a15a1`：在统一异步运行时中，切 EQ/切源触发的 `eq_preset_settle_ms` 退避等待
/// 与断连回退路径均原生 `.await`，彻底去除同步阻塞桥接，绝不触发无 reactor Panic。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn direct_backend_async_settle_backoff_and_disconnect_retry_never_panic() {
    let mut timing = ControllerTiming::fast_for_tests();
    timing.eq_preset_settle_ms = 15;

    // 1. 预期 EQ 预设与首读不一致时触发异步 settle 退避并二次回读，验证实际异步等待且零 Panic。
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let mut backend = DirectBackend::with_controller(Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        timing,
    ));
    let caps = backend.require_device_probe().await.unwrap();
    let started = Instant::now();
    let res = backend
        .build_mutation_result_with_expected_preset(
            &caps,
            "set_eq_preset",
            "00".to_owned(),
            Some(EqPreset::Cinema),
        )
        .await;
    assert!(
        started.elapsed().as_millis() >= 10,
        "异步 settle 退避应真实挂起等待至少 10 ms"
    );
    assert!(res.applied);
    assert_eq!(res.snapshot.eq_preset, EqPreset::Cinema);

    // 2. 模拟重连/断连波动：断开传输后触发首读失败 -> 异步 settle 重试 -> 保守快照回退，全程零 Panic。
    let mock_flaky = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let mut backend_flaky = DirectBackend::with_controller(Mm3aController::with_timing(
        None,
        Some(mock_flaky.clone()),
        timing,
    ));
    let caps_flaky = backend_flaky.require_device_probe().await.unwrap();
    backend_flaky.shutdown().await;
    let fallback_res = backend_flaky
        .build_mutation_result_with_expected_preset(
            &caps_flaky,
            "set_source",
            "00".to_owned(),
            Some(EqPreset::Music),
        )
        .await;
    assert!(fallback_res.applied);
    assert_eq!(fallback_res.snapshot.eq_preset, EqPreset::Music);

    backend.shutdown().await;
}

#[tokio::test]
async fn cli_direct_discovery_skips_active_ble_scan_when_usb_or_cached_ble_present_and_disconnects_cleanly()
 {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mm3a_transport::{BleTransport, HidTransport};

    use super::direct::resolve_native_transports_with_hooks;

    // 1. USB HID 在位：必须跳过主动 BLE 扫描（active_calls == 0）。
    let active_calls = Arc::new(AtomicUsize::new(0));
    let active_1 = Arc::clone(&active_calls);
    let hid_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let (hid, ble) = resolve_native_transports_with_hooks(
        || async { Some(hid_mock as Arc<dyn HidTransport>) },
        || async { None },
        move || {
            let c = Arc::clone(&active_1);
            async move {
                c.fetch_add(1, Ordering::AcqRel);
                None
            }
        },
    )
    .await;
    assert!(hid.is_some());
    assert!(ble.is_none());
    assert_eq!(active_calls.load(Ordering::Acquire), 0);

    // 2. 无 USB HID 但 OS 缓存检索命中 BLE：同样跳过主动 BLE 扫描（active_calls == 0）。
    let active_2 = Arc::clone(&active_calls);
    let cached_ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let (hid, ble) = resolve_native_transports_with_hooks(
        || async { None },
        || async { Some(cached_ble_mock.clone() as Arc<dyn BleTransport>) },
        move || {
            let c = Arc::clone(&active_2);
            async move {
                c.fetch_add(1, Ordering::AcqRel);
                None
            }
        },
    )
    .await;
    assert!(hid.is_none());
    assert!(ble.is_some());
    assert_eq!(active_calls.load(Ordering::Acquire), 0);

    // 3. 挂载后调用 DirectBackend::shutdown() 必须干净断开 BLE 连接（不遗留悬空 GATT）。
    let mut backend = DirectBackend::with_controller(Mm3aController::with_timing(
        None,
        ble,
        ControllerTiming::fast_for_tests(),
    ));
    assert!(BleTransport::is_connected(&*cached_ble_mock));
    backend.shutdown().await;
    assert!(!BleTransport::is_connected(&*cached_ble_mock));

    // 4. USB HID 与 OS 缓存均未命中时，才回退到主动 BLE 扫描（active_calls == 1）。
    let active_3 = Arc::clone(&active_calls);
    let active_ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let (hid, ble) = resolve_native_transports_with_hooks(
        || async { None },
        || async { None },
        move || {
            let c = Arc::clone(&active_3);
            async move {
                c.fetch_add(1, Ordering::AcqRel);
                Some(active_ble_mock as Arc<dyn BleTransport>)
            }
        },
    )
    .await;
    assert!(hid.is_none());
    assert!(ble.is_some());
    assert_eq!(active_calls.load(Ordering::Acquire), 1);
}

struct CountingSwitchTransport {
    inner: InMemoryMockTransport,
    switched: std::sync::atomic::AtomicBool,
    post_switch_snapshot_reads: std::sync::atomic::AtomicUsize,
}

impl mm3a_transport::HidTransport for CountingSwitchTransport {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; mm3a_protocol::constants::HID_REPORT_LEN],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        use std::sync::atomic::Ordering;
        if frame[2] == mm3a_protocol::hid::HidCommand::InputSource as u8 {
            self.switched.store(true, Ordering::Release);
        } else if frame[2] == mm3a_protocol::hid::HidCommand::StatusSnapshot as u8
            && self.switched.load(Ordering::Acquire)
        {
            self.post_switch_snapshot_reads
                .fetch_add(1, Ordering::AcqRel);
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
        self.inner.read_report(timeout_ms)
    }

    fn drain_stale_reports(
        &self,
        max_reads: usize,
    ) -> mm3a_transport::BoxFuture<'_, Result<usize, mm3a_transport::TransportError>> {
        self.inner.drain_stale_reports(max_reads)
    }

    fn identity(&self) -> Option<&mm3a_transport::PhysicalDeviceIdentity> {
        mm3a_transport::HidTransport::identity(&self.inner)
    }
}

impl mm3a_transport::BleTransport for CountingSwitchTransport {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        use std::sync::atomic::Ordering;
        if pdu.len() >= 5
            && pdu[0..4] == [0x00, 0x1D, 0x00, 0x1F]
            && pdu[4] == 0x07
            && self.switched.load(Ordering::Acquire)
        {
            self.post_switch_snapshot_reads
                .fetch_add(1, Ordering::AcqRel);
        }
        mm3a_transport::BleTransport::write_gaia(&self.inner, pdu)
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        mm3a_transport::BleTransport::read_gaia_notification(&self.inner, timeout_ms)
    }

    fn write_ota<'a>(
        &'a self,
        data: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        self.inner.write_ota(data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        self.inner.read_ota_notification(timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
        mm3a_transport::BleTransport::identity(&self.inner)
    }

    fn negotiated_mtu(&self) -> usize {
        mm3a_transport::BleTransport::negotiated_mtu(&self.inner)
    }

    fn is_connected(&self) -> bool {
        mm3a_transport::BleTransport::is_connected(&self.inner)
    }

    fn disconnect(
        &self,
    ) -> mm3a_transport::BoxFuture<'_, Result<(), mm3a_transport::TransportError>> {
        self.inner.disconnect()
    }
}

#[tokio::test]
async fn h06_direct_backend_set_source_avoids_blackout_read_storm_and_reports_hid_frame() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let transport = Arc::new(CountingSwitchTransport {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        switched: AtomicBool::new(false),
        post_switch_snapshot_reads: AtomicUsize::new(0),
    });
    let ctrl = Mm3aController::with_timing(
        Some(transport.clone()),
        Some(transport.clone()),
        ControllerTiming::fast_for_tests(),
    );
    let mut backend = DirectBackend::with_controller(ctrl);

    // 预热快照缓存，验证切源下发后不向黑洞窗口发任何快照盲读。
    let _ = backend.snapshot().await.unwrap();
    let res = backend.set_source(InputSource::Optical).await.unwrap();
    assert!(transport.switched.load(Ordering::Acquire));
    assert_eq!(
        transport.post_switch_snapshot_reads.load(Ordering::Acquire),
        0,
        "DirectBackend::set_source 切源后不得向切模黑洞发起盲目快照读"
    );
    assert!(
        res.transport_frame_hex.starts_with("4b012d"),
        "切源前 USB HID 在位，必须记录真实下发的 HID 0x2D 帧而非回落 GAIA F23，实际 {}",
        res.transport_frame_hex
    );
    assert_eq!(res.snapshot.source, InputSource::Optical);
    assert_eq!(
        res.snapshot.internal_mode,
        InputSource::Optical.internal_mode()
    );

    // M-03: 此时 HID 已在切离 USB 时卸载，纯 BLE 路径设置休眠超时必须上报 timeoutAppliedViaHid=false。
    let ble_sleep = backend.set_sleep(true, 600).await.unwrap();
    assert_eq!(ble_sleep["timeoutAppliedViaHid"], false);
}

#[tokio::test]
async fn m07_direct_backend_prompt_tone_only_boot_config_preserves_default_source_and_fails_closed()
{
    use mm3a_protocol::{PersistenceMode, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_PROMPT_TONE_MUTED};

    let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl =
        Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::fast_for_tests());
    let mut backend = DirectBackend::with_controller(ctrl);

    // 先设置开机默认源为 Optical。
    let initial = backend
        .set_boot_config_with_persistence(
            Some(InputSource::Optical),
            V2_FLAG_BOOT_SOURCE_OVERRIDE,
            V2_FLAG_BOOT_SOURCE_OVERRIDE,
            PersistenceMode::Temporary,
        )
        .await
        .unwrap();
    assert_eq!(initial.boot_default_source, Some(InputSource::Optical));

    // 仅改提示音静音（未置位 V2_FLAG_BOOT_SOURCE_OVERRIDE，传 None）：必须通过强读保留 Optical。
    let updated = backend
        .set_boot_config_with_persistence(
            None,
            V2_FLAG_PROMPT_TONE_MUTED,
            V2_FLAG_PROMPT_TONE_MUTED,
            PersistenceMode::Temporary,
        )
        .await
        .unwrap();
    assert_eq!(updated.boot_default_source, Some(InputSource::Optical));
    assert!(updated.prompt_tone_muted);

    // 断开 BLE 模拟 F31 op 0x08 不可达：必须 Fail-Closed 报错，绝不静默写 0xFF。
    backend.shutdown().await;
    let err = backend
        .set_boot_config_with_persistence(
            None,
            V2_FLAG_PROMPT_TONE_MUTED,
            0,
            PersistenceMode::Temporary,
        )
        .await
        .unwrap_err();
    assert_ne!(err.code, CliErrorCode::InvalidArgs);
}

#[tokio::test]
async fn cli_direct_wedged_hid_fails_pre_attach_health_check_and_falls_back_to_active_ble() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use mm3a_protocol::constants::HID_REPORT_LEN;
    use mm3a_transport::{
        BleTransport, BoxFuture, HidTransport, PhysicalDeviceIdentity, TransportError,
    };

    use super::direct::resolve_native_transports_with_hooks;
    use super::transport_helpers::select_first_healthy_hid;

    struct WedgedHidTransport {
        delay: Duration,
    }

    impl HidTransport for WedgedHidTransport {
        fn write_report<'a>(
            &'a self,
            _frame: &'a [u8; HID_REPORT_LEN],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            let delay = self.delay;
            Box::pin(async move {
                tokio::time::sleep(delay).await;
                Err(TransportError::Io {
                    message: "IOHIDDeviceSetReport failed: (0xE00002D6) I/O Timeout".to_owned(),
                })
            })
        }

        fn read_report(
            &self,
            _timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
            Box::pin(async { Ok(None) })
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            None
        }
    }

    let wedged_hid: Arc<dyn HidTransport> = Arc::new(WedgedHidTransport {
        delay: Duration::from_secs(5),
    });
    let active_ble_calls = Arc::new(AtomicUsize::new(0));
    let active_calls_hook = Arc::clone(&active_ble_calls);
    let healthy_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ble_hook = Arc::clone(&healthy_ble);

    let started = Instant::now();
    let (hid, ble) = resolve_native_transports_with_hooks(
        move || async move {
            select_first_healthy_hid(vec![wedged_hid], Duration::from_millis(80)).await
        },
        || async { None },
        move || {
            let calls = Arc::clone(&active_calls_hook);
            let dev = Arc::clone(&ble_hook);
            async move {
                calls.fetch_add(1, Ordering::AcqRel);
                Some(dev as Arc<dyn BleTransport>)
            }
        },
    )
    .await;

    assert!(
        started.elapsed() < Duration::from_millis(500),
        "卡死 HID 预挂载探活必须在有界超时内放弃并回退 BLE，实际耗时 {:?}",
        started.elapsed()
    );
    assert!(hid.is_none(), "未通过预挂载探活的卡死 HID 句柄必须被跳过");
    assert!(ble.is_some(), "跳过卡死 HID 后必须自动回退并挂载活跃 BLE");
    assert_eq!(active_ble_calls.load(Ordering::Acquire), 1);

    let mut backend = DirectBackend::with_controller(Mm3aController::with_timing(
        hid,
        ble,
        ControllerTiming::fast_for_tests(),
    ));
    let probe = backend.probe().await.expect("BLE 容灾探测应成功");
    assert_eq!(probe.track, FirmwareTrack::V2Full);
    let snap = backend.snapshot().await.expect("BLE 容灾快照读取应成功");
    assert_eq!(snap.track, FirmwareTrack::V2Full);
    backend.shutdown().await;
}
