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
async fn pure_ble_usb_switch_sets_keepalive_flag_and_disconnect_exits_zombie_state() {
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_protocol::V2_FLAG_USB_KEEPALIVE;
    use mm3a_transport::{BleTransport, InMemoryMockTransport};

    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble_mock.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl.clone()),
        None,
        std::env::temp_dir().join("mm3a-test-offline-builds"),
    );

    let initial = state.refresh_snapshot_async().await.unwrap();
    assert!(initial.connected);
    assert!(!initial.can_control_off_timer);
    assert_eq!(initial.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);

    // 1. 纯 BLE 切至 USB DAC：自动开启 V2_FLAG_USB_KEEPALIVE 并反映在最新快照中。
    let after_usb = state
        .set_input_source_async(InputSource::Usb)
        .await
        .unwrap();
    assert_eq!(after_usb.input_source, InputSource::Usb);
    assert_ne!(after_usb.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);

    // 2. 模拟真实 BLE 断连：下一次切源失败且必须立刻收敛为离线态，严禁滞留 connected=true 僵尸态。
    BleTransport::disconnect(&*ble_mock).await.unwrap();
    let rev_before_disconnect = state.snapshot().unwrap().revision;
    let err = state
        .set_input_source_async(InputSource::Aux)
        .await
        .unwrap_err();
    assert!(
        matches!(err.code, ErrorCode::DeviceNotFound | ErrorCode::TransportIo),
        "BLE 断开后切源必须明确报错而非静默假写，实际为 {:?}",
        err.code
    );

    let after_disconnect = state.snapshot().unwrap();
    assert!(
        !after_disconnect.connected,
        "BLE 真实断连后缓存快照必须立即转为 connected=false，杜绝僵尸 UI"
    );
    assert_eq!(after_disconnect.transport_mode, "disconnected");
    assert!(after_disconnect.revision > rev_before_disconnect);
    assert_eq!(ctrl.transport_status().await, (false, false));
}

struct TimeoutControllableBle {
    inner: mm3a_transport::InMemoryMockTransport,
    connected: std::sync::atomic::AtomicBool,
    timeout_all_gaia: std::sync::atomic::AtomicBool,
    fail_all_gaia_io: std::sync::atomic::AtomicBool,
    f0_probe_count: std::sync::atomic::AtomicUsize,
    f31_liveness_count: std::sync::atomic::AtomicUsize,
}

impl TimeoutControllableBle {
    fn new() -> Self {
        Self::with_track(FirmwareTrack::V2Full)
    }

    fn with_track(track: FirmwareTrack) -> Self {
        use std::sync::atomic::{AtomicBool, AtomicUsize};
        Self {
            inner: mm3a_transport::InMemoryMockTransport::new(track),
            connected: AtomicBool::new(true),
            timeout_all_gaia: AtomicBool::new(false),
            fail_all_gaia_io: AtomicBool::new(false),
            f0_probe_count: AtomicUsize::new(0),
            f31_liveness_count: AtomicUsize::new(0),
        }
    }
}

impl mm3a_transport::BleTransport for TimeoutControllableBle {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        use mm3a_protocol::{GaiaFeature, gaia_ops};
        use std::sync::atomic::Ordering;
        let pdu_vec = pdu.to_vec();
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(mm3a_transport::TransportError::Disconnected);
            }
            if pdu_vec.len() >= 4
                && pdu_vec[2] == GaiaFeature::Core.request_byte()
                && pdu_vec[3] == gaia_ops::F0_GET_DEVICE_NAME
            {
                self.f0_probe_count.fetch_add(1, Ordering::AcqRel);
            }
            if pdu_vec.len() >= 4
                && pdu_vec[2] == GaiaFeature::UnifiedV2.request_byte()
                && pdu_vec[3] == gaia_ops::F31_GET_COMPACT_SNAPSHOT
            {
                self.f31_liveness_count.fetch_add(1, Ordering::AcqRel);
            }
            if self.fail_all_gaia_io.load(Ordering::Acquire) {
                return Err(mm3a_transport::TransportError::Io {
                    message: "injected ble io error".to_owned(),
                });
            }
            if self.timeout_all_gaia.load(Ordering::Acquire) {
                return Ok(());
            }
            mm3a_transport::BleTransport::write_gaia(&self.inner, &pdu_vec).await
        })
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        use std::sync::atomic::Ordering;
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(mm3a_transport::TransportError::Disconnected);
            }
            if self.timeout_all_gaia.load(Ordering::Acquire) {
                return Ok(None);
            }
            mm3a_transport::BleTransport::read_gaia_notification(&self.inner, timeout_ms).await
        })
    }

    fn write_ota<'a>(
        &'a self,
        data: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        mm3a_transport::BleTransport::write_ota(&self.inner, data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        mm3a_transport::BleTransport::read_ota_notification(&self.inner, timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
        mm3a_transport::BleTransport::identity(&self.inner)
    }

    fn negotiated_mtu(&self) -> usize {
        mm3a_transport::BleTransport::negotiated_mtu(&self.inner)
    }

    fn is_connected(&self) -> bool {
        self.connected.load(std::sync::atomic::Ordering::Acquire)
    }

    fn disconnect(
        &self,
    ) -> mm3a_transport::BoxFuture<'_, Result<(), mm3a_transport::TransportError>> {
        Box::pin(async move {
            self.connected
                .store(false, std::sync::atomic::Ordering::Release);
            Ok(())
        })
    }
}

#[tokio::test]
async fn pure_ble_single_timeout_keeps_healthy_link_and_evicts_only_after_three_dead_timeouts() {
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::BleTransport;
    use std::sync::atomic::Ordering;

    let ble = Arc::new(TimeoutControllableBle::new());
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl.clone()),
        None,
        unique_temp_dir("ble-timeout-guard"),
        false,
        true,
    );

    let snap1 = state.refresh_snapshot_async().await.unwrap();
    assert!(snap1.connected && snap1.firmware_track == FirmwareTrack::V2Full);
    assert!(!ctrl.needs_capability_probe());
    assert_eq!(ble.f0_probe_count.load(Ordering::Acquire), 1);
    assert!(state.refresh_snapshot_async().await.unwrap().connected);
    assert_eq!(ble.f0_probe_count.load(Ordering::Acquire), 1);

    ble.timeout_all_gaia.store(true, Ordering::Release);
    let err1 = state
        .set_input_source_async(InputSource::Usb)
        .await
        .unwrap_err();
    assert_eq!(err1.code, ErrorCode::TransportIo);
    assert_eq!(error_reason(&err1), Some("ble_timeout"));
    assert!(state.snapshot().unwrap().connected && ble.is_connected());
    assert_eq!(ctrl.transport_status().await, (false, true));

    let err2 = state
        .set_input_source_async(InputSource::Aux)
        .await
        .unwrap_err();
    assert_eq!(error_reason(&err2), Some("ble_timeout"));
    assert!(state.snapshot().unwrap().connected);
    assert_eq!(ctrl.transport_status().await, (false, true));

    ble.timeout_all_gaia.store(false, Ordering::Release);
    let liveness_before = ble.f31_liveness_count.load(Ordering::Acquire);
    assert!(state.reconcile_after_control_error(&err2).await.is_none());
    assert!(ble.f31_liveness_count.load(Ordering::Acquire) > liveness_before);
    assert!(state.snapshot().unwrap().connected);

    ble.timeout_all_gaia.store(true, Ordering::Release);
    assert!(state.reconcile_after_control_error(&err2).await.is_none());
    assert!(state.reconcile_after_control_error(&err2).await.is_none());
    assert!(state.reconcile_after_control_error(&err2).await.is_some());
    assert!(!state.snapshot().unwrap().connected);
    assert_eq!(ctrl.transport_status().await, (false, false));
}

#[tokio::test]
async fn refresh_from_controller_skips_poll_during_input_switch_quiet_window() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::{
        BleDeviceIdentity, BleTransport, BoxFuture, InMemoryMockTransport, TransportError,
    };

    struct CountingBle {
        inner: InMemoryMockTransport,
        gaia_writes: AtomicUsize,
    }

    impl BleTransport for CountingBle {
        fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            self.gaia_writes.fetch_add(1, Ordering::AcqRel);
            BleTransport::write_gaia(&self.inner, pdu)
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            BleTransport::read_gaia_notification(&self.inner, timeout_ms)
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
            BleTransport::is_connected(&self.inner)
        }

        fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
            BleTransport::disconnect(&self.inner)
        }
    }

    let ble = Arc::new(CountingBle {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        gaia_writes: AtomicUsize::new(0),
    });
    // 使用生产非零 input_switch_settle_ms 启用切源后 2,200 ms 静默保护窗。
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble.clone()),
        ControllerTiming::default(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl.clone()),
        None,
        unique_temp_dir("quiet-window"),
    );

    let initial = state.refresh_snapshot_async().await.unwrap();
    assert!(initial.connected);
    let after_switch = state
        .set_input_source_async(InputSource::Optical)
        .await
        .unwrap();
    assert_eq!(after_switch.input_source, InputSource::Optical);
    assert!(ctrl.is_in_input_switch_quiet_window());

    let writes_before = ble.gaia_writes.load(Ordering::Acquire);
    let cached = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(cached.input_source, InputSource::Optical);
    assert_eq!(
        ble.gaia_writes.load(Ordering::Acquire),
        writes_before,
        "切源静默保护窗内的非强制刷新必须直接返回缓存快照，零额外 BLE 写包"
    );
}

#[tokio::test]
async fn usb_keepalive_toggle_updates_v2_flags_bit5_and_persists_when_requested() {
    use mm3a_protocol::V2_FLAG_USB_KEEPALIVE;

    let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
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
        unique_temp_dir("w84a-usb-keepalive"),
    );
    let _ = state.refresh_snapshot_async().await.unwrap();

    // 1. 持久开启 USB 保持蓝牙连接 -> RAM 与 NVRAM bit5 同时置位
    let enabled_snap = state.set_usb_keepalive_async(true, true).await.unwrap();
    assert_ne!(enabled_snap.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);
    assert!(mock.nvram_cfg().usb_keepalive_enabled());

    // 2. 临时关闭 -> 仅清 RAM bit5，不覆盖 NVRAM
    let temp_off = state.set_usb_keepalive_async(false, false).await.unwrap();
    assert_eq!(temp_off.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);
    assert!(mock.nvram_cfg().usb_keepalive_enabled());

    // 3. 持久关闭 -> RAM 与 NVRAM bit5 同时清零
    let persist_off = state.set_usb_keepalive_async(false, true).await.unwrap();
    assert_eq!(persist_off.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE, 0);
    assert!(!mock.nvram_cfg().usb_keepalive_enabled());
}

#[tokio::test]
async fn off_timer_enforces_firmware_max_254_minutes() {
    let preview = StudioState::with_track(FirmwareTrack::V2Full);
    let sync_err = preview.set_off_timer(true, 255).unwrap_err();
    assert_eq!(error_reason(&sync_err), Some("off_timer_minutes_invalid"));

    let async_err = preview.set_off_timer_async(true, 255).await.unwrap_err();
    assert_eq!(error_reason(&async_err), Some("off_timer_minutes_invalid"));

    let ok_254 = preview.set_off_timer_async(true, 254).await.unwrap();
    assert!(ok_254.sleep.off_timer_enabled);
    assert_eq!(ok_254.sleep.off_timer_minutes, 254);
}

#[test]
fn bt_stream_reflects_live_negotiated_codec_and_rate_instead_of_static_ldac_96k() {
    let mut snap =
        StudioSnapshotDto::for_track(FirmwareTrack::V2Full, PlatformCapabilities::for_os("macos"));
    snap.input_source = InputSource::Bluetooth;
    snap.ldac_enabled = true;

    // 1. macOS 协商 AAC（bt_codec=2）且采样率 48 kHz：绝不能因静态 ldac_enabled=true 显示 96 kHz / LDAC
    snap.vu = Some(mm3a_protocol::StereoVuTelemetry {
        left_peak: 1_000,
        right_peak: 1_000,
        average_peak: 1_000,
        sample_rate_hz: Some(48_000),
        clipping: false,
        bt_state: Some(1),
        bt_codec: Some(2),
        bt_latency_ms: Some(120),
        bt_game_mode: Some(false),
        bt_link_count: Some(1),
        max_peq_bands: Some(18),
        ext_cap_bits: Some(1),
    });
    snap.refresh_stream();
    assert_eq!(snap.stream.sample_rate_hz, 48_000);
    assert_eq!(snap.stream.codec_label, "AAC 256 kbps");

    // 2. 协商 SBC（bt_codec=1）且上报 44.1 kHz：保持 44.1 kHz 与 SBC
    if let Some(ref mut vu) = snap.vu {
        vu.bt_codec = Some(1);
        vu.sample_rate_hz = Some(44_100);
    }
    snap.refresh_stream();
    assert_eq!(snap.stream.sample_rate_hz, 44_100);
    assert_eq!(snap.stream.codec_label, "SBC");

    // 3. 真实协商 LDAC（bt_codec=5）且 96 kHz：如实显示 96 kHz 与 Sony LDAC
    if let Some(ref mut vu) = snap.vu {
        vu.bt_codec = Some(5);
        vu.sample_rate_hz = Some(96_000);
    }
    snap.refresh_stream();
    assert_eq!(snap.stream.sample_rate_hz, 96_000);
    assert_eq!(snap.stream.codec_label, "Sony LDAC 990 kbps");

    // 4. 无 bt_codec 但硬件实报 48 kHz：如实显示 48 kHz 且不虚标 Sony LDAC 990 kbps
    if let Some(ref mut vu) = snap.vu {
        vu.bt_codec = None;
        vu.sample_rate_hz = Some(48_000);
    }
    snap.refresh_stream();
    assert_eq!(snap.stream.sample_rate_hz, 48_000);
    assert_ne!(snap.stream.codec_label, "Sony LDAC 990 kbps");
}

fn new_ble_or_usb_studio(
    hid: Option<Arc<dyn mm3a_transport::HidTransport>>,
    ble: Option<Arc<dyn mm3a_transport::BleTransport>>,
    tag: &str,
) -> (Arc<mm3a_core::Mm3aController>, StudioState) {
    let ctrl = Arc::new(mm3a_core::Mm3aController::with_timing(
        hid,
        ble,
        mm3a_core::ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(mm3a_core::InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl.clone()),
        None,
        unique_temp_dir(tag),
    );
    (ctrl, state)
}

async fn seed_stock125_ble_state(mock: &mm3a_transport::InMemoryMockTransport) {
    use mm3a_protocol::gaia;
    use mm3a_transport::BleTransport;

    let writes = [
        gaia::f5_set_eq_preset(EqPreset::Cinema),
        gaia::f30_set_lr_reverse(true),
        gaia::f14_set_prompt_tone(false, 0, 0).unwrap(),
        gaia::f16_set_ldac(true),
    ];
    for pdu in writes {
        BleTransport::write_gaia(mock, &pdu).await.unwrap();
        let _ = BleTransport::read_gaia_notification(mock, 50)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn stock125_pure_ble_and_pure_usb_refresh_report_true_input_source() {
    use mm3a_transport::InMemoryMockTransport;

    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    seed_stock125_ble_state(&ble_mock).await;
    let (_ble_ctrl, ble_state) = new_ble_or_usb_studio(None, Some(ble_mock), "w113-stock-ble");
    let ble_snap = ble_state.refresh_snapshot_async().await.unwrap();
    assert!(ble_snap.connected);
    assert_eq!(ble_snap.firmware_track, FirmwareTrack::Stock125);
    assert_eq!(ble_snap.input_source, InputSource::Bluetooth);
    assert_eq!(ble_snap.stream.transport, "BT");
    assert_eq!(ble_snap.eq_preset, EqPreset::Cinema);
    assert!(ble_snap.lr_reverse);
    assert!(ble_snap.prompt_tone_muted);
    assert!(ble_snap.ldac_enabled);

    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let (_usb_ctrl, usb_state) = new_ble_or_usb_studio(Some(usb_mock), None, "w113-stock-usb");
    let usb_snap = usb_state.refresh_snapshot_async().await.unwrap();
    assert!(usb_snap.connected);
    assert_eq!(usb_snap.firmware_track, FirmwareTrack::Stock125);
    assert_eq!(usb_snap.input_source, InputSource::Usb);
    assert_eq!(usb_snap.stream.transport, "USB");
}

#[tokio::test]
async fn v2_lite_pure_ble_refresh_follows_f23_input_source_truth() {
    use mm3a_transport::InMemoryMockTransport;

    let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    ble_mock.set_input_source_for_test(InputSource::Aux);
    let (_ctrl, state) = new_ble_or_usb_studio(None, Some(ble_mock.clone()), "w113-lite-f23");

    let aux_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(aux_snap.connected);
    assert_eq!(aux_snap.firmware_track, FirmwareTrack::V2Lite);
    assert_eq!(aux_snap.input_source, InputSource::Aux);
    assert_eq!(aux_snap.stream.transport, "AUX");

    ble_mock.set_input_source_for_test(InputSource::Bluetooth);
    let bt_snap = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(bt_snap.input_source, InputSource::Bluetooth);
    assert_eq!(bt_snap.stream.transport, "BT");
}

#[tokio::test]
async fn rollback_from_v2_full_to_stock125_pure_ble_clears_stale_vu_and_usb_source() {
    use mm3a_transport::InMemoryMockTransport;

    let v2_hid = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let (ctrl, state) = new_ble_or_usb_studio(Some(v2_hid), None, "w113-rollback-q5");
    let v2_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(v2_snap.connected);
    assert_eq!(v2_snap.firmware_track, FirmwareTrack::V2Full);
    assert_eq!(v2_snap.input_source, InputSource::Usb);
    assert!(v2_snap.vu.is_some(), "V2Full 刷新后应包含真实 VU 遥测");

    let stock_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    ctrl.detach_hid().await;
    ctrl.attach_ble(stock_ble).await;

    let stock_snap = state.refresh_snapshot_async().await.unwrap();
    assert!(stock_snap.connected);
    assert_eq!(stock_snap.firmware_track, FirmwareTrack::Stock125);
    assert!(
        stock_snap.vu.is_none(),
        "从 V2Full 刷回 Stock125 后必须清空旧 VU 遥测，避免污染流信息"
    );
    assert_eq!(stock_snap.input_source, InputSource::Bluetooth);
    assert_eq!(stock_snap.stream.transport, "BT");
}

#[tokio::test]
async fn stock125_pure_ble_snapshot_failure_corrects_usb_fallback_and_keeps_timeout_streak() {
    use std::sync::atomic::Ordering;

    let ble = Arc::new(TimeoutControllableBle::with_track(FirmwareTrack::Stock125));
    let (_ctrl, state) = new_ble_or_usb_studio(None, Some(ble.clone()), "w113-stock-fallback");
    let initial = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(initial.input_source, InputSource::Bluetooth);

    state
        .mutate(|s| {
            s.input_source = InputSource::Usb;
            s.refresh_stream();
            Ok(())
        })
        .unwrap();
    state.consecutive_ble_timeouts.store(2, Ordering::Release);
    ble.fail_all_gaia_io.store(true, Ordering::Release);

    let fallback = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(fallback.input_source, InputSource::Bluetooth);
    assert_eq!(fallback.stream.transport, "BT");
    assert_eq!(
        state.consecutive_ble_timeouts.load(Ordering::Acquire),
        2,
        "纯 BLE 读快照失败时严禁误清零 BLE 连续超时计数器"
    );
}

struct FailControllableHid {
    inner: mm3a_transport::InMemoryMockTransport,
    fail_writes: std::sync::atomic::AtomicBool,
}

impl mm3a_transport::HidTransport for FailControllableHid {
    fn write_report<'a>(
        &'a self,
        report: &'a [u8; 64],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        if self.fail_writes.load(std::sync::atomic::Ordering::Acquire) {
            return Box::pin(async {
                Err(mm3a_transport::TransportError::Io {
                    message: "HID 写入失败：设备句柄已卸载".to_owned(),
                })
            });
        }
        mm3a_transport::HidTransport::write_report(&self.inner, report)
    }

    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<[u8; 64]>, mm3a_transport::TransportError>>
    {
        mm3a_transport::HidTransport::read_report(&self.inner, timeout_ms)
    }

    fn identity(&self) -> Option<&mm3a_transport::PhysicalDeviceIdentity> {
        mm3a_transport::HidTransport::identity(&self.inner)
    }
}

#[tokio::test]
async fn dual_transport_hid_io_error_evicts_only_hid_and_keeps_healthy_ble_online() {
    use std::sync::atomic::{AtomicBool, Ordering};

    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::InMemoryMockTransport;

    let hid = Arc::new(FailControllableHid {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        fail_writes: AtomicBool::new(false),
    });
    let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(hid.clone()),
        Some(ble.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::new_with_backends(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        unique_temp_dir("w132b-dual-hid-evict"),
        false,
        true,
    );

    let initial = state.refresh_snapshot_async().await.unwrap();
    assert!(initial.connected);
    assert_eq!(initial.transport_mode, "usb_hid+ble_gaia");
    assert!(initial.can_control_off_timer);

    // (a) W132-A：双链路下死 HID 句柄触发切源时，当次调用内透明卸载失效 HID 并经健康 BLE 成功；
    //     W135：返回快照必须实时同步为 ble_gaia 与 can_control_off_timer = false，不得滞留双链脏态。
    hid.fail_writes.store(true, Ordering::Release);
    let switched = state
        .set_input_source_async(InputSource::Aux)
        .await
        .expect("双链路下 HID 切源失败必须透明回落至健康 BLE 并成功");
    assert!(
        switched.connected,
        "健康 BLE 仍在时严禁广播 connected=false 闪断"
    );
    assert_eq!(switched.input_source, InputSource::Aux);
    assert_eq!(switched.transport_mode, "ble_gaia");
    assert!(!switched.can_control_off_timer);
    assert_eq!(
        ctrl.transport_status().await,
        (false, true),
        "HID I/O 失败在双链路下必须仅驱逐 HID，严禁卸载健康 BLE"
    );

    // 随后下一次切源直接走保留的健康 BLE 通道成功。
    let via_ble = state
        .set_input_source_async(InputSource::Optical)
        .await
        .unwrap();
    assert!(via_ble.connected);
    assert_eq!(via_ble.input_source, InputSource::Optical);
    assert_eq!(via_ble.transport_mode, "ble_gaia");

    // (b) 不可回落 BLE 的 HID 专属命令（set_pre_gain_db）失败时返回 TransportIo(channel=hid)，
    //     经 reconcile_after_control_error 精准仅驱逐 HID 并维持健康 BLE 在线。
    let failing_hid = Arc::new(FailControllableHid {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        fail_writes: AtomicBool::new(false),
    });
    ctrl.attach_hid(failing_hid.clone()).await;
    let reattached = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(reattached.transport_mode, "usb_hid+ble_gaia");
    assert!(reattached.can_control_off_timer);
    assert_eq!(ctrl.transport_status().await, (true, true));

    failing_hid.fail_writes.store(true, Ordering::Release);
    let err = state.set_pre_gain_db_async(-3.0).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::TransportIo);
    assert_eq!(
        err.details
            .as_ref()
            .and_then(|d| d.get("channel"))
            .and_then(serde_json::Value::as_str),
        Some("hid")
    );
    let downgraded = state
        .reconcile_after_control_error(&err)
        .await
        .expect("HID 精准驱逐应平滑更新 transport_mode 为 ble_gaia");
    assert_eq!(
        ctrl.transport_status().await,
        (false, true),
        "HID 专属命令 I/O 失败必须仅驱逐 HID，严禁卸载健康 BLE"
    );
    assert!(downgraded.connected);
    assert_eq!(downgraded.transport_mode, "ble_gaia");
    assert!(!downgraded.can_control_off_timer);

    // 对称回归：双链路下显式 details.channel = "ble" 的 TransportIo 仅驱逐 BLE 并保留健康 USB HID。
    let healthy_hid = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    ctrl.attach_hid(healthy_hid).await;
    let _ = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(ctrl.transport_status().await, (true, true));
    let ble_err = CommandError::transport_io(
        "BLE GATT 写入异常",
        Some(serde_json::json!({ "reason": "transport_io", "channel": "ble" })),
    );
    let after_ble_evict = state
        .reconcile_after_control_error(&ble_err)
        .await
        .expect("BLE 精准驱逐应平滑更新 transport_mode 为 usb_hid");
    assert_eq!(ctrl.transport_status().await, (true, false));
    assert!(after_ble_evict.connected);
    assert_eq!(after_ble_evict.transport_mode, "usb_hid");
    assert!(after_ble_evict.can_control_off_timer);
}

#[tokio::test]
async fn single_transport_switch_grace_window_suppresses_false_offline_and_fails_closed_after_expiry()
 {
    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::InMemoryMockTransport;

    use crate::services::device::{
        INPUT_SWITCH_GRACE_HANDOFF_MS, INPUT_SWITCH_GRACE_STANDARD_MS, plan_input_switch_grace,
    };

    // 1. 宽限期计划矩阵：物理交接 3,500 ms，双链/纯 BLE 非交接 2,200 ms。
    let usb_to_aux_no_ble = plan_input_switch_grace(
        InputSource::Usb,
        InputSource::Aux,
        FirmwareTrack::V2Full,
        true,
        false,
    );
    assert_eq!(usb_to_aux_no_ble.grace_ms, INPUT_SWITCH_GRACE_HANDOFF_MS);
    assert!(usb_to_aux_no_ble.expects_physical_handoff);
    assert!(usb_to_aux_no_ble.needs_proactive_ble_discovery);

    let lite_bt_to_usb = plan_input_switch_grace(
        InputSource::Bluetooth,
        InputSource::Usb,
        FirmwareTrack::V2Lite,
        false,
        true,
    );
    assert_eq!(lite_bt_to_usb.grace_ms, INPUT_SWITCH_GRACE_HANDOFF_MS);
    assert!(lite_bt_to_usb.expects_physical_handoff);
    assert!(!lite_bt_to_usb.needs_proactive_ble_discovery);

    let dual_usb_to_aux = plan_input_switch_grace(
        InputSource::Usb,
        InputSource::Aux,
        FirmwareTrack::V2Full,
        true,
        true,
    );
    assert_eq!(dual_usb_to_aux.grace_ms, INPUT_SWITCH_GRACE_STANDARD_MS);
    assert!(!dual_usb_to_aux.expects_physical_handoff);
    assert!(!dual_usb_to_aux.needs_proactive_ble_discovery);

    let ble_aux_to_opt = plan_input_switch_grace(
        InputSource::Aux,
        InputSource::Optical,
        FirmwareTrack::V2Full,
        false,
        true,
    );
    assert_eq!(ble_aux_to_opt.grace_ms, INPUT_SWITCH_GRACE_STANDARD_MS);

    // 2. 单通道 USB 切离至 AUX：激活 3,500 ms 宽限期；交接空窗 (false, false) 不闪断且错误标 switch_handoff_pending。
    let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(usb_mock),
        None,
        ControllerTiming::default(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(Arc::clone(&ctrl)),
        None,
        unique_temp_dir("w132b-grace-window"),
    );

    let initial = state.refresh_snapshot_async().await.unwrap();
    assert!(initial.connected && initial.transport_mode == "usb_hid");

    let switched = state
        .set_input_source_async(InputSource::Aux)
        .await
        .unwrap();
    assert_eq!(switched.input_source, InputSource::Aux);
    assert!(state.is_in_input_switch_grace_window());
    assert!(
        state.input_switch_grace_remaining_ms() > 2_500,
        "无 BLE 单链切离 USB 必须激活 3,500 ms 交接宽限期"
    );

    // 物理交接空窗：USB 已卸载、BLE 尚未重连。
    ctrl.detach_hid().await;
    assert_eq!(ctrl.transport_status().await, (false, false));

    let during_handoff = state.refresh_snapshot_async().await.unwrap();
    assert!(
        during_handoff.connected,
        "交接宽限期内双通道暂空不得广播 connected=false 假断联"
    );
    assert_eq!(during_handoff.input_source, InputSource::Aux);

    // 交接宽限期内再触发一次瞬态失败切源：必须标 reason = switch_handoff_pending 且维持乐观在线态。
    let handoff_err = state
        .set_input_source_async(InputSource::Optical)
        .await
        .unwrap_err();
    assert_eq!(
        error_reason(&handoff_err),
        Some("switch_handoff_pending"),
        "宽限期内瞬态交接错误必须标记为 switch_handoff_pending，避免前端误弹红色错误吐司"
    );
    assert!(handoff_err.recoverable);
    assert!(state.snapshot().unwrap().connected);

    // 3. 宽限期到期后仍无传输通道挂载：立即 Fail-Closed 收敛为 connected=false。
    state.set_input_switch_grace_window_for_test(45);
    tokio::time::sleep(Duration::from_millis(75)).await;
    assert!(!state.is_in_input_switch_grace_window());

    let after_expiry = state.refresh_snapshot_async().await.unwrap();
    assert!(
        !after_expiry.connected,
        "宽限期到期且仍无链路时必须严格 Fail-Closed 收敛为 connected=false"
    );
    assert_eq!(after_expiry.transport_mode, "disconnected");
}

struct SlowRecordingBle {
    inner: mm3a_transport::InMemoryMockTransport,
    in_flight: std::sync::atomic::AtomicUsize,
    max_concurrent: std::sync::atomic::AtomicUsize,
    switched_targets: std::sync::Mutex<Vec<InputSource>>,
    first_switch_started: tokio::sync::Notify,
    first_switch_release: tokio::sync::Notify,
}

impl mm3a_transport::BleTransport for SlowRecordingBle {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        use mm3a_protocol::{GaiaFeature, gaia_ops};
        use std::sync::atomic::Ordering;

        let pdu_vec = pdu.to_vec();
        Box::pin(async move {
            let is_f23_set = pdu_vec.len() >= 5
                && pdu_vec[2] == GaiaFeature::AudioResource.request_byte()
                && pdu_vec[3] == gaia_ops::F23_SET_INPUT_SOURCE;
            if is_f23_set {
                let active = self.in_flight.fetch_add(1, Ordering::AcqRel) + 1;
                self.max_concurrent.fetch_max(active, Ordering::AcqRel);
                let target = InputSource::try_from(pdu_vec[4]).expect("valid F23 input source");
                let is_first = {
                    let mut list = self.switched_targets.lock().unwrap();
                    list.push(target);
                    list.len() == 1
                };
                if is_first {
                    self.first_switch_started.notify_waiters();
                    self.first_switch_release.notified().await;
                }
                let res = mm3a_transport::BleTransport::write_gaia(&self.inner, &pdu_vec).await;
                self.in_flight.fetch_sub(1, Ordering::AcqRel);
                return res;
            }
            mm3a_transport::BleTransport::write_gaia(&self.inner, &pdu_vec).await
        })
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
        mm3a_transport::BleTransport::write_ota(&self.inner, data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        mm3a_transport::BleTransport::read_ota_notification(&self.inner, timeout_ms)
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
        mm3a_transport::BleTransport::disconnect(&self.inner)
    }
}

#[tokio::test]
async fn backend_input_switch_coalescer_collapses_rapid_switches_without_concurrent_collisions() {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};
    use mm3a_transport::InMemoryMockTransport;

    let ble = Arc::new(SlowRecordingBle {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        in_flight: AtomicUsize::new(0),
        max_concurrent: AtomicUsize::new(0),
        switched_targets: Mutex::new(Vec::new()),
        first_switch_started: tokio::sync::Notify::new(),
        first_switch_release: tokio::sync::Notify::new(),
    });
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let state = Arc::new(StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        unique_temp_dir("w132b-coalescer"),
    ));

    let _ = state.refresh_snapshot_async().await.unwrap();

    // 第 1 次切源 USB 进入在途后，迅速连发 AUX -> Optical -> Coax，应折叠中间态并仅执行 USB -> Coax。
    let st1 = Arc::clone(&state);
    let t1 = tokio::spawn(async move { st1.set_input_source_async(InputSource::Usb).await });

    ble.first_switch_started.notified().await;

    let st2 = Arc::clone(&state);
    let t2 = tokio::spawn(async move { st2.set_input_source_async(InputSource::Aux).await });
    tokio::task::yield_now().await;

    let st3 = Arc::clone(&state);
    let t3 = tokio::spawn(async move { st3.set_input_source_async(InputSource::Optical).await });
    tokio::task::yield_now().await;

    let st4 = Arc::clone(&state);
    let t4 = tokio::spawn(async move { st4.set_input_source_async(InputSource::Coax).await });
    tokio::time::sleep(Duration::from_millis(20)).await;

    ble.first_switch_release.notify_waiters();

    let (r1, r2, r3, r4) = tokio::join!(t1, t2, t3, t4);
    for res in [r1, r2, r3, r4] {
        let snap = res.unwrap().unwrap();
        assert_eq!(snap.input_source, InputSource::Coax);
    }

    assert_eq!(
        ble.max_concurrent.load(Ordering::Acquire),
        1,
        "后端 latest-wins 合并器必须严格 single-flight，绝不出现并发硬件切源冲突"
    );
    let recorded = ble.switched_targets.lock().unwrap().clone();
    assert_eq!(
        recorded,
        vec![InputSource::Usb, InputSource::Coax],
        "中间态 AUX 与 Optical 必须被 latest-wins 折叠，仅下发首跳 USB 与最终目标 Coax"
    );
}

struct CountingBleForVisibilityTest {
    inner: mm3a_transport::InMemoryMockTransport,
    vu_reads: std::sync::atomic::AtomicUsize,
    auto_sleep_reads: std::sync::atomic::AtomicUsize,
    boot_cfg_reads: std::sync::atomic::AtomicUsize,
}

impl CountingBleForVisibilityTest {
    fn new() -> Self {
        use std::sync::atomic::AtomicUsize;
        Self {
            inner: mm3a_transport::InMemoryMockTransport::new(FirmwareTrack::V2Full),
            vu_reads: AtomicUsize::new(0),
            auto_sleep_reads: AtomicUsize::new(0),
            boot_cfg_reads: AtomicUsize::new(0),
        }
    }
}

impl mm3a_transport::BleTransport for CountingBleForVisibilityTest {
    fn write_gaia<'a>(
        &'a self,
        pdu: &'a [u8],
    ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
        use mm3a_protocol::{GaiaFeature, gaia_ops};
        use std::sync::atomic::Ordering;
        if pdu.len() >= 4 && pdu[2] == GaiaFeature::UnifiedV2.request_byte() {
            match pdu[3] {
                gaia_ops::F31_GET_VU_TELEMETRY => {
                    self.vu_reads.fetch_add(1, Ordering::AcqRel);
                }
                gaia_ops::F31_GET_AUTO_SLEEP => {
                    self.auto_sleep_reads.fetch_add(1, Ordering::AcqRel);
                }
                gaia_ops::F31_GET_BOOT_CONFIG => {
                    self.boot_cfg_reads.fetch_add(1, Ordering::AcqRel);
                }
                _ => {}
            }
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
        mm3a_transport::BleTransport::write_ota(&self.inner, data)
    }

    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
    {
        mm3a_transport::BleTransport::read_ota_notification(&self.inner, timeout_ms)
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
        mm3a_transport::BleTransport::disconnect(&self.inner)
    }
}

#[tokio::test]
async fn pure_ble_skips_vu_when_main_hidden_and_manual_refresh_invalidates_static_cache() {
    use std::sync::atomic::Ordering;

    use mm3a_core::{ControllerTiming, InMemoryPreferenceStore, Mm3aController};

    let ble = Arc::new(CountingBleForVisibilityTest::new());
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let state = StudioState::production(
        Arc::new(InMemoryPreferenceStore::default()),
        Arc::new(mm3a_community::InMemoryCredentialStore::new()),
        Some(ctrl),
        None,
        std::env::temp_dir().join("mm3a-test-w149b-vu-skip"),
    );

    // 1. 主窗口可见：首次刷新拉取静态配置（op 0x01/0x08）+ VU（op 0x0A）。
    assert!(state.is_main_window_visible());
    let s1 = state.refresh_snapshot_async().await.unwrap();
    assert!(s1.connected);
    assert!(s1.vu.is_some());
    let vu_after_1 = ble.vu_reads.load(Ordering::Acquire);
    let sleep_after_1 = ble.auto_sleep_reads.load(Ordering::Acquire);
    let boot_after_1 = ble.boot_cfg_reads.load(Ordering::Acquire);
    assert!(vu_after_1 >= 1 && sleep_after_1 >= 1 && boot_after_1 >= 1);

    // 2. 主窗口隐藏：纯 BLE 刷新必须跳过 read_vu_telemetry()（0 次新增 op 0x0A），且静态缓存命中。
    let (was_main, _) = state.set_main_window_visible(false);
    assert!(was_main);
    let s2 = state.refresh_snapshot_async().await.unwrap();
    assert!(s2.connected);
    assert_eq!(ble.vu_reads.load(Ordering::Acquire), vu_after_1);
    assert_eq!(ble.auto_sleep_reads.load(Ordering::Acquire), sleep_after_1);
    assert_eq!(ble.boot_cfg_reads.load(Ordering::Acquire), boot_after_1);

    // 3. 恢复主窗口可见：立即恢复 VU 遥测拉取，但静态配置仍命中缓存。
    let _ = state.set_main_window_visible(true);
    let _ = state.refresh_snapshot_async().await.unwrap();
    assert_eq!(ble.vu_reads.load(Ordering::Acquire), vu_after_1 + 1);
    assert_eq!(ble.auto_sleep_reads.load(Ordering::Acquire), sleep_after_1);
    assert_eq!(ble.boot_cfg_reads.load(Ordering::Acquire), boot_after_1);

    // 4. 手动刷新（refresh_snapshot_for_user_request）必须失效静态缓存，强制重新拉取 op 0x01/0x08。
    let _ = state.refresh_snapshot_for_user_request(None).await.unwrap();
    assert_eq!(
        ble.auto_sleep_reads.load(Ordering::Acquire),
        sleep_after_1 + 1
    );
    assert_eq!(ble.boot_cfg_reads.load(Ordering::Acquire), boot_after_1 + 1);

    // 5. BUG-FW5 结构化错误映射：bt_stack_powered_down -> InvalidArgs + reason="bt_stack_powered_down"。
    let cmd_err = CommandError::from(CoreError::bt_stack_powered_down("bt_enter_pairing"));
    assert_eq!(cmd_err.code, ErrorCode::InvalidArgs);
    assert_eq!(cmd_err.detail_reason(), Some("bt_stack_powered_down"));
}

#[tokio::test]
async fn pure_ble_v2_unverified_in_usb_auto_reprobes_build_rev_on_bt_switch() {
    use crate::snapshot::FirmwareUpdateState;
    use mm3a_transport::InMemoryMockTransport;

    // 1. 旧版 v2-full（rev=0）在 USB 非蓝牙态下通过纯 BLE 接入 -> UnverifiedInBackground。
    let ble_old =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_firmware_build_rev(0));
    ble_old.set_input_source_for_test(InputSource::Usb);
    let (_ctrl_old, state_old) =
        new_ble_or_usb_studio(None, Some(ble_old.clone()), "auto-reprobe-old");

    let snap_usb = state_old.refresh_snapshot_async().await.unwrap();
    assert!(snap_usb.connected);
    assert_eq!(snap_usb.firmware_track, FirmwareTrack::V2Full);
    assert_eq!(snap_usb.capabilities.firmware_build_rev, None);
    assert_eq!(
        snap_usb.firmware_update.state,
        FirmwareUpdateState::UnverifiedInBackground
    );
    assert!(!snap_usb.firmware_update.update_available);

    // 切至蓝牙模式后，下一次快照刷新应自动补探 F23 op 0x03，立刻呈现 UpdateAvailable。
    ble_old.set_input_source_for_test(InputSource::Bluetooth);
    let snap_bt = state_old.refresh_snapshot_async().await.unwrap();
    assert_eq!(snap_bt.input_source, InputSource::Bluetooth);
    assert_eq!(snap_bt.capabilities.firmware_build_rev, Some(0));
    assert_eq!(
        snap_bt.firmware_update.state,
        FirmwareUpdateState::UpdateAvailable
    );
    assert!(snap_bt.firmware_update.update_available);

    // 2. 最新版 v2-full（rev=2）在 USB 非蓝牙态接入 -> 切至蓝牙后自动收敛为 UpToDate。
    let ble_latest = Arc::new(
        InMemoryMockTransport::new(FirmwareTrack::V2Full)
            .with_firmware_build_rev(mm3a_fot::bundled_v2_build_revision()),
    );
    ble_latest.set_input_source_for_test(InputSource::Usb);
    let (_ctrl_latest, state_latest) =
        new_ble_or_usb_studio(None, Some(ble_latest.clone()), "auto-reprobe-latest");

    let snap_latest_usb = state_latest.refresh_snapshot_async().await.unwrap();
    assert_eq!(
        snap_latest_usb.firmware_update.state,
        FirmwareUpdateState::UnverifiedInBackground
    );

    ble_latest.set_input_source_for_test(InputSource::Bluetooth);
    let snap_latest_bt = state_latest.refresh_snapshot_async().await.unwrap();
    assert_eq!(
        snap_latest_bt.capabilities.firmware_build_rev,
        Some(mm3a_fot::bundled_v2_build_revision())
    );
    assert_eq!(
        snap_latest_bt.firmware_update.state,
        FirmwareUpdateState::UpToDate
    );
    assert!(!snap_latest_bt.firmware_update.update_available);
}
