//! `mm3a-core` P0 跨功能黑盒集成回归测试（覆盖 W151-R08 + W153-T1）：
//! - 独立线协议字节校验（不调用生产 `mm3a_protocol::decode_*` 镜像断言）；
//! - P0-01 / X-06：OTA 实时硬件输入源 TOCTOU 硬拦截（覆盖 `V2Full` / `V2Lite` 全非蓝牙源）；
//! - P0-02 / X-07 / X-10 / CRIT-03：严格逐块 offset/长度/载荷重组校验、第 800 块断连恢复、
//!   `HoldingPostCommit` 取消防冻结与保守能力/句柄清理；
//! - P0-05 / X-01 / HIGH-05 / HIGH-15..17 / MED-14..20 / LOW-01..03 端到端跨功能交杂验证。

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mm3a_core::error::TransportChannel;
use mm3a_core::{
    AutomationContext, AutomationEngine, ControllerTiming, CoreError, DeviceDiscoverySource,
    DiscoveredDeviceInfo, DiscoveredTransports, DiscoveryTransportKind, Mm3aController, OtaConfig,
    OtaError, OtaPreFlightContext, OtaProgress, OtaState, PreGainWritePurpose,
    ReconnectCoordinator, ReconnectPolicy, SceneRule, run_ble_ota,
};
use mm3a_fot::{FOT_BLOCKS, build_default_synthetic_fot};
use mm3a_protocol::constants::{
    BLE_ATT_ERR_INSUFFICIENT_AUTH, GAIA_SERVICE_UUID, HID_REPORT_LEN, OTA_SERVICE_UUID,
};
use mm3a_protocol::{
    DebugCommand, FilterType, FirmwareTrack, InputSource, LedConfig, PeqBand, PersistenceMode,
    V2_FLAG_AUTO_SLEEP, VolumeCommand,
};
use mm3a_transport::{
    BleDeviceIdentity, BleTransport, BoxFuture, HidTransport, InMemoryMockTransport,
    PhysicalDeviceIdentity, TransportError,
};
use tokio::sync::watch;

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_receipt_path(tag: &str) -> PathBuf {
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "mm3a-core-bb-{}-{tag}-{seq}.json",
        std::process::id()
    ))
}

fn bt_ctx(receipt_path: PathBuf) -> OtaPreFlightContext {
    OtaPreFlightContext {
        current_source: InputSource::Bluetooth,
        usb_cable_disconnected: true,
        ac_power_stable: true,
        receipt_path: Some(receipt_path),
    }
}

fn test_ble_identity() -> BleDeviceIdentity {
    BleDeviceIdentity {
        peripheral_id: Some("mm3a-strict-ble-01".to_owned()),
        advertised_name: Some("MOONDROP MM3A".to_owned()),
        service_uuids: vec![GAIA_SERVICE_UUID.to_owned(), OTA_SERVICE_UUID.to_owned()],
        reported_serial: None,
    }
}

struct StrictWireOtaBleTransport {
    identity: BleDeviceIdentity,
    peer_ota_limit: u16,
    disconnect_at_block: Option<usize>,
    connected: AtomicBool,
    disconnect_calls: AtomicUsize,
    gaia_rx: Mutex<VecDeque<Vec<u8>>>,
    ota_rx: Mutex<VecDeque<Vec<u8>>>,
    reassembled_fot: Mutex<Vec<u8>>,
    state: Mutex<StrictOtaWireState>,
}

struct StrictOtaWireState {
    authed: bool,
    started: bool,
    expected_seq: u8,
    current_block: usize,
    bytes_in_block: usize,
    commit_sent_at: Option<tokio::time::Instant>,
    disconnected_at: Option<tokio::time::Instant>,
    wire_violations: Vec<String>,
}

impl StrictWireOtaBleTransport {
    fn new(disconnect_at_block: Option<usize>) -> Self {
        Self {
            identity: test_ble_identity(),
            peer_ota_limit: 244,
            disconnect_at_block,
            connected: AtomicBool::new(true),
            disconnect_calls: AtomicUsize::new(0),
            gaia_rx: Mutex::new(VecDeque::new()),
            ota_rx: Mutex::new(VecDeque::new()),
            reassembled_fot: Mutex::new(Vec::with_capacity(FOT_BLOCKS * 512)),
            state: Mutex::new(StrictOtaWireState {
                authed: false,
                started: false,
                expected_seq: 2,
                current_block: 0,
                bytes_in_block: 0,
                commit_sent_at: None,
                disconnected_at: None,
                wire_violations: Vec::new(),
            }),
        }
    }

    fn post_commit_hold(&self) -> Option<Duration> {
        let st = self.state.lock().unwrap();
        match (st.commit_sent_at, st.disconnected_at) {
            (Some(c), Some(d)) => Some(d.saturating_duration_since(c)),
            _ => None,
        }
    }

    fn wire_violations(&self) -> Vec<String> {
        self.state.lock().unwrap().wire_violations.clone()
    }

    fn reassembled_bytes(&self) -> Vec<u8> {
        self.reassembled_fot.lock().unwrap().clone()
    }

    fn handle_data_fragment(&self, st: &mut StrictOtaWireState, chunk: &[u8]) {
        let is_first = chunk.first() == Some(&0xA0);
        let is_cont = chunk.first() == Some(&0x20);
        if !is_first && !is_cont {
            st.wire_violations
                .push(format!("unexpected ota opcode {:02x?}", chunk.first()));
            return;
        }
        if chunk.get(1).copied() != Some(st.expected_seq) {
            let msg = format!(
                "block {} seq mismatch: expected 0x{:02X}, got {:02x?}",
                st.current_block,
                st.expected_seq,
                chunk.get(1)
            );
            st.wire_violations.push(msg);
        }
        st.expected_seq = st.expected_seq.wrapping_add(1);

        let payload = if is_first {
            if chunk.len() < 10 {
                st.wire_violations.push("first fragment < 10 B".to_owned());
                return;
            }
            let offset = u32::from_le_bytes([chunk[2], chunk[3], chunk[4], chunk[5]]);
            let blk_sz = u32::from_le_bytes([chunk[6], chunk[7], chunk[8], chunk[9]]);
            let expected_offset = u32::try_from(st.current_block * 512).unwrap_or(u32::MAX);
            if offset != expected_offset {
                let msg = format!(
                    "block {} offset mismatch: expected {expected_offset}, got {offset}",
                    st.current_block
                );
                st.wire_violations.push(msg);
            }
            if blk_sz != 512 {
                let msg = format!(
                    "block {} block_size mismatch: got {blk_sz}",
                    st.current_block
                );
                st.wire_violations.push(msg);
            }
            &chunk[10..]
        } else {
            &chunk[2..]
        };

        self.reassembled_fot
            .lock()
            .unwrap()
            .extend_from_slice(payload);
        st.bytes_in_block += payload.len();
        if st.bytes_in_block > 512 {
            let msg = format!(
                "block {} overflowed 512 B: {}",
                st.current_block, st.bytes_in_block
            );
            st.wire_violations.push(msg);
        }
        if st.bytes_in_block == 512 {
            #[allow(clippy::cast_possible_truncation)]
            let blk_seq = ((st.current_block + 2) & 0xFF) as u8;
            st.current_block += 1;
            st.bytes_in_block = 0;
            let status = if st.current_block == FOT_BLOCKS {
                st.commit_sent_at = Some(tokio::time::Instant::now());
                0xFF
            } else {
                0x00
            };
            self.ota_rx
                .lock()
                .unwrap()
                .push_back(vec![0x90, blk_seq, status]);
        }
    }
}

impl BleTransport for StrictWireOtaBleTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        let pdu = pdu.to_vec();
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            let mut rx = self.gaia_rx.lock().unwrap();
            match pdu.as_slice() {
                [0x00, 0x1D, 0x00, 0x04] => {
                    let mut rsp = vec![0x00, 0x1D, 0x01, 0x04];
                    rsp.extend_from_slice(b"MOONDROP MM3A");
                    rx.push_back(rsp);
                }
                [0x00, 0x1D, 0x00, 0x05] => {
                    let mut rsp = vec![0x00, 0x1D, 0x01, 0x05];
                    rsp.extend_from_slice(b"1.2.5-v2-full");
                    rx.push_back(rsp);
                }
                [0x00, 0x1D, 0x2E, 0x01] => {
                    rx.push_back(vec![0x00, 0x1D, 0x2F, 0x01, 0x00]);
                }
                [0x00, 0x1D, 0x0A, 0x05] => {
                    let mut rsp = vec![0x00, 0x1D, 0x0B, 0x05, 0x00, 0x07, 0x00, 0x00];
                    for _ in 0..8 {
                        rsp.extend_from_slice(&1000_u16.to_be_bytes());
                        rsp.extend_from_slice(&3072_u16.to_be_bytes());
                        rsp.push(0x00);
                        rsp.extend_from_slice(&0_i16.to_be_bytes());
                    }
                    rx.push_back(rsp);
                }
                [0x00, 0x1D, 0x0A, 0x03, _preset] => {
                    rx.push_back(vec![0x00, 0x1D, 0x0B, 0x03, 0x01]);
                }
                _ => {}
            }
            Ok(())
        })
    }

    fn read_gaia_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            Ok(self.gaia_rx.lock().unwrap().pop_front())
        })
    }

    fn write_ota<'a>(&'a self, chunk: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        let chunk = chunk.to_vec();
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            let mut st = self.state.lock().unwrap();
            if chunk.len() > usize::from(self.peer_ota_limit) {
                st.wire_violations.push(format!(
                    "chunk len {} exceeded peer_ota_limit {}",
                    chunk.len(),
                    self.peer_ota_limit
                ));
            }
            if !st.authed {
                if chunk.as_slice() == [0xCC, 0xAA, 0x55, 0xEE, 0x12, 0x19, 0xE4] {
                    st.authed = true;
                } else {
                    st.wire_violations
                        .push(format!("bad auth packet: {chunk:02x?}"));
                }
                return Ok(());
            }
            if chunk.as_slice() == [0x91, 0x00, 0x01] {
                self.ota_rx
                    .lock()
                    .unwrap()
                    .push_back(vec![0x91, 0x00, 0x01, 0x40, 0x00]);
                return Ok(());
            }
            if !st.started && chunk.len() == 9 && chunk[0..5] == [0x91, 0x01, 0x02, 0x40, 0x00] {
                st.started = true;
                let mut rsp = vec![0x91, 0x01, 0x02];
                rsp.extend_from_slice(&0_u32.to_le_bytes());
                rsp.extend_from_slice(&512_u32.to_le_bytes());
                rsp.extend_from_slice(&self.peer_ota_limit.to_le_bytes());
                rsp.push(0x01);
                self.ota_rx.lock().unwrap().push_back(rsp);
                return Ok(());
            }
            if self
                .disconnect_at_block
                .is_some_and(|cut| st.current_block == cut)
            {
                self.connected.store(false, Ordering::Release);
                return Err(TransportError::Disconnected);
            }
            self.handle_data_fragment(&mut st, &chunk);
            Ok(())
        })
    }

    fn read_ota_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            if !self.connected.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            Ok(self.ota_rx.lock().unwrap().pop_front())
        })
    }

    fn negotiated_mtu(&self) -> usize {
        247
    }

    fn identity(&self) -> Option<&BleDeviceIdentity> {
        Some(&self.identity)
    }

    fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        Box::pin(async move {
            self.disconnect_calls.fetch_add(1, Ordering::AcqRel);
            if self.connected.swap(false, Ordering::AcqRel) {
                self.state.lock().unwrap().disconnected_at = Some(tokio::time::Instant::now());
            }
            Ok(())
        })
    }
}

struct OtaWriteCountingBle {
    inner: InMemoryMockTransport,
    ota_bytes_sent: AtomicUsize,
}

impl BleTransport for OtaWriteCountingBle {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        self.inner.write_gaia(pdu)
    }
    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.inner.read_gaia_notification(timeout_ms)
    }
    fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        self.ota_bytes_sent.fetch_add(data.len(), Ordering::AcqRel);
        self.inner.write_ota(data)
    }
    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.inner.read_ota_notification(timeout_ms)
    }
    fn identity(&self) -> Option<&BleDeviceIdentity> {
        BleTransport::identity(&self.inner)
    }
    fn negotiated_mtu(&self) -> usize {
        self.inner.negotiated_mtu()
    }
    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }
    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        self.inner.disconnect()
    }
}

struct DisconnectingHid {
    id: PhysicalDeviceIdentity,
}

impl HidTransport for DisconnectingHid {
    fn write_report<'a>(
        &'a self,
        _frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async { Err(TransportError::Disconnected) })
    }
    fn read_report(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
        Box::pin(async { Err(TransportError::Disconnected) })
    }
    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        Some(&self.id)
    }
}

struct GuardRejectsF14Ble(InMemoryMockTransport);

impl BleTransport for GuardRejectsF14Ble {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        if pdu.len() >= 4 && pdu[2] == 0x1C && pdu[3] == 0x02 {
            return Box::pin(async {
                Err(TransportError::BleAttRejected {
                    att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                    operation: "GAIA F14 SET",
                    hint: "non-BT guard v2",
                })
            });
        }
        self.0.write_gaia(pdu)
    }
    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.0.read_gaia_notification(timeout_ms)
    }
    fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        self.0.write_ota(data)
    }
    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.0.read_ota_notification(timeout_ms)
    }
    fn identity(&self) -> Option<&BleDeviceIdentity> {
        BleTransport::identity(&self.0)
    }
    fn negotiated_mtu(&self) -> usize {
        self.0.negotiated_mtu()
    }
    fn is_connected(&self) -> bool {
        self.0.is_connected()
    }
    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        self.0.disconnect()
    }
}

struct TimeoutPreGainReadHid(InMemoryMockTransport);

impl HidTransport for TimeoutPreGainReadHid {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>> {
        if frame[1] == 0x80 && frame[2] == 0x23 {
            return Box::pin(async { Ok(()) });
        }
        self.0.write_report(frame)
    }
    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
        self.0.read_report(timeout_ms)
    }
    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        HidTransport::identity(&self.0)
    }
}

struct FailBand10Ble {
    inner: InMemoryMockTransport,
    f5_writes: AtomicUsize,
}

impl BleTransport for FailBand10Ble {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        if pdu.len() >= 4 && pdu[2] == 0x0A && pdu[3] == 0x06 {
            let n = self.f5_writes.fetch_add(1, Ordering::AcqRel);
            if n == 10 {
                return Box::pin(async {
                    Err(TransportError::Io {
                        message: "transient gatt write error on band 10".to_owned(),
                    })
                });
            }
        }
        self.inner.write_gaia(pdu)
    }
    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.inner.read_gaia_notification(timeout_ms)
    }
    fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        self.inner.write_ota(data)
    }
    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.inner.read_ota_notification(timeout_ms)
    }
    fn identity(&self) -> Option<&BleDeviceIdentity> {
        BleTransport::identity(&self.inner)
    }
    fn negotiated_mtu(&self) -> usize {
        self.inner.negotiated_mtu()
    }
    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }
    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        self.inner.disconnect()
    }
}

struct AllTimeoutHid(PhysicalDeviceIdentity);

impl HidTransport for AllTimeoutHid {
    fn write_report<'a>(
        &'a self,
        _frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async { Ok(()) })
    }
    fn read_report(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
        Box::pin(async { Ok(None) })
    }
    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        Some(&self.0)
    }
}

struct FailingDiscovery(PhysicalDeviceIdentity);

impl DeviceDiscoverySource for FailingDiscovery {
    fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
        let id = self.0.clone();
        Box::pin(async move {
            Ok(vec![DiscoveredTransports {
                info: DiscoveredDeviceInfo {
                    unit_key: "usb-path:/mock/dead".to_owned(),
                    transport_kind: DiscoveryTransportKind::UsbHid,
                    advertised_name: Some("MOONDROP MM3A".to_owned()),
                    hid_available: true,
                    ble_available: false,
                },
                hid: Some(Arc::new(AllTimeoutHid(id))),
                ble: None,
            }])
        })
    }
}

struct IgnoredMultipointBle(InMemoryMockTransport);

impl BleTransport for IgnoredMultipointBle {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        if pdu.len() >= 5 && pdu[2] == 0x3E && pdu[3] == 0x0E {
            let mut inner_pdu = pdu.to_vec();
            inner_pdu[4] = 0;
            return Box::pin(async move { self.0.write_gaia(&inner_pdu).await });
        }
        self.0.write_gaia(pdu)
    }
    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.0.read_gaia_notification(timeout_ms)
    }
    fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        self.0.write_ota(data)
    }
    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        self.0.read_ota_notification(timeout_ms)
    }
    fn identity(&self) -> Option<&BleDeviceIdentity> {
        BleTransport::identity(&self.0)
    }
    fn negotiated_mtu(&self) -> usize {
        self.0.negotiated_mtu()
    }
    fn is_connected(&self) -> bool {
        self.0.is_connected()
    }
    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        self.0.disconnect()
    }
}

/// P0-01 / X-06 / FG-01：真实硬件处于非蓝牙输入源时，即使调用方谎报 `Bluetooth` 也必须零字节拦截。
#[tokio::test(start_paused = true)]
async fn p0_01_ota_live_source_toctou_blocks_all_non_bt_modes_on_v2full_and_v2lite() {
    let fot = build_default_synthetic_fot();
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    for track in [FirmwareTrack::V2Full, FirmwareTrack::V2Lite] {
        for live_source in [
            InputSource::Usb,
            InputSource::Aux,
            InputSource::Optical,
            InputSource::Coax,
        ] {
            let mock = Arc::new(OtaWriteCountingBle {
                inner: InMemoryMockTransport::new(track),
                ota_bytes_sent: AtomicUsize::new(0),
            });
            mock.write_gaia(&[0x00, 0x1D, 0x2E, 0x02, live_source.as_u8()])
                .await
                .unwrap();
            let _ = mock.drain_stale_gaia_notifications(8).await.unwrap();

            let receipt = unique_receipt_path(&format!("toctou-{track:?}-{live_source:?}"));
            let err = run_ble_ota(mock.clone(), &fot, bt_ctx(receipt.clone()), &cfg)
                .await
                .expect_err("真实硬件处于非蓝牙源时必须拦截谎报 Bluetooth 的 OTA");
            assert!(
                matches!(err, OtaError::NotInBluetoothMode { actual } if actual == live_source)
            );
            assert_eq!(mock.ota_bytes_sent.load(Ordering::Acquire), 0);
            assert!(!receipt.exists());
        }
    }
}

/// P0-02 / X-07 / X-10：第 800 块断连恢复与 857,088 B 完整线协议位级验真。
#[tokio::test(start_paused = true)]
async fn p0_02_ota_midstream_block_800_disconnect_recovers_with_bit_exact_reassembly() {
    let fot = build_default_synthetic_fot();
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    let ble_cut = Arc::new(StrictWireOtaBleTransport::new(Some(800)));
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        Some(ble_cut.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let r1 = unique_receipt_path("cut-800");
    let err = ctrl
        .flash_fot_ble(&fot, bt_ctx(r1.clone()), &cfg, None)
        .await
        .expect_err("第 800 块断连必须返回错误");
    assert!(matches!(
        err,
        CoreError::Ota(OtaError::Transport(TransportError::Disconnected))
    ));
    assert_eq!(ctrl.transport_status().await, (false, false));
    assert_eq!(ctrl.track(), FirmwareTrack::Stock125);
    assert!(ctrl.needs_capability_probe());
    assert_eq!(ble_cut.wire_violations(), Vec::<String>::new());
    assert!(
        std::fs::read_to_string(&r1)
            .unwrap()
            .contains("\"transfer_pending\"")
    );
    let _ = std::fs::remove_file(&r1);

    let ble_ok = Arc::new(StrictWireOtaBleTransport::new(None));
    ctrl.attach_ble(ble_ok.clone()).await;
    let r2 = unique_receipt_path("round2-ok");
    let (tx2, rx2) = watch::channel(OtaProgress::default());
    let rep = ctrl
        .flash_fot_ble(&fot, bt_ctx(r2.clone()), &cfg, Some(tx2))
        .await
        .expect("第二轮重刷应 100% 成功");
    assert_eq!(rep.blocks_written, 1_674);
    assert_eq!(rep.final_ack_hex, "908bff");
    assert_eq!(ble_ok.wire_violations(), Vec::<String>::new());
    assert_eq!(ble_ok.reassembled_bytes(), fot);
    assert!(ble_ok.post_commit_hold().unwrap() >= Duration::from_millis(5_000));
    assert!(matches!(
        rx2.borrow().state,
        OtaState::Completed {
            blocks_written: 1_674
        }
    ));
    assert!(
        std::fs::read_to_string(&r2)
            .unwrap()
            .contains("\"commit_confirmed\"")
    );
    let _ = std::fs::remove_file(&r2);
}

/// CRIT-03：`HoldingPostCommit` 期间取消 `flash_fot_ble` 必须立即重置保守能力与 `st.ble`，
/// 同时不可取消保连守卫走满 >= 5 s、断连并发布 `Completed` 终态。
#[tokio::test(start_paused = true)]
async fn crit_03_cancel_flash_fot_ble_during_post_commit_resets_caps_and_emits_completed() {
    let fot = build_default_synthetic_fot();
    let cfg = OtaConfig {
        packet_pacing_ms: 0,
        ..OtaConfig::default()
    };

    let ble_cancel = Arc::new(StrictWireOtaBleTransport::new(None));
    let v2_hid = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(v2_hid),
        Some(ble_cancel.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );
    ctrl.detach_hid().await;

    let receipt = unique_receipt_path("crit03-cancel");
    let (tx, mut rx) = watch::channel(OtaProgress::default());
    let c_task = Arc::clone(&ctrl);
    let r_task = receipt.clone();
    let handle = tokio::spawn(async move {
        c_task
            .flash_fot_ble(&fot, bt_ctx(r_task), &cfg, Some(tx))
            .await
    });

    loop {
        rx.changed().await.unwrap();
        if matches!(rx.borrow().state, OtaState::HoldingPostCommit { .. }) {
            handle.abort();
            break;
        }
    }
    let _ = handle.await;

    assert_eq!(ctrl.track(), FirmwareTrack::Stock125);
    assert!(ctrl.needs_capability_probe());
    assert_eq!(ctrl.transport_status().await, (false, false));

    tokio::time::advance(Duration::from_millis(4_500)).await;
    tokio::task::yield_now().await;
    assert!(ble_cancel.is_connected());

    tokio::time::advance(Duration::from_millis(1_000)).await;
    tokio::task::yield_now().await;
    assert!(!ble_cancel.is_connected());
    assert!(ble_cancel.post_commit_hold().unwrap() >= Duration::from_millis(5_000));
    assert!(matches!(
        rx.borrow().state,
        OtaState::Completed {
            blocks_written: 1_674
        }
    ));
    let _ = std::fs::remove_file(&receipt);
}

/// P0-05 / X-01：双链 0..100 音量 + `bt_game_mode` + `multipoint` + `usb_keepalive` + 快速切源 + 冷启对账。
#[tokio::test]
async fn p0_05_dual_link_rapid_switch_0_100_volume_bt_game_multipoint_and_cold_reboot() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    let caps = ctrl.probe_capabilities().await.unwrap();
    assert_eq!(caps.master_vol_max, 100);

    let (v, muted) = ctrl
        .apply_volume_command(VolumeCommand::Absolute {
            level: 73,
            mute: mm3a_protocol::MuteAction::Unmute,
            persistence: PersistenceMode::Temporary,
        })
        .await
        .unwrap();
    assert_eq!((v, muted), (73, false));
    assert!(
        mock.hid_tx_log()
            .iter()
            .any(|f| f[0] == 0x4B && f[1] == 0x01 && f[2] == 0x24 && f[4] == 73)
    );

    let boot = ctrl
        .set_boot_config_with_persistence(
            Some(InputSource::Usb),
            mm3a_protocol::V2_FLAG_USB_KEEPALIVE,
            mm3a_protocol::V2_FLAG_USB_KEEPALIVE,
            PersistenceMode::Temporary,
        )
        .await
        .unwrap();
    assert!(boot.usb_keepalive_enabled());

    let (game_on, _lat) = ctrl
        .set_bt_game_mode_with_persistence(true, PersistenceMode::Temporary)
        .await
        .unwrap();
    assert!(game_on);

    let (mp_on, ldac_forced_off) = ctrl
        .set_multipoint_labs_with_persistence(true, true, true, PersistenceMode::Persistent)
        .await
        .unwrap();
    assert!(mp_on && ldac_forced_off);

    ctrl.set_input_source(InputSource::Bluetooth).await.unwrap();
    assert_eq!(ctrl.transport_status().await, (false, true));
    ctrl.set_input_source(InputSource::Aux).await.unwrap();
    ctrl.set_input_source(InputSource::Optical).await.unwrap();
    ctrl.set_input_source(InputSource::Usb).await.unwrap();

    mock.simulate_reboot();
    let snap = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
    assert!(!snap.usb_keepalive_enabled);
    assert!(
        ctrl.set_ldac(true)
            .await
            .unwrap_err()
            .is_multipoint_ldac_conflict()
    );
}

/// HIGH-05 + HIGH-15 + HIGH-17 + MED-14 + MED-17：跨通道驱逐、快照超时禁伪造、提示音校验与缓存一致性。
#[tokio::test]
async fn high_05_15_17_med_14_17_channel_eviction_snapshot_prompt_and_cache_coherency() {
    let healthy_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let dead_hid = Arc::new(DisconnectingHid {
        id: HidTransport::identity(healthy_ble.as_ref())
            .unwrap()
            .clone(),
    });
    let dual_ctrl = Mm3aController::with_timing(
        Some(dead_hid),
        Some(healthy_ble.clone()),
        ControllerTiming::fast_for_tests(),
    );
    // USB-only 命令遇断连 HID 返回 Hid 通道错误且不连杀健康 BLE（双链快照容灾由 dual_link_failover.rs 专项验证）。
    let err_hid = dual_ctrl.set_off_timer(true, 10).await.unwrap_err();
    assert_eq!(err_hid.transport_channel(), Some(TransportChannel::Hid));
    assert!(dual_ctrl.transport_status().await.1 && healthy_ble.is_connected());

    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let stock_ctrl = Mm3aController::with_timing(
        Some(stock_mock.clone()),
        Some(stock_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    stock_ctrl.probe_capabilities().await.unwrap();
    assert!(
        stock_ctrl
            .set_master_volume(50, None)
            .await
            .unwrap_err()
            .is_flash_protection_blocked()
    );

    stock_ctrl
        .set_pre_gain_db(-6.0, PreGainWritePurpose::PeqHeadroom)
        .await
        .unwrap();
    let dual_stock_snap = stock_ctrl.read_device_snapshot("1.2.5").await.unwrap();
    assert!((dual_stock_snap.pre_gain_db - (-6.0)).abs() < 0.1);

    stock_ctrl.detach_hid().await;
    stock_mock.set_ble_gaia_timeout(true);
    assert!(matches!(
        stock_ctrl.read_device_snapshot("1.2.5").await.unwrap_err(),
        CoreError::BleResponseTimeout { .. }
    ));

    let v2_prompt_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let v2_prompt_ctrl = Mm3aController::with_timing(
        Some(v2_prompt_mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    v2_prompt_ctrl.probe_capabilities().await.unwrap();
    let nvram_before = v2_prompt_mock.nvram_write_count();
    assert!(
        v2_prompt_ctrl
            .set_prompt_tone_with_persistence(true, 101, PersistenceMode::Persistent)
            .await
            .unwrap_err()
            .is_invalid_input()
    );
    assert_eq!(v2_prompt_mock.nvram_write_count(), nvram_before);

    let guard_f14_ctrl = Mm3aController::with_timing(
        None,
        Some(Arc::new(GuardRejectsF14Ble(InMemoryMockTransport::new(
            FirmwareTrack::V2Full,
        )))),
        ControllerTiming::fast_for_tests(),
    );
    guard_f14_ctrl.probe_capabilities().await.unwrap();
    guard_f14_ctrl
        .set_prompt_tone_with_persistence(true, 0, PersistenceMode::Persistent)
        .await
        .unwrap();

    let med14_ctrl = Mm3aController::with_timing(
        None,
        Some(Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full))),
        ControllerTiming::fast_for_tests(),
    );
    med14_ctrl.probe_capabilities().await.unwrap();
    med14_ctrl.set_auto_sleep(true).await.unwrap();
    assert!(
        med14_ctrl
            .read_device_snapshot("1.2.5-v2-full")
            .await
            .unwrap()
            .sleep
            .auto_sleep_enabled
    );
    med14_ctrl
        .set_boot_config(None, V2_FLAG_AUTO_SLEEP, 0)
        .await
        .unwrap();
    assert!(
        !med14_ctrl
            .read_device_snapshot("1.2.5-v2-full")
            .await
            .unwrap()
            .sleep
            .auto_sleep_enabled
    );
}

/// HIGH-16 + MED-18：PEQ 预闪避超时中止与纯 BLE 18 段中途失败恢复。
#[tokio::test]
async fn high_16_med_18_peq_pre_duck_timeout_and_ble_post_band7_recovery() {
    let tmo_pg_hid = Arc::new(TimeoutPreGainReadHid(InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    )));
    let tmo_pg_ctrl = Mm3aController::with_timing(
        Some(tmo_pg_hid.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    );
    tmo_pg_ctrl.probe_capabilities().await.unwrap();
    let err = tmo_pg_ctrl
        .apply_peq_bands(&[PeqBand::flat(0, 1_000)], 48_000.0, false)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        CoreError::Transport(TransportError::Timeout { .. })
    ));
    assert!(
        !tmo_pg_hid
            .0
            .hid_tx_log()
            .iter()
            .any(|f| f[1] == 0x01 && f[2] == 0x23 && f[4] == 0x00 && f[5] == 0x80)
    );

    let fail10_ble = Arc::new(FailBand10Ble {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        f5_writes: AtomicUsize::new(0),
    });
    let fail10_ctrl = Mm3aController::with_timing(
        None,
        Some(fail10_ble.clone()),
        ControllerTiming::fast_for_tests(),
    );
    fail10_ctrl.probe_capabilities().await.unwrap();
    let bands18: Vec<PeqBand> = (0..18_u8)
        .map(|i| PeqBand {
            index: i,
            freq_hz: 100 + u16::from(i) * 300,
            q: 1.0,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        })
        .collect();
    assert!(
        fail10_ctrl
            .apply_peq_bands(&bands18, 48_000.0, false)
            .await
            .unwrap_err()
            .is_ble_transport_error()
    );
    assert!(fail10_ble.inner.current_pre_gain_60th() >= -60);
}

/// MED-15 + MED-19：全方法 BLE 断连驱逐与锁外 `disconnect()`、一拖二写后读回校验与探测断连透传。
#[tokio::test]
async fn med_15_19_ble_eviction_and_multipoint_readback_and_resolver_disconnect() {
    let disc_ble = Arc::new(StrictWireOtaBleTransport::new(None));
    let med15_ctrl = Mm3aController::with_timing(
        None,
        Some(disc_ble.clone()),
        ControllerTiming::fast_for_tests(),
    );
    med15_ctrl
        .attach_hid(Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full)))
        .await;
    med15_ctrl.probe_capabilities().await.unwrap();
    med15_ctrl.detach_hid().await;
    disc_ble.connected.store(false, Ordering::Release);
    assert!(matches!(
        med15_ctrl
            .set_led_config(&LedConfig::default())
            .await
            .unwrap_err(),
        CoreError::Transport(TransportError::Disconnected)
    ));
    assert_eq!(med15_ctrl.transport_status().await, (false, false));
    assert!(disc_ble.disconnect_calls.load(Ordering::Acquire) >= 1);

    let ign_mp_ble = Arc::new(IgnoredMultipointBle(InMemoryMockTransport::new(
        FirmwareTrack::V2Full,
    )));
    ign_mp_ble
        .write_gaia(&[0x00, 0x1D, 0x2E, 0x02, 0x00])
        .await
        .unwrap();
    let _ = ign_mp_ble.drain_stale_gaia_notifications(8).await.unwrap();
    let ign_mp_ctrl = Mm3aController::with_timing(
        None,
        Some(ign_mp_ble.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ign_mp_ctrl.probe_capabilities().await.unwrap();
    assert!(matches!(
        ign_mp_ctrl
            .set_multipoint_labs(true, true, true)
            .await
            .unwrap_err(),
        CoreError::ReadbackVerificationFailed {
            field: "BT_MULTIPOINT_LABS",
            ..
        }
    ));
    ign_mp_ble.0.disconnect().await.unwrap();
    assert!(matches!(
        ign_mp_ctrl.set_ldac(true).await.unwrap_err(),
        CoreError::Transport(TransportError::Disconnected)
    ));
}

/// MED-20 + LOW-01 + LOW-03：全超时 HID 探测禁假绿、探测失败卸载死句柄、自动化防抖/规则编辑与 `HID 0x05` 复位。
#[tokio::test]
async fn med_20_low_01_03_probe_timeout_coordinator_rollback_automation_and_debug_hid05() {
    let sample_id = HidTransport::identity(&InMemoryMockTransport::new(FirmwareTrack::Stock125))
        .unwrap()
        .clone();

    let silent_ctrl = Mm3aController::with_timing(
        Some(Arc::new(AllTimeoutHid(sample_id.clone()))),
        None,
        ControllerTiming::fast_for_tests(),
    );
    assert!(matches!(
        silent_ctrl.probe_capabilities().await.unwrap_err(),
        CoreError::Transport(TransportError::Timeout { .. })
    ));

    let coord_ctrl = Arc::new(Mm3aController::with_timing(
        None,
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let coord = ReconnectCoordinator::new(
        Arc::clone(&coord_ctrl),
        Arc::new(FailingDiscovery(sample_id)),
        ReconnectPolicy {
            wake_settle_ms: 0,
            initial_backoff_ms: 0,
            max_backoff_ms: 0,
            max_attempts: 1,
        },
    );
    assert!(coord.scan_and_attach_once().await.is_err());
    assert_eq!(coord_ctrl.transport_status().await, (false, false));
    assert!(coord.active_unit_key().is_none());

    let mut engine = AutomationEngine::new(vec![SceneRule {
        id: "r-chrome".to_owned(),
        app_name: "Chrome".to_owned(),
        process_hint: "chrome".to_owned(),
        input_source: None,
        eq_preset: Some(mm3a_protocol::EqPreset::Monitor),
        bt_game_mode: None,
        audio_output_hint: None,
        priority: 1,
        cooldown_ms: 0,
        enabled: true,
    }])
    .with_debounce_ms(300);

    let eval = |eng: &mut AutomationEngine, proc_name: &str, now_ms: u64| {
        eng.evaluate_context(&AutomationContext {
            process_name: proc_name.to_owned(),
            audio_output: None,
            now_ms,
        })
    };
    assert_eq!(eval(&mut engine, "chrome", 1_000), None);
    assert_eq!(eval(&mut engine, "notepad", 1_200), None);
    assert_eq!(eval(&mut engine, "chrome", 1_350), None);
    assert_eq!(
        eval(&mut engine, "chrome", 1_650).unwrap().eq_preset,
        Some(mm3a_protocol::EqPreset::Monitor)
    );

    engine.set_rules(vec![SceneRule {
        id: "r-chrome".to_owned(),
        app_name: "Chrome".to_owned(),
        process_hint: "chrome".to_owned(),
        input_source: None,
        eq_preset: Some(mm3a_protocol::EqPreset::Cinema),
        bt_game_mode: None,
        audio_output_hint: None,
        priority: 1,
        cooldown_ms: 0,
        enabled: true,
    }]);
    assert_eq!(eval(&mut engine, "chrome", 2_000), None);
    assert_eq!(
        eval(&mut engine, "chrome", 2_300).unwrap().eq_preset,
        Some(mm3a_protocol::EqPreset::Cinema)
    );

    let dbg_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
    let dbg_ctrl = Mm3aController::with_timing(
        Some(dbg_mock.clone()),
        Some(dbg_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    dbg_ctrl.probe_capabilities().await.unwrap();
    dbg_ctrl
        .set_multipoint_labs_with_persistence(true, true, true, PersistenceMode::Temporary)
        .await
        .unwrap();
    let _ = dbg_ctrl
        .execute_debug_hid(&DebugCommand::ClearBtPairAndPowerOff { confirmed: true })
        .await
        .unwrap();
    dbg_mock.simulate_reboot();
    dbg_ctrl.set_ldac(true).await.unwrap();
}
