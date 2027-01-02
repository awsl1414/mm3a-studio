use std::collections::VecDeque;
use std::sync::Mutex;

use mm3a_protocol::constants::{
    BLE_ATT_ERR_INSUFFICIENT_AUTH, BLE_DEFAULT_MTU, COMPACT_CAP_FINE_VOL_100,
    COMPACT_CAP_PEQ_18BAND, GAIA_SERVICE_UUID, MASTER_VOL_MAX_LEGACY, OTA_SERVICE_UUID,
    V2_PROFILE_ID_DEBUG, V2_PROFILE_ID_FULL, V2_SNAPSHOT_PAGE0_MAGIC,
};
use mm3a_protocol::{GaiaFeature, GaiaPdu, gaia_ops};
use mm3a_transport::{BleDeviceIdentity, BoxFuture, TransportError};

use super::*;

struct GuardMockBleTransport {
    identity: BleDeviceIdentity,
    f0_error_code: u8,
    f31_compact_response: Option<Vec<u8>>,
    rx_queue: Mutex<VecDeque<Vec<u8>>>,
    tx_log: Mutex<Vec<Vec<u8>>>,
}

impl GuardMockBleTransport {
    fn new(f0_error_code: u8, f31_compact_response: Option<Vec<u8>>) -> Self {
        Self {
            identity: BleDeviceIdentity {
                peripheral_id: Some("AA:BB:CC:DD:EE:19".to_owned()),
                service_uuids: vec![GAIA_SERVICE_UUID.to_owned(), OTA_SERVICE_UUID.to_owned()],
                advertised_name: Some("MOONDROP MM3A".to_owned()),
                reported_serial: None,
            },
            f0_error_code,
            f31_compact_response,
            rx_queue: Mutex::new(VecDeque::new()),
            tx_log: Mutex::new(Vec::new()),
        }
    }

    fn build_compact_snapshot(
        profile_id: u8,
        supports_18band: bool,
        supports_fine_vol_100: bool,
    ) -> Vec<u8> {
        let mut payload = vec![0u8; 16];
        payload[0] = V2_SNAPSHOT_PAGE0_MAGIC;
        payload[1] = profile_id;
        payload[2] = 1; // USB input source (MODE 19)
        payload[4] = 10; // master volume
        if supports_18band {
            payload[15] |= COMPACT_CAP_PEQ_18BAND;
        }
        if supports_fine_vol_100 {
            payload[15] |= COMPACT_CAP_FINE_VOL_100;
        }
        GaiaPdu::new(
            GaiaFeature::UnifiedV2.response_byte(),
            gaia_ops::F31_GET_COMPACT_SNAPSHOT,
            payload,
        )
        .encode_ble()
        .unwrap()
    }

    fn tx_log(&self) -> Vec<Vec<u8>> {
        self.tx_log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl BleTransport for GuardMockBleTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        let pdu_vec = pdu.to_vec();
        Box::pin(async move {
            self.tx_log
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(pdu_vec.clone());
            if pdu_vec.len() >= 4 && pdu_vec[2] == GaiaFeature::Core.request_byte() {
                return Err(TransportError::BleAttRejected {
                    att_error_code: self.f0_error_code,
                    operation: "GAIA_RX_1101",
                    hint: "Guard v2 rejected non-BT F0 CORE",
                });
            }
            if pdu_vec.len() >= 4
                && pdu_vec[2] == GaiaFeature::UnifiedV2.request_byte()
                && pdu_vec[3] == gaia_ops::F31_GET_COMPACT_SNAPSHOT
                && let Some(ref rsp) = self.f31_compact_response
            {
                self.rx_queue
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push_back(rsp.clone());
            }
            Ok(())
        })
    }

    fn read_gaia_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            Ok(self
                .rx_queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop_front())
        })
    }

    fn write_ota<'a>(&'a self, _data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async { Ok(()) })
    }

    fn read_ota_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async { Ok(None) })
    }

    fn identity(&self) -> Option<&BleDeviceIdentity> {
        Some(&self.identity)
    }

    fn negotiated_mtu(&self) -> usize {
        BLE_DEFAULT_MTU
    }

    fn is_connected(&self) -> bool {
        true
    }

    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn probe_via_ble_falls_back_to_f31_compact_snapshot_on_guard_v2_att_0x08() {
    let timing = ControllerTiming::fast_for_tests();

    // 1. USB 模式开启 usbKeepBle 触发 Guard v2 ATT 0x08，跳过 F0 CORE 精准识别 V2Full 18 段 + 100 档精细音量。
    let full_18 = GuardMockBleTransport::new(
        BLE_ATT_ERR_INSUFFICIENT_AUTH,
        Some(GuardMockBleTransport::build_compact_snapshot(
            V2_PROFILE_ID_FULL,
            true,
            true,
        )),
    );
    let outcome_full = probe_via_ble(&full_18, timing).await.unwrap();
    assert_eq!(outcome_full.capabilities.track, FirmwareTrack::V2Full);
    assert_eq!(outcome_full.capabilities.max_peq_bands, 18);
    assert_eq!(outcome_full.capabilities.master_vol_max, 100);
    assert_eq!(outcome_full.model_name.as_deref(), Some("MOONDROP MM3A"));
    assert_eq!(outcome_full.firmware_version, None);

    // 2. 同场景识别旧版 8 段 / 16 档 V2Full 与 V2Debug。
    let legacy_full = GuardMockBleTransport::new(
        BLE_ATT_ERR_INSUFFICIENT_AUTH,
        Some(GuardMockBleTransport::build_compact_snapshot(
            V2_PROFILE_ID_FULL,
            false,
            false,
        )),
    );
    let outcome_legacy = probe_via_ble(&legacy_full, timing).await.unwrap();
    assert_eq!(outcome_legacy.capabilities.track, FirmwareTrack::V2Full);
    assert_eq!(outcome_legacy.capabilities.max_peq_bands, 8);
    assert_eq!(outcome_legacy.capabilities.master_vol_max, 16);

    let debug = GuardMockBleTransport::new(
        BLE_ATT_ERR_INSUFFICIENT_AUTH,
        Some(GuardMockBleTransport::build_compact_snapshot(
            V2_PROFILE_ID_DEBUG,
            true,
            true,
        )),
    );
    let outcome_debug = probe_via_ble(&debug, timing).await.unwrap();
    assert_eq!(outcome_debug.capabilities.track, FirmwareTrack::V2Debug);
    assert_eq!(outcome_debug.capabilities.max_peq_bands, 18);
    assert_eq!(outcome_debug.capabilities.master_vol_max, 100);

    // 旧版缺省 master_vol_max 的 JSON 反序列化应安全回退为 16。
    let mut caps_val =
        serde_json::to_value(DeviceCapabilities::for_track(FirmwareTrack::V2Full)).unwrap();
    caps_val.as_object_mut().unwrap().remove("master_vol_max");
    let decoded_caps: DeviceCapabilities = serde_json::from_value(caps_val).unwrap();
    assert_eq!(decoded_caps.master_vol_max, MASTER_VOL_MAX_LEGACY);
}

#[tokio::test]
async fn probe_via_ble_remains_fail_closed_when_f31_unavailable_or_non_guard_error() {
    let timing = ControllerTiming::fast_for_tests();

    // 1. F0 CORE 报 ATT 0x08 但 F31 op 0x07（含 1 次复探）无响应（非 v2-full/v2-debug）：
    //    必须返回原始 Guard 错误，绝不猜 Stock125 或继续盲探 F23/F30。
    let no_f31 = GuardMockBleTransport::new(BLE_ATT_ERR_INSUFFICIENT_AUTH, None);
    let err = probe_via_ble(&no_f31, timing).await.unwrap_err();
    assert!(err.is_ble_guard_non_bt_rejected());
    let tx_log = no_f31.tx_log();
    assert_eq!(
        tx_log.len(),
        3,
        "仅允许发 1 次 F0 CORE 与最多 2 次 F31 op 0x07，禁止继续盲探 F23/F30"
    );
    assert!(
        tx_log.iter().all(|pdu| {
            pdu.len() >= 4
                && (pdu[2] == GaiaFeature::Core.request_byte()
                    || (pdu[2] == GaiaFeature::UnifiedV2.request_byte()
                        && pdu[3] == gaia_ops::F31_GET_COMPACT_SNAPSHOT))
        }),
        "不得包含 F23/F30 探测帧"
    );

    // 2. 非 Guard v2 拒绝（例如 ATT 0x05）：必须立即 Fail-Closed 退出，绝不发 F31。
    let non_guard = GuardMockBleTransport::new(
        0x05,
        Some(GuardMockBleTransport::build_compact_snapshot(
            V2_PROFILE_ID_FULL,
            true,
            true,
        )),
    );
    let err_non_guard = probe_via_ble(&non_guard, timing).await.unwrap_err();
    assert!(!err_non_guard.is_ble_guard_non_bt_rejected());
    assert_eq!(non_guard.tx_log().len(), 1);
}

#[tokio::test]
async fn probe_via_ble_succeeds_directly_via_f0_in_non_bt_w73_mode_for_all_v2_tracks() {
    use mm3a_protocol::InputSource;
    use mm3a_transport::InMemoryMockTransport;

    let timing = ControllerTiming::fast_for_tests();

    // 1. 新版 v2-full / v2-debug 在 USB/AUX 非蓝牙背景态直接放行 4 B 只读 F0 CORE，保留完整型号与版本。
    for (track, expected_ver) in [
        (FirmwareTrack::V2Full, "1.2.5-v2-full"),
        (FirmwareTrack::V2Debug, "1.2.5-v2-debug"),
    ] {
        let mock = InMemoryMockTransport::new(track);
        mock.set_input_source_and_mode_for_test(InputSource::Usb, 6);
        let outcome = probe_via_ble(&mock, timing).await.unwrap();
        assert_eq!(outcome.capabilities.track, track);
        assert_eq!(outcome.capabilities.max_peq_bands, 18);
        assert_eq!(outcome.capabilities.master_vol_max, 100);
        assert_eq!(outcome.model_name.as_deref(), Some("MOONDROP MM3A"));
        assert_eq!(outcome.firmware_version.as_deref(), Some(expected_ver));
    }

    // 2. 新版 v2-lite 在 AUX 非蓝牙背景态放行 4 B 只读 F0 CORE + F23，精准识别 V2Lite 与版本号。
    let lite_mock = InMemoryMockTransport::new(FirmwareTrack::V2Lite);
    lite_mock.set_input_source_for_test(InputSource::Aux);
    let lite_outcome = probe_via_ble(&lite_mock, timing).await.unwrap();
    assert_eq!(lite_outcome.capabilities.track, FirmwareTrack::V2Lite);
    assert_eq!(lite_outcome.capabilities.max_peq_bands, 8);
    assert_eq!(lite_outcome.capabilities.master_vol_max, 16);
    assert_eq!(lite_outcome.model_name.as_deref(), Some("MOONDROP MM3A"));
    assert_eq!(
        lite_outcome.firmware_version.as_deref(),
        Some("1.2.5-v2-lite")
    );
}

#[tokio::test(start_paused = true)]
#[allow(clippy::too_many_lines)]
async fn probe_via_ble_retries_f31_on_transient_timeout_without_downgrading_to_v2lite() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct JitteryV2FullBleTransport {
        identity: BleDeviceIdentity,
        f31_attempts: AtomicUsize,
        observed_timeouts: Mutex<Vec<u64>>,
        rx_queue: Mutex<VecDeque<Vec<u8>>>,
    }

    impl JitteryV2FullBleTransport {
        fn new() -> Self {
            Self {
                identity: BleDeviceIdentity {
                    peripheral_id: Some("AA:BB:CC:DD:EE:22".to_owned()),
                    service_uuids: vec![GAIA_SERVICE_UUID.to_owned(), OTA_SERVICE_UUID.to_owned()],
                    advertised_name: Some("MOONDROP MM3A".to_owned()),
                    reported_serial: None,
                },
                f31_attempts: AtomicUsize::new(0),
                observed_timeouts: Mutex::new(Vec::new()),
                rx_queue: Mutex::new(VecDeque::new()),
            }
        }
    }

    impl BleTransport for JitteryV2FullBleTransport {
        fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            let pdu_vec = pdu.to_vec();
            Box::pin(async move {
                if pdu_vec.len() < 4 {
                    return Ok(());
                }
                let mut q = self
                    .rx_queue
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if pdu_vec[2] == GaiaFeature::Core.request_byte()
                    && pdu_vec[3] == gaia_ops::F0_GET_DEVICE_NAME
                {
                    q.push_back(
                        GaiaPdu::new(
                            GaiaFeature::Core.response_byte(),
                            gaia_ops::F0_GET_DEVICE_NAME,
                            b"MOONDROP MM3A".to_vec(),
                        )
                        .encode_ble()
                        .unwrap(),
                    );
                } else if pdu_vec[2] == GaiaFeature::Core.request_byte()
                    && pdu_vec[3] == gaia_ops::F0_GET_FIRMWARE_VERSION
                {
                    q.push_back(
                        GaiaPdu::new(
                            GaiaFeature::Core.response_byte(),
                            gaia_ops::F0_GET_FIRMWARE_VERSION,
                            b"1.2.5-v2-full".to_vec(),
                        )
                        .encode_ble()
                        .unwrap(),
                    );
                } else if pdu_vec[2] == GaiaFeature::UnifiedV2.request_byte()
                    && pdu_vec[3] == gaia_ops::F31_GET_COMPACT_SNAPSHOT
                {
                    let attempt = self.f31_attempts.fetch_add(1, Ordering::AcqRel);
                    // 首次 F31 op 0x07 模拟切源黑洞超时（不入队响应）；第二次复探正常返回 V2Full 18 段。
                    if attempt >= 1 {
                        q.push_back(GuardMockBleTransport::build_compact_snapshot(
                            V2_PROFILE_ID_FULL,
                            true,
                            true,
                        ));
                    }
                } else if pdu_vec[2] == GaiaFeature::AudioResource.request_byte() {
                    // 即使 F23 GET 可达，也绝不允许因首次 F31 抖动就误降级到 V2Lite。
                    q.push_back(
                        GaiaPdu::new(
                            GaiaFeature::AudioResource.response_byte(),
                            gaia_ops::F23_GET_INPUT_SOURCE,
                            vec![1],
                        )
                        .encode_ble()
                        .unwrap(),
                    );
                }
                Ok(())
            })
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            Box::pin(async move {
                if timeout_ms > 0 {
                    self.observed_timeouts
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(timeout_ms);
                }
                Ok(self
                    .rx_queue
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pop_front())
            })
        }

        fn write_ota<'a>(&'a self, _data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
            Box::pin(async { Ok(()) })
        }

        fn read_ota_notification(
            &self,
            _timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            Box::pin(async { Ok(None) })
        }

        fn identity(&self) -> Option<&BleDeviceIdentity> {
            Some(&self.identity)
        }

        fn negotiated_mtu(&self) -> usize {
            BLE_DEFAULT_MTU
        }

        fn is_connected(&self) -> bool {
            true
        }

        fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
            Box::pin(async { Ok(()) })
        }
    }

    // 生产超时配置（query_gap_ms=0 避免单测睡眠，hid_read_timeout_ms=250 校验自动提升至 >= 1,000 ms）。
    let timing = ControllerTiming {
        hid_read_timeout_ms: DEFAULT_HID_READ_TIMEOUT_MS,
        query_gap_ms: 0,
        ..ControllerTiming::fast_for_tests()
    };
    let mock = JitteryV2FullBleTransport::new();
    let outcome = probe_via_ble(&mock, timing).await.unwrap();

    assert_eq!(outcome.capabilities.track, FirmwareTrack::V2Full);
    assert_eq!(outcome.capabilities.max_peq_bands, 18);
    assert_eq!(outcome.capabilities.master_vol_max, 100);
    assert!(outcome.capabilities.supports_ble_gaia_f31);
    assert_eq!(mock.f31_attempts.load(Ordering::Acquire), 2);
    let timeouts = mock
        .observed_timeouts
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert!(
        !timeouts.is_empty() && timeouts.iter().all(|&ms| ms >= 1_000),
        "生产时序下所有 BLE 探针超时均必须 >= 1,000 ms，实际：{timeouts:?}"
    );
}

#[tokio::test]
async fn probe_via_usb_and_ble_reports_v2_build_revision_and_handles_legacy_gracefully() {
    use mm3a_transport::InMemoryMockTransport;

    let timing = ControllerTiming::fast_for_tests();

    // 1. 原厂 Stock125（USB & BLE）必须保持 firmware_build_rev == None，绝不伪造 v2 构建号。
    let stock_usb = InMemoryMockTransport::new(FirmwareTrack::Stock125);
    let stock_usb_out = probe_via_usb(&stock_usb, timing).await.unwrap();
    assert_eq!(stock_usb_out.capabilities.track, FirmwareTrack::Stock125);
    assert_eq!(stock_usb_out.capabilities.firmware_build_rev, None);

    let stock_ble = InMemoryMockTransport::new(FirmwareTrack::Stock125);
    let stock_ble_out = probe_via_ble(&stock_ble, timing).await.unwrap();
    assert_eq!(stock_ble_out.capabilities.track, FirmwareTrack::Stock125);
    assert_eq!(stock_ble_out.capabilities.firmware_build_rev, None);
    assert!(
        !stock_ble.gaia_tx_log().iter().any(|pdu| pdu.len() >= 4
            && pdu[2] == GaiaFeature::AudioResource.request_byte()
            && pdu[3] == gaia_ops::F23_GET_BUILD_INFO),
        "Stock125 探测不应发送 F23 op 0x03"
    );

    // 2. 旧版 v2（USB p[14..16]==0 或 v2-lite 0x26 p1 超时；蓝牙模式下 BLE F23 op 0x03 NOT_SUPPORTED）
    //    必须平滑归一化为 Some(0) 且绝不失败。
    for track in [
        FirmwareTrack::V2Lite,
        FirmwareTrack::V2Full,
        FirmwareTrack::V2Debug,
    ] {
        let legacy_usb = InMemoryMockTransport::new(track).with_firmware_build_rev(0);
        let usb_out = probe_via_usb(&legacy_usb, timing).await.unwrap();
        assert_eq!(usb_out.capabilities.track, track);
        assert_eq!(usb_out.capabilities.firmware_build_rev, Some(0));

        let legacy_ble = InMemoryMockTransport::new(track).with_firmware_build_rev(0);
        legacy_ble.set_input_source_for_test(InputSource::Bluetooth);
        let ble_out = probe_via_ble(&legacy_ble, timing).await.unwrap();
        assert_eq!(ble_out.capabilities.track, track);
        assert_eq!(ble_out.capabilities.firmware_build_rev, Some(0));
        assert!(
            legacy_ble.gaia_tx_log().iter().any(|pdu| pdu.len() >= 4
                && pdu[2] == GaiaFeature::AudioResource.request_byte()
                && pdu[3] == gaia_ops::F23_GET_BUILD_INFO),
            "蓝牙模式下 {track:?} 探测必须发送 F23 op 0x03"
        );
    }

    // 3. 新版 v2-r2（USB HID 0x26 p1 与蓝牙模式 BLE GAIA F23 op 0x03）全三档精确解析为 Some(2)，
    //    且 V2Full/V2Debug USB 路径复用了已读的 0x26 p1 响应（0 额外 RTT）。
    for track in [
        FirmwareTrack::V2Lite,
        FirmwareTrack::V2Full,
        FirmwareTrack::V2Debug,
    ] {
        let r2_usb = InMemoryMockTransport::new(track).with_firmware_build_rev(2);
        let usb_out = probe_via_usb(&r2_usb, timing).await.unwrap();
        assert_eq!(usb_out.capabilities.track, track);
        assert_eq!(usb_out.capabilities.firmware_build_rev, Some(2));
        if matches!(track, FirmwareTrack::V2Full | FirmwareTrack::V2Debug) {
            let p1_reads = r2_usb
                .hid_tx_log()
                .iter()
                .filter(|frame| {
                    frame[2] == mm3a_protocol::HidCommand::StatusSnapshot.as_u8()
                        && frame[3] >= 1
                        && frame[4] == HID_SNAPSHOT_PAGE_VU
                })
                .count();
            assert_eq!(p1_reads, 1, "V2Full/V2Debug 不应重复读 HID 0x26 page=1");
        }

        let r2_ble = InMemoryMockTransport::new(track).with_firmware_build_rev(2);
        r2_ble.set_input_source_for_test(InputSource::Bluetooth);
        let ble_out = probe_via_ble(&r2_ble, timing).await.unwrap();
        assert_eq!(ble_out.capabilities.track, track);
        assert_eq!(ble_out.capabilities.firmware_build_rev, Some(2));
        assert!(BleTransport::is_connected(&r2_ble));
    }
}

#[tokio::test]
async fn probe_via_ble_skips_f23_build_info_in_non_bt_mode_and_keeps_ble_connected() {
    use mm3a_transport::InMemoryMockTransport;

    let timing = ControllerTiming::fast_for_tests();

    // 非蓝牙背景态（USB）下：全三档 v2 严禁发送 F23 op 0x03，返回 firmware_build_rev == None 且 BLE 保持在线。
    for track in [
        FirmwareTrack::V2Lite,
        FirmwareTrack::V2Full,
        FirmwareTrack::V2Debug,
    ] {
        let mock = InMemoryMockTransport::new(track).with_firmware_build_rev(2);
        mock.set_input_source_for_test(InputSource::Usb);
        let out = probe_via_ble(&mock, timing).await.unwrap();
        assert_eq!(out.capabilities.track, track);
        assert_eq!(out.capabilities.firmware_build_rev, None);
        assert!(BleTransport::is_connected(&mock));
        assert!(
            !mock.gaia_tx_log().iter().any(|pdu| pdu.len() >= 4
                && pdu[2] == GaiaFeature::AudioResource.request_byte()
                && pdu[3] == gaia_ops::F23_GET_BUILD_INFO),
            "非蓝牙背景态下 {track:?} 严禁发送 F23 op 0x03"
        );
    }

    // Guard v2 ATT 0x08 降级分支同样严禁发送 F23 op 0x03，且返回 firmware_build_rev == None。
    let guard_mock = GuardMockBleTransport::new(
        BLE_ATT_ERR_INSUFFICIENT_AUTH,
        Some(GuardMockBleTransport::build_compact_snapshot(
            V2_PROFILE_ID_FULL,
            true,
            true,
        )),
    );
    let guard_out = probe_via_ble(&guard_mock, timing).await.unwrap();
    assert_eq!(guard_out.capabilities.track, FirmwareTrack::V2Full);
    assert_eq!(guard_out.capabilities.firmware_build_rev, None);
    assert!(
        !guard_mock.tx_log().iter().any(|pdu| pdu.len() >= 4
            && pdu[2] == GaiaFeature::AudioResource.request_byte()
            && pdu[3] == gaia_ops::F23_GET_BUILD_INFO),
        "Guard v2 ATT 0x08 路径严禁发送 F23 op 0x03"
    );
}

struct DisconnectOnBuildInfoBleTransport {
    identity: BleDeviceIdentity,
    connected: std::sync::atomic::AtomicBool,
    fail_with_timeout_teardown: bool,
    rx_queue: Mutex<VecDeque<Vec<u8>>>,
}

impl DisconnectOnBuildInfoBleTransport {
    fn new(fail_with_timeout_teardown: bool) -> Self {
        Self {
            identity: BleDeviceIdentity {
                peripheral_id: Some("AA:BB:CC:DD:EE:73".to_owned()),
                service_uuids: vec![GAIA_SERVICE_UUID.to_owned(), OTA_SERVICE_UUID.to_owned()],
                advertised_name: Some("MOONDROP MM3A".to_owned()),
                reported_serial: None,
            },
            connected: std::sync::atomic::AtomicBool::new(true),
            fail_with_timeout_teardown,
            rx_queue: Mutex::new(VecDeque::new()),
        }
    }
}

impl BleTransport for DisconnectOnBuildInfoBleTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        let pdu_vec = pdu.to_vec();
        Box::pin(async move {
            if pdu_vec.len() >= 4
                && pdu_vec[2] == GaiaFeature::AudioResource.request_byte()
                && pdu_vec[3] == gaia_ops::F23_GET_BUILD_INFO
            {
                self.connected
                    .store(false, std::sync::atomic::Ordering::Release);
                return if self.fail_with_timeout_teardown {
                    Err(TransportError::Timeout { timeout_ms: 5_000 })
                } else {
                    Err(TransportError::Disconnected)
                };
            }
            let mut q = self
                .rx_queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if pdu_vec.len() >= 4 && pdu_vec[2] == GaiaFeature::Core.request_byte() {
                if pdu_vec[3] == gaia_ops::F0_GET_DEVICE_NAME {
                    q.push_back(
                        GaiaPdu::new(
                            GaiaFeature::Core.response_byte(),
                            gaia_ops::F0_GET_DEVICE_NAME,
                            b"MOONDROP MM3A".to_vec(),
                        )
                        .encode_ble()
                        .unwrap(),
                    );
                } else if pdu_vec[3] == gaia_ops::F0_GET_FIRMWARE_VERSION {
                    q.push_back(
                        GaiaPdu::new(
                            GaiaFeature::Core.response_byte(),
                            gaia_ops::F0_GET_FIRMWARE_VERSION,
                            b"1.2.5".to_vec(),
                        )
                        .encode_ble()
                        .unwrap(),
                    );
                }
            } else if pdu_vec.len() >= 4
                && pdu_vec[2] == GaiaFeature::UnifiedV2.request_byte()
                && pdu_vec[3] == gaia_ops::F31_GET_COMPACT_SNAPSHOT
            {
                let mut payload = vec![0u8; 16];
                payload[0] = V2_SNAPSHOT_PAGE0_MAGIC;
                payload[1] = V2_PROFILE_ID_FULL;
                payload[2] = InputSource::Bluetooth.as_u8();
                payload[4] = 50;
                payload[15] = COMPACT_CAP_PEQ_18BAND | COMPACT_CAP_FINE_VOL_100;
                q.push_back(
                    GaiaPdu::new(
                        GaiaFeature::UnifiedV2.response_byte(),
                        gaia_ops::F31_GET_COMPACT_SNAPSHOT,
                        payload,
                    )
                    .encode_ble()
                    .unwrap(),
                );
            }
            Ok(())
        })
    }

    fn read_gaia_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            Ok(self
                .rx_queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop_front())
        })
    }

    fn write_ota<'a>(&'a self, _data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async { Ok(()) })
    }

    fn read_ota_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async { Ok(None) })
    }

    fn identity(&self) -> Option<&BleDeviceIdentity> {
        Some(&self.identity)
    }

    fn negotiated_mtu(&self) -> usize {
        BLE_DEFAULT_MTU
    }

    fn is_connected(&self) -> bool {
        self.connected.load(std::sync::atomic::Ordering::Acquire)
    }

    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        self.connected
            .store(false, std::sync::atomic::Ordering::Release);
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn probe_ble_v2_build_rev_propagates_disconnect_and_dead_link_errors() {
    let timing = ControllerTiming::fast_for_tests();

    // 1. 直接返回 TransportError::Disconnected：必须向上透传 Err，绝不吞成 Ok(Some(0))。
    let disc = DisconnectOnBuildInfoBleTransport::new(false);
    let err = probe_ble_v2_build_rev(&disc, 50).await.unwrap_err();
    assert!(matches!(
        err,
        CoreError::Transport(TransportError::Disconnected)
    ));

    // 2. 经完整 probe_via_ble（蓝牙模式）：写 F23 op 0x03 触发超时拆链导致 !is_connected()，
    //    必须向调用方报错而非在已断链句柄上返回 Ok(V2Full, Some(0))。
    let timeout_teardown = DisconnectOnBuildInfoBleTransport::new(true);
    let err = probe_via_ble(&timeout_teardown, timing).await.unwrap_err();
    assert!(
        matches!(err, CoreError::Transport(_)),
        "写超时拆链必须向上透传传输错误，实际: {err:?}"
    );
    assert!(!timeout_teardown.is_connected());
}
