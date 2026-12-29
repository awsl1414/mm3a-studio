//! Deterministic in-memory mock transport implementing both `HidTransport` and `BleTransport`
//! for offline unit tests (`Stock125` / `V2Lite` / `V2Full` simulation + OTA post-commit timing audit).

use std::collections::VecDeque;
use std::future::{Future, ready};
use std::sync::Mutex;
use std::time::Duration;

use mm3a_protocol::constants::{
    HID_OP_READ, HID_OP_WRITE, HID_REPORT_ID, HID_REPORT_LEN, OTA_AUTH_HANDSHAKE,
    OTA_FINAL_COMMIT_ACK, STOCK_OFF_TIMER_DISABLED_BUG, USB_PID, USB_VID,
};
use mm3a_protocol::{
    EqPreset, FirmwareTrack, HidCommand, InputSource, LedConfig, PeqBand, q88_to_sixtieth_db,
    sixtieth_db_to_q88,
};
use tokio::time::Instant;

use crate::identity::PhysicalDeviceIdentity;
use crate::traits::{BleTransport, HidTransport, TransportError};

#[derive(Debug)]
struct MockState {
    track: FirmwareTrack,
    firmware_version: String,
    source: InputSource,
    master_volume: u8,
    muted: bool,
    eq_preset: EqPreset,
    pre_gain_60th: i16,
    lr_reverse: bool,
    auto_sleep_enabled: bool,
    sleep_timeout_sec: u16,
    led: LedConfig,
    peq_bands: [PeqBand; 8],
    hid_rx_queue: VecDeque<[u8; HID_REPORT_LEN]>,
    hid_tx_log: Vec<[u8; HID_REPORT_LEN]>,
    gaia_rx_queue: VecDeque<Vec<u8>>,
    gaia_tx_log: Vec<Vec<u8>>,
    ota_rx_queue: VecDeque<Vec<u8>>,
    ota_tx_log: Vec<Vec<u8>>,
    ble_connected: bool,
    ota_authed: bool,
    ota_bytes_in_block: usize,
    ota_blocks_acked: usize,
    ota_total_blocks: usize,
    ota_commit_sent_at: Option<Instant>,
    ble_disconnected_at: Option<Instant>,
}

/// Deterministic offline mock simulating MM3A USB HID `0x4B`, BLE GAIA, and BLE `FF15` OTA.
#[derive(Debug)]
pub struct InMemoryMockTransport {
    identity: PhysicalDeviceIdentity,
    state: Mutex<MockState>,
}

impl InMemoryMockTransport {
    /// Creates a mock MM3A speaker running the specified firmware track.
    pub fn new(track: FirmwareTrack) -> Self {
        let version = match track {
            FirmwareTrack::Stock125 => "1.2.5",
            FirmwareTrack::V2Lite => "1.2.5-v2-lite",
            FirmwareTrack::V2Full => "1.2.5-v2-full",
        };
        let peq_bands = std::array::from_fn(|i| {
            #[allow(clippy::cast_possible_truncation)]
            PeqBand::flat(i as u8, 100 * (i as u16 + 1))
        });
        Self {
            identity: PhysicalDeviceIdentity {
                usb_vid: Some(USB_VID),
                usb_pid: Some(USB_PID),
                hid_usb_ancestor_path: Some("/mock/usb/mm3a/port1".to_owned()),
                audio_usb_ancestor_path: Some("/mock/usb/mm3a/port1".to_owned()),
                hid_has_report_4b: true,
                usb_serial: Some("MOCK-UNIT-0001".to_owned()),
                ble_address: Some("AA:BB:CC:DD:EE:01".to_owned()),
                advertised_name: Some("MOONDROP MM3A".to_owned()),
            },
            state: Mutex::new(MockState {
                track,
                firmware_version: version.to_owned(),
                source: InputSource::Usb,
                master_volume: 10,
                muted: false,
                eq_preset: EqPreset::Monitor,
                pre_gain_60th: 0,
                lr_reverse: false,
                auto_sleep_enabled: false,
                sleep_timeout_sec: 0,
                led: LedConfig::default(),
                peq_bands,
                hid_rx_queue: VecDeque::new(),
                hid_tx_log: Vec::new(),
                gaia_rx_queue: VecDeque::new(),
                gaia_tx_log: Vec::new(),
                ota_rx_queue: VecDeque::new(),
                ota_tx_log: Vec::new(),
                ble_connected: true,
                ota_authed: false,
                ota_bytes_in_block: 0,
                ota_blocks_acked: 0,
                ota_total_blocks: 1_674,
                ota_commit_sent_at: None,
                ble_disconnected_at: None,
            }),
        }
    }

    /// Injects stale HID reports into the inbound queue to verify 64-read draining.
    pub fn push_stale_hid_report(&self, frame: [u8; HID_REPORT_LEN]) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.hid_rx_queue.push_back(frame);
    }

    /// Returns a copy of every 64-byte HID frame written by the host.
    pub fn hid_tx_log(&self) -> Vec<[u8; HID_REPORT_LEN]> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .hid_tx_log
            .clone()
    }

    /// Returns a copy of every BLE GAIA PDU written by the host.
    pub fn gaia_tx_log(&self) -> Vec<Vec<u8>> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .gaia_tx_log
            .clone()
    }

    /// Returns the measured duration between firmware sending `90 8B FF` and host calling `disconnect()`.
    pub fn post_commit_hold_duration(&self) -> Option<Duration> {
        let st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match (st.ota_commit_sent_at, st.ble_disconnected_at) {
            (Some(commit), Some(disc)) => Some(disc.saturating_duration_since(commit)),
            _ => None,
        }
    }

    /// Returns total OTA 512-byte blocks acknowledged during the last mock OTA session.
    pub fn ota_blocks_acked(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ota_blocks_acked
    }

    #[allow(clippy::too_many_lines)]
    fn handle_hid_frame(st: &mut MockState, frame: &[u8; HID_REPORT_LEN]) {
        if frame[0] != HID_REPORT_ID {
            return;
        }
        let op = frame[1];
        let cmd = frame[2];
        let mut reply = [0_u8; HID_REPORT_LEN];
        reply[0] = HID_REPORT_ID;
        reply[1] = HID_OP_READ;
        reply[2] = cmd;

        match (op, cmd) {
            (HID_OP_READ, c) if c == HidCommand::FirmwareVersion.as_u8() => {
                let bytes = st.firmware_version.as_bytes();
                let n = bytes.len().min(60);
                reply[4..4 + n].copy_from_slice(&bytes[..n]);
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_READ, c) if c == HidCommand::EqActive.as_u8() => {
                reply[4] = st.eq_preset.as_u8();
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::EqActive.as_u8() => {
                if let Ok(preset) = EqPreset::try_from(frame[4]) {
                    st.eq_preset = preset;
                }
            }
            (HID_OP_READ, c) if c == HidCommand::PreGain.as_u8() => {
                reply[3] = 2;
                let q88 = sixtieth_db_to_q88(st.pre_gain_60th);
                reply[4..6].copy_from_slice(&q88.to_le_bytes());
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::PreGain.as_u8() => {
                let raw_q88 = i16::from_le_bytes([frame[4], frame[5]]);
                st.pre_gain_60th = q88_to_sixtieth_db(raw_q88);
            }
            (HID_OP_WRITE, c) if c == HidCommand::PeqBand.as_u8() => {
                let idx = usize::from(frame[5]);
                if idx < st.peq_bands.len() {
                    st.eq_preset = EqPreset::CustomPeq;
                    let freq = u16::from_le_bytes([frame[8], frame[9]]);
                    let q_raw = i16::from_le_bytes([frame[10], frame[11]]);
                    let g_raw = i16::from_le_bytes([frame[12], frame[13]]);
                    if let Ok(ft) = mm3a_protocol::FilterType::try_from(frame[14]) {
                        st.peq_bands[idx] = PeqBand {
                            index: frame[5],
                            freq_hz: freq,
                            q: f32::from(q_raw) / 256.0,
                            gain_db: f32::from(g_raw) / 256.0,
                            filter_type: ft,
                        };
                    }
                }
            }
            (HID_OP_READ, c) if c == HidCommand::LrReverse.as_u8() => {
                // Stock 1.2.5 bug: reply[3] = 0; v2 fixes reply[3] = 1.
                reply[3] = u8::from(st.track != FirmwareTrack::Stock125);
                reply[4] = u8::from(st.lr_reverse);
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::LrReverse.as_u8() => {
                st.lr_reverse = frame[4] != 0;
            }
            (HID_OP_READ, c) if c == HidCommand::AutoSleep.as_u8() => {
                // Dropped on Stock125 and V2Lite; active on V2Full.
                if st.track == FirmwareTrack::V2Full {
                    reply[3] = 1;
                    reply[4] = u8::from(st.auto_sleep_enabled);
                    st.hid_rx_queue.push_back(reply);
                }
            }
            (HID_OP_WRITE, c) if c == HidCommand::AutoSleep.as_u8() => {
                if st.track == FirmwareTrack::V2Full {
                    st.auto_sleep_enabled = frame[4] != 0;
                }
            }
            (HID_OP_READ, c) if c == HidCommand::InputSource.as_u8() => {
                if st.track != FirmwareTrack::Stock125 {
                    reply[4] = st.source.as_u8();
                    st.hid_rx_queue.push_back(reply);
                }
            }
            (HID_OP_WRITE, c) if c == HidCommand::InputSource.as_u8() => {
                if st.track != FirmwareTrack::Stock125
                    && let Ok(src) = InputSource::try_from(frame[4])
                {
                    st.source = src;
                }
            }
            (HID_OP_READ, c) if c == HidCommand::OffTimer.as_u8() => {
                if st.track == FirmwareTrack::V2Full {
                    reply[3] = 2;
                    reply[4] = 0;
                    reply[5] = 0;
                } else {
                    reply[3] = 0;
                    reply[4] = STOCK_OFF_TIMER_DISABLED_BUG.0;
                    reply[5] = STOCK_OFF_TIMER_DISABLED_BUG.1;
                }
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_READ, c)
                if c == HidCommand::StatusSnapshot.as_u8() && st.track == FirmwareTrack::V2Full =>
            {
                reply[3] = 24;
                reply[4] = 0x20;
                reply[5] = 2; // v2-full
                reply[6] = st.source.as_u8();
                reply[7] = st.source.internal_mode();
                reply[8] = st.master_volume;
                reply[9] = u8::from(st.muted);
                reply[10] = st.eq_preset.as_u8();
                reply[11..13].copy_from_slice(&st.pre_gain_60th.to_be_bytes());
                reply[13] = u8::from(st.lr_reverse);
                let mut flags = 0_u8;
                if st.lr_reverse {
                    flags |= 0x01;
                }
                if st.auto_sleep_enabled {
                    flags |= 0x02;
                }
                if st.led.custom_rgb_enabled {
                    flags |= 0x04;
                }
                reply[14] = flags;
                reply[15..17].copy_from_slice(&st.sleep_timeout_sec.to_le_bytes());
                reply[17] = st.led.brightness;
                reply[18] = st.led.r;
                reply[19] = st.led.g;
                reply[20] = st.led.b;
                reply[21] = 10; // 96 kHz
                reply[22] = 1; // LDAC hires
                reply[23] = 0;
                reply[24] = 0xFF;
                reply[25] = 2;
                reply[26] = 1;
                reply[27] = 0;
                st.hid_rx_queue.push_back(reply);
            }
            _ => {}
        }
    }

    fn handle_ota_packet(st: &mut MockState, data: &[u8]) {
        if data == OTA_AUTH_HANDSHAKE {
            st.ota_authed = true;
            st.ota_bytes_in_block = 0;
            st.ota_blocks_acked = 0;
            st.ota_commit_sent_at = None;
            st.ota_rx_queue
                .push_back(vec![0x91, 0x00, 0x01, 0x40, 0x00]);
            return;
        }
        if !st.ota_authed || data.is_empty() {
            return;
        }
        match data[0] {
            0x91 => {
                // Handshake or Start
                if data.len() >= 3 && data[2] == 0x01 {
                    st.ota_rx_queue
                        .push_back(vec![0x91, 0x00, 0x01, 0x40, 0x00]);
                } else if data.len() >= 3 && data[2] == 0x02 {
                    st.ota_rx_queue.push_back(vec![0x91, 0x01, 0x02, 0x00]);
                }
            }
            0xA0 if data.len() >= 10 => {
                let seq = data[1];
                let payload_len = data.len() - 10;
                st.ota_bytes_in_block = payload_len;
                if st.ota_bytes_in_block >= 512 {
                    Self::ack_ota_block(st, seq);
                }
            }
            0x20 if data.len() >= 2 => {
                let seq = data[1];
                st.ota_bytes_in_block += data.len() - 2;
                if st.ota_bytes_in_block >= 512 {
                    Self::ack_ota_block(st, seq);
                }
            }
            _ => {}
        }
    }

    fn ack_ota_block(st: &mut MockState, seq: u8) {
        st.ota_bytes_in_block = 0;
        st.ota_blocks_acked += 1;
        if st.ota_blocks_acked >= st.ota_total_blocks {
            st.ota_commit_sent_at = Some(Instant::now());
            st.ota_rx_queue.push_back(OTA_FINAL_COMMIT_ACK.to_vec());
        } else {
            st.ota_rx_queue.push_back(vec![0x90, seq, 0x00]);
        }
    }
}

impl HidTransport for InMemoryMockTransport {
    fn write_report(
        &self,
        frame: &[u8; HID_REPORT_LEN],
    ) -> impl Future<Output = Result<(), TransportError>> + Send {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.hid_tx_log.push(*frame);
        Self::handle_hid_frame(&mut st, frame);
        ready(Ok(()))
    }

    fn read_report(
        &self,
        _timeout_ms: u64,
    ) -> impl Future<Output = Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> + Send {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        ready(Ok(st.hid_rx_queue.pop_front()))
    }

    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        Some(&self.identity)
    }
}

impl BleTransport for InMemoryMockTransport {
    fn write_gaia(&self, pdu: &[u8]) -> impl Future<Output = Result<(), TransportError>> + Send {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !st.ble_connected {
            return ready(Err(TransportError::Disconnected));
        }
        st.gaia_tx_log.push(pdu.to_vec());
        // Simulate stock F30 L/R reverse and F5 EQ preset responses
        if pdu.len() >= 4 && pdu[0] == 0x00 && pdu[1] == 0x1D {
            match (pdu[2], pdu[3]) {
                (0x3C, 0x01) => {
                    let lr = u8::from(st.lr_reverse);
                    st.gaia_rx_queue
                        .push_back(vec![0x00, 0x1D, 0x3D, 0x01, 0xFF, lr]);
                }
                (0x3C, 0x02) if pdu.len() >= 5 => {
                    st.lr_reverse = pdu[4] != 0;
                    let lr = u8::from(st.lr_reverse);
                    st.gaia_rx_queue
                        .push_back(vec![0x00, 0x1D, 0x3D, 0x02, 0xFF, lr]);
                }
                (0x0A, 0x02) => {
                    let eq = st.eq_preset.as_u8();
                    st.gaia_rx_queue.push_back(vec![0x00, 0x1D, 0x0B, 0x02, eq]);
                }
                (0x0A, 0x03) if pdu.len() >= 5 => {
                    if let Ok(preset) = EqPreset::try_from(pdu[4]) {
                        st.eq_preset = preset;
                    }
                    st.gaia_rx_queue
                        .push_back(vec![0x00, 0x1D, 0x0B, 0x03, 0x01]);
                }
                _ => {}
            }
        }
        ready(Ok(()))
    }

    fn read_gaia_notification(
        &self,
        _timeout_ms: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, TransportError>> + Send {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !st.ble_connected {
            return ready(Err(TransportError::Disconnected));
        }
        ready(Ok(st.gaia_rx_queue.pop_front()))
    }

    fn write_ota(&self, data: &[u8]) -> impl Future<Output = Result<(), TransportError>> + Send {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !st.ble_connected {
            return ready(Err(TransportError::Disconnected));
        }
        st.ota_tx_log.push(data.to_vec());
        Self::handle_ota_packet(&mut st, data);
        ready(Ok(()))
    }

    fn read_ota_notification(
        &self,
        _timeout_ms: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, TransportError>> + Send {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !st.ble_connected {
            return ready(Err(TransportError::Disconnected));
        }
        ready(Ok(st.ota_rx_queue.pop_front()))
    }

    fn is_connected(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ble_connected
    }

    fn disconnect(&self) -> impl Future<Output = Result<(), TransportError>> + Send {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.ble_connected = false;
        st.ble_disconnected_at = Some(Instant::now());
        ready(Ok(()))
    }
}
