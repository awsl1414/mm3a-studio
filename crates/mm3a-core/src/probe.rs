//! 支持 USB+BLE、纯 USB 与纯 BLE（iOS / 无线模式）三拓扑的能力探测实现。

use std::time::Duration;

use mm3a_protocol::constants::{
    HID_CAP_PEQ_18BAND, HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU, PEQ_BAND_COUNT,
    PEQ_BAND_COUNT_MAX,
};
use mm3a_protocol::{DeviceCapabilities, FirmwareTrack, HidCommand, ProtocolError, gaia, hid};
use mm3a_transport::{BleTransport, HidTransport};

use crate::error::CoreError;
use crate::session::{
    ControllerTiming, DEFAULT_HID_READ_TIMEOUT_MS, ble_gaia_exchange_locked, hid_exchange_locked,
};

/// 真实 BLE 链路上对 GAIA 只读探针与必回包指令放宽的最小读超时（ms）。
///
/// 实机反汇编实证：切源黑洞叠加 `CoreBluetooth`/A2DP 并发时，响应延迟常跨越 500 ms；
/// 提升至 `1,000 ms` 防止单次抖动导致 `probe_via_ble` 误将 `V2Full` 静默降级为 `V2Lite`。
/// 离线单测使用 `ControllerTiming::fast_for_tests()`（50 ms < 250 ms）时原样保留以维持测试零延迟。
const BLE_MANDATORY_GAIA_READ_TIMEOUT_MS: u64 = 1_000;
/// `probe_via_ble` 中 `F31 op 0x07` 首次超时抖动时的短退避复探等待时长（ms）。
const BLE_F31_PROBE_RETRY_BACKOFF_MS: u64 = 250;

/// 能力探测结构化结果（同时保留探测过程中实测读取到的设备型号与固件版本）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProbeOutcome {
    pub capabilities: DeviceCapabilities,
    pub model_name: Option<String>,
    pub firmware_version: Option<String>,
}

/// 计算 BLE 必回包只读查询超时：生产时序（`>= 250 ms`）下至少保证 `1,000 ms`，单测快时序原样保留。
pub(crate) const fn ble_mandatory_read_timeout_ms(base_timeout_ms: u64) -> u64 {
    if base_timeout_ms >= DEFAULT_HID_READ_TIMEOUT_MS
        && base_timeout_ms < BLE_MANDATORY_GAIA_READ_TIMEOUT_MS
    {
        BLE_MANDATORY_GAIA_READ_TIMEOUT_MS
    } else {
        base_timeout_ms
    }
}

const fn ble_f31_probe_retry_delay_ms(timing: ControllerTiming) -> u64 {
    if timing.query_gap_ms == 0 {
        0
    } else {
        BLE_F31_PROBE_RETRY_BACKOFF_MS
    }
}

/// 通过 USB HID 探测 MM3A 固件轨道（`Stock125` / `V2Lite` / `V2Full` / `V2Debug`）。
///
/// 若遇到 `WebHID` 串包（`CoreError::HidCommandCollision`）或物理身份校验失败，立即透传报错，
/// 绝不以 `if let Ok` 静默吞错降级。
#[allow(clippy::too_many_lines)]
pub(crate) async fn probe_via_usb(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<ProbeOutcome, CoreError> {
    let fw_req = hid::encode_hid_read(HidCommand::FirmwareVersion, &[])?;
    let fw_version = match hid_exchange_locked(hid, &fw_req, timing.hid_read_timeout_ms).await? {
        Some(buf) => hid::decode_firmware_version_response(&buf)?,
        None => "unknown".to_owned(),
    };
    let probed_fw = (fw_version != "unknown").then(|| fw_version.clone());
    let model_name = hid.identity().and_then(|id| id.advertised_name.clone());
    tracing::debug!(fw_version = %fw_version, "开始 USB HID 固件轨道探测");

    if timing.query_gap_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
    }

    // 1. 优先探测 HID 0x26 原子快照（可精确区分 V2Lite / V2Full / V2Debug）。
    let snap_req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_STATUS)?;
    if let Some(snap_buf) = hid_exchange_locked(hid, &snap_req, timing.hid_read_timeout_ms).await? {
        match hid::decode_status_snapshot_response(&snap_buf, &fw_version) {
            Ok(snapshot) => {
                let mut capabilities = DeviceCapabilities::for_track(snapshot.track);
                if matches!(
                    snapshot.track,
                    FirmwareTrack::V2Full | FirmwareTrack::V2Debug
                ) {
                    if timing.query_gap_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
                    }
                    let vu_req = hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_VU)?;
                    let verified_18band = match hid_exchange_locked(
                        hid,
                        &vu_req,
                        timing.hid_read_timeout_ms,
                    )
                    .await?
                    {
                        Some(vu_buf) => match hid::decode_vu_telemetry_response(&vu_buf) {
                            Ok(vu) => {
                                #[allow(clippy::cast_possible_truncation)]
                                let max_expected = PEQ_BAND_COUNT_MAX as u8;
                                vu.max_peq_bands == Some(max_expected)
                                    && (vu.ext_cap_bits.unwrap_or(0) & HID_CAP_PEQ_18BAND) != 0
                            }
                            Err(ProtocolError::HidResponseMismatch {
                                expected_cmd,
                                actual_cmd,
                                ..
                            }) if expected_cmd == actual_cmd => false,
                            Err(err) => return Err(CoreError::Protocol(err)),
                        },
                        None => false,
                    };
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        capabilities.max_peq_bands = if verified_18band {
                            PEQ_BAND_COUNT_MAX as u8
                        } else {
                            PEQ_BAND_COUNT as u8
                        };
                    }
                }
                return Ok(ProbeOutcome {
                    capabilities,
                    model_name,
                    firmware_version: probed_fw,
                });
            }
            Err(ProtocolError::HidResponseMismatch {
                expected_cmd,
                actual_cmd,
                ..
            }) if expected_cmd == actual_cmd => {}
            Err(err) => return Err(CoreError::Protocol(err)),
        }
    }

    if timing.query_gap_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
    }

    // 2. 其次探测 HID 0x39 AUTO_SLEEP（兼容 Hub Gu() 的 v2-full 信号；无 0x26 page=1 核验时保守按 8 段）。
    let sleep_req = hid::encode_hid_read(HidCommand::AutoSleep, &[])?;
    if let Some(sleep_buf) =
        hid_exchange_locked(hid, &sleep_req, timing.hid_read_timeout_ms).await?
    {
        match hid::decode_auto_sleep_response(&sleep_buf) {
            Ok(_) => {
                let mut capabilities = DeviceCapabilities::for_track(FirmwareTrack::V2Full);
                #[allow(clippy::cast_possible_truncation)]
                {
                    capabilities.max_peq_bands = PEQ_BAND_COUNT as u8;
                }
                return Ok(ProbeOutcome {
                    capabilities,
                    model_name,
                    firmware_version: probed_fw,
                });
            }
            Err(ProtocolError::HidResponseMismatch {
                expected_cmd,
                actual_cmd,
                ..
            }) if expected_cmd == actual_cmd => {}
            Err(err) => return Err(CoreError::Protocol(err)),
        }
    }

    if timing.query_gap_ms > 0 {
        tokio::time::sleep(Duration::from_millis(timing.query_gap_ms)).await;
    }

    // 3. 最后探测 HID 0x30 LR_REVERSE 是否修复为 LEN==1（原厂 1.2.5 返回 LEN==0）。
    let lr_req = hid::encode_hid_read(HidCommand::LrReverse, &[])?;
    if let Some(lr_buf) = hid_exchange_locked(hid, &lr_req, timing.hid_read_timeout_ms).await? {
        match hid::decode_lr_reverse_v2_response(&lr_buf) {
            Ok(_) => {
                return Ok(ProbeOutcome {
                    capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Lite),
                    model_name,
                    firmware_version: probed_fw,
                });
            }
            Err(ProtocolError::HidResponseMismatch {
                expected_cmd,
                actual_cmd,
                expected_len: 1,
                actual_len: 0,
                ..
            }) if expected_cmd == actual_cmd => {}
            Err(err) => return Err(CoreError::Protocol(err)),
        }
    }

    Ok(ProbeOutcome {
        capabilities: DeviceCapabilities::for_track(FirmwareTrack::Stock125),
        model_name,
        firmware_version: probed_fw,
    })
}

struct BleF0CoreProbe {
    model_name: Option<String>,
    fw_version: String,
    guard_rejected_err: Option<CoreError>,
}

async fn probe_ble_f0_core(
    ble: &dyn BleTransport,
    mandatory_timeout_ms: u64,
) -> Result<BleF0CoreProbe, CoreError> {
    let mut model_name = ble.identity().and_then(|id| id.advertised_name.clone());
    let mut fw_version = "unknown".to_owned();
    let mut guard_rejected_err = None;

    let name_req = gaia::f0_get_device_name();
    match ble_gaia_exchange_locked(ble, &name_req, mandatory_timeout_ms).await {
        Ok(Some(name_rsp)) => {
            let decoded_name = gaia::decode_f0_device_name_response(&name_rsp)?;
            if decoded_name != "MOONDROP MM3A" {
                return Err(CoreError::Protocol(ProtocolError::InvalidParameter {
                    field: "gaia_f0_device_name",
                    reason: format!("期望 `MOONDROP MM3A`，实际为 `{decoded_name}`"),
                }));
            }
            model_name = Some(decoded_name);

            let ver_req = gaia::f0_get_firmware_version();
            match ble_gaia_exchange_locked(ble, &ver_req, mandatory_timeout_ms).await {
                Ok(Some(rsp)) => {
                    fw_version = gaia::decode_f0_firmware_version_response(&rsp)?;
                }
                Ok(None) => {}
                Err(err) if err.is_ble_guard_non_bt_rejected() => {
                    guard_rejected_err = Some(err);
                }
                Err(err) => return Err(err),
            }
        }
        Ok(None) => {
            return Err(CoreError::BleResponseTimeout {
                operation: "GAIA F0 CORE 设备型号查询",
                timeout_ms: mandatory_timeout_ms,
            });
        }
        Err(err) if err.is_ble_guard_non_bt_rejected() => {
            guard_rejected_err = Some(err);
        }
        Err(err) => return Err(err),
    }

    Ok(BleF0CoreProbe {
        model_name,
        fw_version,
        guard_rejected_err,
    })
}

async fn try_probe_f31_compact_snapshot(
    ble: &dyn BleTransport,
    timeout_ms: u64,
    fw_version: &str,
    model_name: Option<&str>,
    probed_fw: Option<&str>,
) -> Result<Option<ProbeOutcome>, CoreError> {
    let snap_req = gaia::f31_get_compact_snapshot();
    if let Some(snap_rsp) = ble_gaia_exchange_locked(ble, &snap_req, timeout_ms).await?
        && let Ok(snapshot) = gaia::decode_f31_compact_snapshot_response(&snap_rsp, fw_version)
    {
        let mut capabilities = DeviceCapabilities::for_track(snapshot.track);
        if let Some(max_bands) = snapshot.max_peq_bands {
            capabilities.max_peq_bands = max_bands;
        }
        return Ok(Some(ProbeOutcome {
            capabilities,
            model_name: model_name.map(str::to_owned),
            firmware_version: probed_fw.map(str::to_owned),
        }));
    }
    Ok(None)
}

async fn try_probe_f31_compact_snapshot_with_retry(
    ble: &dyn BleTransport,
    timeout_ms: u64,
    timing: ControllerTiming,
    fw_version: &str,
    model_name: Option<&str>,
    probed_fw: Option<&str>,
) -> Result<Option<ProbeOutcome>, CoreError> {
    if let Some(outcome) =
        try_probe_f31_compact_snapshot(ble, timeout_ms, fw_version, model_name, probed_fw).await?
    {
        return Ok(Some(outcome));
    }
    if !ble.is_connected() {
        return Err(CoreError::Transport(
            mm3a_transport::TransportError::Disconnected,
        ));
    }
    let backoff_ms = ble_f31_probe_retry_delay_ms(timing);
    tracing::debug!(
        backoff_ms,
        timeout_ms,
        "BLE F31 紧凑快照首次探测未命中，退避后重试一次"
    );
    if backoff_ms > 0 {
        tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
    }
    try_probe_f31_compact_snapshot(ble, timeout_ms, fw_version, model_name, probed_fw).await
}

/// 纯 BLE 通道能力探测（面向 iOS 及蓝牙无线模式）：
/// 依次校验 `F0 CORE`（型号必须为 `"MOONDROP MM3A"` 与版本）、探测 `F31`（`V2Full`/`V2Debug`）、
/// `F23`（`V2Lite`）与 `F30`（`Stock125`）。
///
/// 在 USB/AUX/光纤/同轴等非蓝牙输入源背景态下：
/// - 新版 `v2-lite`/`v2-full`/`v2-debug` 固件（W73+）白名单放行严格 4 字节只读 `F0 CORE`
///   （`op ∈ {0x01, 0x04, 0x05}`），`F0 CORE` 可直接返回型号与固件版本，随后继续探测 `F31`/`F23`；
/// - 尚未放行 `F0 CORE` 的旧版 `v2-full`/`v2-debug` 固件会对 `F0 CORE` 返回 Guard v2 ATT `0x08`
///   （`ble_guard_non_bt_rejected`），同时放行 `F31 op 0x01..0x0B`。此时自动回退至 `F31 op 0x07`
///   紧凑快照精准识别 `V2Full`/`V2Debug` 与 `max_peq_bands`；若 `F31 op 0x07` 同样不可用则严格
///   Fail-Closed 返回原始错误。
pub(crate) async fn probe_via_ble(
    ble: &dyn BleTransport,
    timing: ControllerTiming,
) -> Result<ProbeOutcome, CoreError> {
    let mandatory_timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    tracing::debug!(mandatory_timeout_ms, "开始 BLE GAIA 固件轨道探测");

    // 1. F0 CORE 型号与固件版本核验；若命中 Guard v2 非蓝牙背景态 ATT 0x08，则转入 F31 op 0x07 探测。
    let BleF0CoreProbe {
        model_name,
        fw_version,
        guard_rejected_err,
    } = probe_ble_f0_core(ble, mandatory_timeout_ms).await?;

    let probed_fw = (fw_version != "unknown").then(|| fw_version.clone());

    // 2. 探测 F31 op 0x07 紧凑快照（可精确区分 V2Full / V2Debug 与 bit4 18 段 PEQ 能力）；
    //    首次超时执行 1 次短退避复探，杜绝切源黑洞抖动将 V2Full 误降级为 V2Lite。
    if let Some(orig_guard_err) = guard_rejected_err {
        return match try_probe_f31_compact_snapshot_with_retry(
            ble,
            mandatory_timeout_ms,
            timing,
            &fw_version,
            model_name.as_deref(),
            probed_fw.as_deref(),
        )
        .await
        {
            Ok(Some(outcome)) => Ok(outcome),
            Ok(None) | Err(_) => Err(orig_guard_err),
        };
    }

    if let Some(outcome) = try_probe_f31_compact_snapshot_with_retry(
        ble,
        mandatory_timeout_ms,
        timing,
        &fw_version,
        model_name.as_deref(),
        probed_fw.as_deref(),
    )
    .await?
    {
        return Ok(outcome);
    }

    // 3. 备选探测 F31 op 0x01 自动休眠（无 op 0x07 能力位时保守按 8 段）。
    let sleep_req = gaia::f31_get_auto_sleep();
    if let Some(sleep_rsp) = ble_gaia_exchange_locked(ble, &sleep_req, mandatory_timeout_ms).await?
        && gaia::decode_f31_auto_sleep_response(&sleep_rsp).is_ok()
    {
        let mut capabilities = DeviceCapabilities::for_track(FirmwareTrack::V2Full);
        #[allow(clippy::cast_possible_truncation)]
        {
            capabilities.max_peq_bands = PEQ_BAND_COUNT as u8;
        }
        return Ok(ProbeOutcome {
            capabilities,
            model_name,
            firmware_version: probed_fw,
        });
    }

    // 4. 探测 F23 输入源直切（v2-lite 决定性特征）；原厂 1.2.5 对未知 F23 静默不回包。
    let src_req = gaia::f23_get_input_source();
    if let Some(src_rsp) = ble_gaia_exchange_locked(ble, &src_req, mandatory_timeout_ms).await? {
        match gaia::decode_f23_input_source_response(&src_rsp) {
            Ok(_) | Err(ProtocolError::GaiaOperationInProgress { .. }) => {
                return Ok(ProbeOutcome {
                    capabilities: DeviceCapabilities::for_track(FirmwareTrack::V2Lite),
                    model_name,
                    firmware_version: probed_fw,
                });
            }
            Err(_) => {}
        }
    }

    // 5. 验证原厂 F30 存在性，归类为 Stock125。
    let lr_req = gaia::f30_get_lr_reverse();
    let lr_rsp = ble_gaia_exchange_locked(ble, &lr_req, mandatory_timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F30 探测",
            timeout_ms: mandatory_timeout_ms,
        })?;
    let _ = gaia::decode_f30_lr_reverse_response(&lr_rsp)?;
    Ok(ProbeOutcome {
        capabilities: DeviceCapabilities::for_track(FirmwareTrack::Stock125),
        model_name,
        firmware_version: probed_fw,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use mm3a_protocol::constants::{
        BLE_ATT_ERR_INSUFFICIENT_AUTH, BLE_DEFAULT_MTU, COMPACT_CAP_PEQ_18BAND, GAIA_SERVICE_UUID,
        OTA_SERVICE_UUID, V2_PROFILE_ID_DEBUG, V2_PROFILE_ID_FULL, V2_SNAPSHOT_PAGE0_MAGIC,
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

        fn build_compact_snapshot(profile_id: u8, supports_18band: bool) -> Vec<u8> {
            let mut payload = vec![0u8; 16];
            payload[0] = V2_SNAPSHOT_PAGE0_MAGIC;
            payload[1] = profile_id;
            payload[2] = 1; // USB input source (MODE 19)
            payload[3] = 10; // master volume
            if supports_18band {
                payload[15] = COMPACT_CAP_PEQ_18BAND;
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

        // 1. USB 模式开启 usbKeepBle 触发 Guard v2 ATT 0x08，跳过 F0 CORE 精准识别 V2Full 18 段。
        let full_18 = GuardMockBleTransport::new(
            BLE_ATT_ERR_INSUFFICIENT_AUTH,
            Some(GuardMockBleTransport::build_compact_snapshot(
                V2_PROFILE_ID_FULL,
                true,
            )),
        );
        let outcome_full = probe_via_ble(&full_18, timing).await.unwrap();
        assert_eq!(outcome_full.capabilities.track, FirmwareTrack::V2Full);
        assert_eq!(outcome_full.capabilities.max_peq_bands, 18);
        assert_eq!(outcome_full.model_name.as_deref(), Some("MOONDROP MM3A"));
        assert_eq!(outcome_full.firmware_version, None);

        // 2. 同场景识别旧版 8 段 V2Full 与 V2Debug。
        let legacy_full = GuardMockBleTransport::new(
            BLE_ATT_ERR_INSUFFICIENT_AUTH,
            Some(GuardMockBleTransport::build_compact_snapshot(
                V2_PROFILE_ID_FULL,
                false,
            )),
        );
        let outcome_legacy = probe_via_ble(&legacy_full, timing).await.unwrap();
        assert_eq!(outcome_legacy.capabilities.track, FirmwareTrack::V2Full);
        assert_eq!(outcome_legacy.capabilities.max_peq_bands, 8);

        let debug = GuardMockBleTransport::new(
            BLE_ATT_ERR_INSUFFICIENT_AUTH,
            Some(GuardMockBleTransport::build_compact_snapshot(
                V2_PROFILE_ID_DEBUG,
                true,
            )),
        );
        let outcome_debug = probe_via_ble(&debug, timing).await.unwrap();
        assert_eq!(outcome_debug.capabilities.track, FirmwareTrack::V2Debug);
        assert_eq!(outcome_debug.capabilities.max_peq_bands, 18);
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
            assert_eq!(outcome.model_name.as_deref(), Some("MOONDROP MM3A"));
            assert_eq!(outcome.firmware_version.as_deref(), Some(expected_ver));
        }

        // 2. 新版 v2-lite 在 AUX 非蓝牙背景态放行 4 B 只读 F0 CORE + F23，精准识别 V2Lite 与版本号。
        let lite_mock = InMemoryMockTransport::new(FirmwareTrack::V2Lite);
        lite_mock.set_input_source_for_test(InputSource::Aux);
        let lite_outcome = probe_via_ble(&lite_mock, timing).await.unwrap();
        assert_eq!(lite_outcome.capabilities.track, FirmwareTrack::V2Lite);
        assert_eq!(lite_outcome.capabilities.max_peq_bands, 8);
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
                        service_uuids: vec![
                            GAIA_SERVICE_UUID.to_owned(),
                            OTA_SERVICE_UUID.to_owned(),
                        ],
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
            fn write_gaia<'a>(
                &'a self,
                pdu: &'a [u8],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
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

            fn write_ota<'a>(
                &'a self,
                _data: &'a [u8],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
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
}
