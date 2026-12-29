//! 同时实现 `HidTransport`、`BleTransport` 与 `GaiaTransport` 的确定性内存仿真传输层（`mock` feature）。
//!
//! 精确模拟 `Stock125` / `V2Lite` / `V2Full` / `V2Debug` 四档固件行为、实机 BLE `FF15` OTA 状态机
//! 与多种故障注入（低 MTU、错误码、错序 ACK、`WebHID` 串包、PEQ 写入中途失败、无身份拒绝）。

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

use mm3a_protocol::constants::{
    BLE_ATT_HEADER_LEN, BLE_DEFAULT_MTU, BLE_GAIA_MAX_RX_LEN, BOOT_SOURCE_FOLLOW_LAST,
    COMPACT_LDAC_HIRES_BIT, FOT_BLOCK_SIZE, FOT_BLOCKS, GAIA_F30_STATUS_TAG, GAIA_PDU_HEADER_LEN,
    GAIA_SERVICE_UUID, GAIA_VENDOR_ID, HID_ACOUSTIC_SUBOP_LR_BALANCE,
    HID_ACOUSTIC_SUBOP_MONO_DOWNMIX, HID_BOOT_CONFIG_RSP_LEN, HID_BT_CTRL_GAME_MODE_RSP_LEN,
    HID_BT_CTRL_MULTIPOINT_RSP_LEN, HID_BT_CTRL_SUBOP_CLEAR_PDL, HID_BT_CTRL_SUBOP_ENTER_PAIRING,
    HID_BT_CTRL_SUBOP_GAME_MODE, HID_BT_CTRL_SUBOP_MULTIPOINT_LABS, HID_HEADER_LEN,
    HID_LED_CTRL_RSP_LEN, HID_LR_BALANCE_RSP_LEN, HID_MASTER_VOL_MUTE_UNCHANGED,
    HID_MASTER_VOL_RSP_LEN, HID_MAX_PAYLOAD_LEN, HID_MONO_DOWNMIX_RSP_LEN,
    HID_OFF_TIMER_V2_RSP_LEN, HID_OP_READ, HID_OP_WRITE, HID_PRE_GAIN_RSP_LEN, HID_REPORT_ID,
    HID_REPORT_LEN, HID_SLEEP_TIMEOUT_RSP_LEN, HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU,
    HID_SNAPSHOT_PAYLOAD_LEN, HID_VU_TELEMETRY_V21_RSP_LEN, LR_BALANCE_MAX_STEPS, MASTER_VOL_MAX,
    OTA_ACK_OPCODE, OTA_AUTH_HANDSHAKE, OTA_DATA_SEQ_START, OTA_ENGINE_VERSION,
    OTA_FINAL_COMMIT_ACK, OTA_FRAG_CONT_HDR_LEN, OTA_FRAG_CONT_OPCODE, OTA_FRAG_FIRST_HDR_LEN,
    OTA_FRAG_FIRST_OPCODE, OTA_MAX_ATT_PAYLOAD, OTA_SERVICE_UUID, OTA_START_PREFIX,
    OTA_START_REPLY_LEN, OTA_START_REQ_LEN, OTA_STATUS_FINAL_COMMIT, OTA_STATUS_OK,
    OTA_VERSION_QUERY, OTA_VERSION_REPLY, PEQ_BAND_COUNT, Q88_SCALE_F32,
    STOCK_OFF_TIMER_DISABLED_BUG, SYS52_RATE_96K, USB_PID, USB_VID, V2_PROFILE_ID_DEBUG,
    V2_PROFILE_ID_FULL, V2_PROFILE_ID_LITE, V2_SNAPSHOT_PAGE0_MAGIC, V2_SNAPSHOT_PAGE1_MAGIC,
};
use mm3a_protocol::{
    EqPreset, FilterType, FirmwareTrack, GaiaFeature, HidCommand, InputSource, LedConfig, PeqBand,
    V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LR_REVERSE,
    V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE, gaia_ops, q88_to_sixtieth_db,
    sixtieth_db_to_q88,
};
use tokio::time::Instant;

use crate::identity::{BleDeviceIdentity, PhysicalDeviceIdentity};
use crate::traits::{BleTransport, BoxFuture, GaiaTransport, HidTransport, TransportError};

const GAIA_VENDOR_HI: u8 = (GAIA_VENDOR_ID >> 8) as u8;
const GAIA_VENDOR_LO: u8 = (GAIA_VENDOR_ID & 0xFF) as u8;
const MOCK_OTA_ERR_SEQUENCE: u8 = 0x40;
const MOCK_HID_TIMEOUT_MS: u64 = 250;
const MOCK_BT_LATENCY_GAME_MS: u16 = 60;
const MOCK_BT_LATENCY_NORMAL_MS: u16 = 280;
const MOCK_BT_CODEC_LDAC_SEID: u8 = 5;
const MOCK_BT_CODEC_AAC_SEID: u8 = 2;

#[derive(Debug)]
struct MockState {
    track: FirmwareTrack,
    device_model_name: String,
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
    boot_default_source: Option<InputSource>,
    boot_source_override: bool,
    usb_keepalive_enabled: bool,
    prompt_tone_muted: bool,
    ldac_enabled: bool,
    bt_game_mode: bool,
    bt_multipoint_labs: bool,
    bt_pairing_trigger_count: u32,
    bt_pdl_clear_count: u32,
    lr_balance_left_steps: u16,
    lr_balance_right_steps: u16,
    mono_downmix_enabled: bool,
    peq_bands: [PeqBand; PEQ_BAND_COUNT],
    hid_rx_queue: VecDeque<[u8; HID_REPORT_LEN]>,
    hid_tx_log: Vec<[u8; HID_REPORT_LEN]>,
    gaia_rx_queue: VecDeque<Vec<u8>>,
    gaia_tx_log: Vec<Vec<u8>>,
    ota_rx_queue: VecDeque<Vec<u8>>,
    ota_tx_log: Vec<Vec<u8>>,
    ble_connected: bool,
    negotiated_mtu: usize,
    peer_ota_limit: u16,
    gaia_max_rx_len: usize,
    ota_authed: bool,
    ota_started: bool,
    ota_expected_frag_seq: u8,
    ota_bytes_in_block: usize,
    ota_blocks_acked: usize,
    ota_total_blocks: usize,
    ota_commit_sent_at: Option<Instant>,
    ble_disconnected_at: Option<Instant>,
    ota_error_injections: BTreeMap<usize, u8>,
    ota_wrong_seq_injections: BTreeMap<usize, u8>,
    hid_collision_injections: BTreeMap<u8, [u8; HID_REPORT_LEN]>,
    fail_peq_band_write: Option<u8>,
    ble_gaia_timeout: bool,
}

/// 模拟 MM3A `USB HID 0x4B`、`BLE GAIA` 与 `BLE FF15 OTA` 的确定性离线仿真器。
#[derive(Debug)]
pub struct InMemoryMockTransport {
    hid_identity: Option<PhysicalDeviceIdentity>,
    ble_identity: Option<BleDeviceIdentity>,
    state: Mutex<MockState>,
}

impl InMemoryMockTransport {
    pub fn new(track: FirmwareTrack) -> Self {
        let version = match track {
            FirmwareTrack::Stock125 => "1.2.5",
            FirmwareTrack::V2Lite => "1.2.5-v2-lite",
            FirmwareTrack::V2Full => "1.2.5-v2-full",
            FirmwareTrack::V2Debug => "1.2.5-v2-debug",
        };
        let peq_bands = std::array::from_fn(|i| {
            #[allow(clippy::cast_possible_truncation)]
            PeqBand::flat(i as u8, 100 * (i as u16 + 1))
        });
        Self {
            hid_identity: Some(PhysicalDeviceIdentity {
                usb_vid: Some(USB_VID),
                usb_pid: Some(USB_PID),
                hid_usb_ancestor_path: Some("/mock/usb/mm3a/port1".to_owned()),
                audio_usb_ancestor_path: Some("/mock/usb/mm3a/port1".to_owned()),
                hid_has_report_4b: true,
                usb_serial: Some("MOCK-UNIT-0001".to_owned()),
                ble_address: Some("AA:BB:CC:DD:EE:01".to_owned()),
                advertised_name: Some("MOONDROP MM3A".to_owned()),
            }),
            ble_identity: Some(BleDeviceIdentity {
                peripheral_id: Some("AA:BB:CC:DD:EE:01".to_owned()),
                service_uuids: vec![GAIA_SERVICE_UUID.to_owned(), OTA_SERVICE_UUID.to_owned()],
                advertised_name: Some("MOONDROP MM3A".to_owned()),
                reported_serial: Some("MOCK-UNIT-0001".to_owned()),
            }),
            state: Mutex::new(MockState {
                track,
                device_model_name: "MOONDROP MM3A".to_owned(),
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
                boot_default_source: None,
                boot_source_override: false,
                usb_keepalive_enabled: false,
                prompt_tone_muted: false,
                ldac_enabled: true,
                bt_game_mode: false,
                bt_multipoint_labs: false,
                bt_pairing_trigger_count: 0,
                bt_pdl_clear_count: 0,
                lr_balance_left_steps: 0,
                lr_balance_right_steps: 0,
                mono_downmix_enabled: false,
                peq_bands,
                hid_rx_queue: VecDeque::new(),
                hid_tx_log: Vec::new(),
                gaia_rx_queue: VecDeque::new(),
                gaia_tx_log: Vec::new(),
                ota_rx_queue: VecDeque::new(),
                ota_tx_log: Vec::new(),
                ble_connected: true,
                negotiated_mtu: BLE_DEFAULT_MTU,
                #[allow(clippy::cast_possible_truncation)]
                peer_ota_limit: OTA_MAX_ATT_PAYLOAD as u16,
                gaia_max_rx_len: BLE_GAIA_MAX_RX_LEN,
                ota_authed: false,
                ota_started: false,
                ota_expected_frag_seq: OTA_DATA_SEQ_START,
                ota_bytes_in_block: 0,
                ota_blocks_acked: 0,
                ota_total_blocks: FOT_BLOCKS,
                ota_commit_sent_at: None,
                ble_disconnected_at: None,
                ota_error_injections: BTreeMap::new(),
                ota_wrong_seq_injections: BTreeMap::new(),
                hid_collision_injections: BTreeMap::new(),
                fail_peq_band_write: None,
                ble_gaia_timeout: false,
            }),
        }
    }

    #[must_use]
    pub fn with_hid_identity(mut self, identity: Option<PhysicalDeviceIdentity>) -> Self {
        self.hid_identity = identity;
        self
    }

    #[must_use]
    pub fn with_ble_identity(mut self, identity: Option<BleDeviceIdentity>) -> Self {
        self.ble_identity = identity;
        self
    }

    #[must_use]
    pub fn with_negotiated_mtu(self, mtu: usize) -> Self {
        {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.negotiated_mtu = mtu;
            #[allow(clippy::cast_possible_truncation)]
            {
                st.peer_ota_limit = mtu
                    .saturating_sub(BLE_ATT_HEADER_LEN)
                    .min(OTA_MAX_ATT_PAYLOAD) as u16;
            }
        }
        self
    }

    #[must_use]
    pub fn with_device_model_name(self, name: impl Into<String>) -> Self {
        {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.device_model_name = name.into();
        }
        self
    }

    pub fn inject_ota_block_error(&self, block_index: usize, status_code: u8) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.ota_error_injections.insert(block_index, status_code);
    }

    pub fn inject_ota_wrong_ack_seq(&self, block_index: usize, wrong_seq: u8) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.ota_wrong_seq_injections.insert(block_index, wrong_seq);
    }

    /// 注入 `WebHID` 串包回复：当收到 `on_cmd` 读取请求时，回传非预期命令帧 `collided_frame`。
    pub fn inject_hid_collision(&self, on_cmd: u8, collided_frame: [u8; HID_REPORT_LEN]) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.hid_collision_injections.insert(on_cmd, collided_frame);
    }

    /// 注入写入指定 PEQ 频段时的传输错误，用于验证 `apply_peq_bands` 自动恢复 `-128.0 dB`。
    pub fn fail_peq_band_write(&self, band_index: Option<u8>) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.fail_peq_band_write = band_index;
    }

    /// 令 BLE GAIA 下行读取超时返回 `Ok(None)`，用于验证调用方不静默忽略超时。
    pub fn set_ble_gaia_timeout(&self, enabled: bool) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.ble_gaia_timeout = enabled;
    }

    /// 向入站队列注入陈旧 HID 报告，用于验证最多 64 次的非阻塞排空读。
    pub fn push_stale_hid_report(&self, frame: [u8; HID_REPORT_LEN]) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.hid_rx_queue.push_back(frame);
    }

    pub fn hid_tx_log(&self) -> Vec<[u8; HID_REPORT_LEN]> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .hid_tx_log
            .clone()
    }

    pub fn gaia_tx_log(&self) -> Vec<Vec<u8>> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .gaia_tx_log
            .clone()
    }

    pub fn current_pre_gain_60th(&self) -> i16 {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pre_gain_60th
    }

    /// 返回固件发出 `90 8B FF` 至主机调用 `disconnect()` 之间的实际保持时长。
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

    pub fn ota_commit_sent_at(&self) -> Option<Instant> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ota_commit_sent_at
    }

    pub fn ble_disconnected_at(&self) -> Option<Instant> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ble_disconnected_at
    }

    pub fn ota_blocks_acked(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ota_blocks_acked
    }

    pub fn bt_pairing_trigger_count(&self) -> u32 {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .bt_pairing_trigger_count
    }

    pub fn bt_pdl_clear_count(&self) -> u32 {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .bt_pdl_clear_count
    }

    fn current_bt_latency_ms(st: &MockState) -> u16 {
        if st.bt_game_mode {
            MOCK_BT_LATENCY_GAME_MS
        } else {
            MOCK_BT_LATENCY_NORMAL_MS
        }
    }

    fn encode_vu_v21_payload(st: &MockState) -> [u8; HID_VU_TELEMETRY_V21_RSP_LEN as usize] {
        let mut out = [0_u8; HID_VU_TELEMETRY_V21_RSP_LEN as usize];
        out[0..2].copy_from_slice(&8_192_u16.to_le_bytes());
        out[2..4].copy_from_slice(&9_216_u16.to_le_bytes());
        out[4..6].copy_from_slice(&8_704_u16.to_le_bytes());
        out[6] = SYS52_RATE_96K;
        out[7] = 0; // clipping
        out[8] = 0x02; // bt_conn_state
        out[9] = if st.bt_multipoint_labs { 2 } else { 1 };
        out[10] = if st.ldac_enabled {
            MOCK_BT_CODEC_LDAC_SEID
        } else {
            MOCK_BT_CODEC_AAC_SEID
        };
        out[11..13].copy_from_slice(&Self::current_bt_latency_ms(st).to_le_bytes());
        out[13] = u8::from(st.bt_game_mode);
        out
    }

    fn compute_v2_flags(st: &MockState) -> u8 {
        let mut flags = 0_u8;
        if st.lr_reverse {
            flags |= V2_FLAG_LR_REVERSE;
        }
        if st.auto_sleep_enabled {
            flags |= V2_FLAG_AUTO_SLEEP;
        }
        if st.led.custom_rgb_enabled {
            flags |= V2_FLAG_LED_CUSTOM_RGB;
        }
        if st.prompt_tone_muted {
            flags |= V2_FLAG_PROMPT_TONE_MUTED;
        }
        if st.boot_source_override {
            flags |= V2_FLAG_BOOT_SOURCE_OVERRIDE;
        }
        if st.usb_keepalive_enabled {
            flags |= V2_FLAG_USB_KEEPALIVE;
        }
        flags
    }

    fn profile_id(track: FirmwareTrack) -> u8 {
        match track {
            FirmwareTrack::Stock125 => 0,
            FirmwareTrack::V2Lite => V2_PROFILE_ID_LITE,
            FirmwareTrack::V2Full => V2_PROFILE_ID_FULL,
            FirmwareTrack::V2Debug => V2_PROFILE_ID_DEBUG,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn handle_hid_frame(st: &mut MockState, frame: &[u8; HID_REPORT_LEN]) {
        if frame[0] != HID_REPORT_ID {
            return;
        }
        let op = frame[1];
        let cmd = frame[2];

        if op == HID_OP_READ
            && let Some(collided) = st.hid_collision_injections.remove(&cmd)
        {
            st.hid_rx_queue.push_back(collided);
            return;
        }

        let mut reply = [0_u8; HID_REPORT_LEN];
        reply[0] = HID_REPORT_ID;
        reply[1] = HID_OP_READ;
        reply[2] = cmd;

        let is_v2_full_like = matches!(st.track, FirmwareTrack::V2Full | FirmwareTrack::V2Debug);

        match (op, cmd) {
            (HID_OP_READ, c) if c == HidCommand::FirmwareVersion.as_u8() => {
                let bytes = st.firmware_version.as_bytes();
                let n = bytes.len().min(HID_MAX_PAYLOAD_LEN);
                reply[HID_HEADER_LEN..HID_HEADER_LEN + n].copy_from_slice(&bytes[..n]);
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
                reply[3] = HID_PRE_GAIN_RSP_LEN;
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
                    if let Ok(ft) = FilterType::try_from(frame[14]) {
                        st.peq_bands[idx] = PeqBand {
                            index: frame[5],
                            freq_hz: freq,
                            q: f32::from(q_raw) / Q88_SCALE_F32,
                            gain_db: f32::from(g_raw) / Q88_SCALE_F32,
                            filter_type: ft,
                        };
                    }
                }
            }
            (HID_OP_READ, c) if c == HidCommand::MasterVol.as_u8() && is_v2_full_like => {
                reply[3] = HID_MASTER_VOL_RSP_LEN;
                reply[4] = st.master_volume;
                reply[5] = u8::from(st.muted);
                reply[6] = MASTER_VOL_MAX;
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::MasterVol.as_u8() && is_v2_full_like => {
                if frame[4] <= MASTER_VOL_MAX {
                    st.master_volume = frame[4];
                }
                if frame[3] >= 2 && frame[5] != HID_MASTER_VOL_MUTE_UNCHANGED {
                    st.muted = frame[5] != 0;
                }
            }
            (HID_OP_READ, c) if c == HidCommand::LedCtrl.as_u8() && is_v2_full_like => {
                reply[3] = HID_LED_CTRL_RSP_LEN;
                reply[4] = u8::from(st.led.custom_rgb_enabled);
                reply[5] = st.led.brightness;
                reply[6] = st.led.r;
                reply[7] = st.led.g;
                reply[8] = st.led.b;
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::LedCtrl.as_u8() && is_v2_full_like => {
                st.led.custom_rgb_enabled = frame[4] != 0;
                st.led.brightness = frame[5];
                st.led.r = frame[6];
                st.led.g = frame[7];
                st.led.b = frame[8];
            }
            (HID_OP_READ, c) if c == HidCommand::BootConfig.as_u8() && is_v2_full_like => {
                reply[3] = HID_BOOT_CONFIG_RSP_LEN;
                reply[4] = st
                    .boot_default_source
                    .map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8);
                reply[5] = Self::compute_v2_flags(st);
                reply[6] = u8::from(st.prompt_tone_muted);
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::BootConfig.as_u8() && is_v2_full_like => {
                st.boot_default_source = if frame[4] == BOOT_SOURCE_FOLLOW_LAST {
                    None
                } else {
                    InputSource::try_from(frame[4]).ok()
                };
                if frame[3] >= HID_BOOT_CONFIG_RSP_LEN {
                    let mask = frame[5];
                    let val = frame[6];
                    if (mask & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0 {
                        st.boot_source_override = (val & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0;
                    }
                    if (mask & V2_FLAG_USB_KEEPALIVE) != 0 {
                        st.usb_keepalive_enabled = (val & V2_FLAG_USB_KEEPALIVE) != 0;
                    }
                    if (mask & V2_FLAG_PROMPT_TONE_MUTED) != 0 {
                        st.prompt_tone_muted = (val & V2_FLAG_PROMPT_TONE_MUTED) != 0;
                    }
                }
            }
            (HID_OP_READ, c) if c == HidCommand::SleepTimeout.as_u8() && is_v2_full_like => {
                reply[3] = HID_SLEEP_TIMEOUT_RSP_LEN;
                reply[4] = u8::from(st.auto_sleep_enabled);
                reply[5..7].copy_from_slice(&st.sleep_timeout_sec.to_le_bytes());
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::SleepTimeout.as_u8() && is_v2_full_like => {
                st.sleep_timeout_sec = u16::from_le_bytes([frame[4], frame[5]]);
            }
            (HID_OP_READ, c) if c == HidCommand::LrReverse.as_u8() => {
                reply[3] = u8::from(st.track != FirmwareTrack::Stock125);
                reply[4] = u8::from(st.lr_reverse);
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::LrReverse.as_u8() => {
                st.lr_reverse = frame[4] != 0;
            }
            (HID_OP_READ, c) if c == HidCommand::AutoSleep.as_u8() => {
                if is_v2_full_like {
                    reply[3] = 1;
                    reply[4] = u8::from(st.auto_sleep_enabled);
                    st.hid_rx_queue.push_back(reply);
                }
            }
            (HID_OP_WRITE, c) if c == HidCommand::AutoSleep.as_u8() => {
                if is_v2_full_like {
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
                if is_v2_full_like {
                    reply[3] = HID_OFF_TIMER_V2_RSP_LEN;
                    reply[4] = 0;
                    reply[5] = 0;
                } else {
                    reply[3] = 0;
                    reply[4] = STOCK_OFF_TIMER_DISABLED_BUG.0;
                    reply[5] = STOCK_OFF_TIMER_DISABLED_BUG.1;
                }
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_READ, c) if c == HidCommand::StatusSnapshot.as_u8() && is_v2_full_like => {
                let page = if frame[3] >= 1 {
                    frame[4]
                } else {
                    HID_SNAPSHOT_PAGE_STATUS
                };
                reply[3] = HID_SNAPSHOT_PAYLOAD_LEN;
                if page == HID_SNAPSHOT_PAGE_VU {
                    reply[4] = V2_SNAPSHOT_PAGE1_MAGIC;
                    reply[5] = HID_SNAPSHOT_PAGE_VU;
                    reply[6..8].copy_from_slice(&8_192_u16.to_le_bytes());
                    reply[8..10].copy_from_slice(&9_216_u16.to_le_bytes());
                    reply[10..12].copy_from_slice(&8_704_u16.to_le_bytes());
                    reply[12] = SYS52_RATE_96K;
                    reply[13] = 0;
                    reply[14] = 1;
                } else {
                    reply[4] = V2_SNAPSHOT_PAGE0_MAGIC;
                    reply[5] = Self::profile_id(st.track);
                    reply[6] = st.source.as_u8();
                    reply[7] = st.source.internal_mode();
                    reply[8] = st.master_volume;
                    reply[9] = u8::from(st.muted);
                    reply[10] = st.eq_preset.as_u8();
                    reply[11..13].copy_from_slice(&st.pre_gain_60th.to_be_bytes());
                    reply[13] = u8::from(st.lr_reverse);
                    reply[14] = Self::compute_v2_flags(st);
                    reply[15..17].copy_from_slice(&st.sleep_timeout_sec.to_le_bytes());
                    reply[17] = st.led.brightness;
                    reply[18] = st.led.r;
                    reply[19] = st.led.g;
                    reply[20] = st.led.b;
                    reply[21] = SYS52_RATE_96K;
                    reply[22] = 1; // LDAC
                    reply[23] = u8::from(st.prompt_tone_muted);
                    reply[24] = st
                        .boot_default_source
                        .map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8);
                    reply[25] = 2; // led_state
                    reply[26] = 1;
                    reply[27] = 0;
                }
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_READ, c) if c == HidCommand::VuTelemetry.as_u8() && is_v2_full_like => {
                reply[3] = HID_VU_TELEMETRY_V21_RSP_LEN;
                let vu = Self::encode_vu_v21_payload(st);
                reply[HID_HEADER_LEN..HID_HEADER_LEN + vu.len()].copy_from_slice(&vu);
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_READ, c) if c == HidCommand::BtControl.as_u8() && is_v2_full_like => {
                match frame[4] {
                    HID_BT_CTRL_SUBOP_GAME_MODE => {
                        reply[3] = HID_BT_CTRL_GAME_MODE_RSP_LEN;
                        reply[4] = HID_BT_CTRL_SUBOP_GAME_MODE;
                        reply[5] = u8::from(st.bt_game_mode);
                        reply[6..8].copy_from_slice(&Self::current_bt_latency_ms(st).to_le_bytes());
                        st.hid_rx_queue.push_back(reply);
                    }
                    HID_BT_CTRL_SUBOP_MULTIPOINT_LABS => {
                        reply[3] = HID_BT_CTRL_MULTIPOINT_RSP_LEN;
                        reply[4] = HID_BT_CTRL_SUBOP_MULTIPOINT_LABS;
                        reply[5] = u8::from(st.bt_multipoint_labs);
                        reply[6] = u8::from(!st.ldac_enabled);
                        st.hid_rx_queue.push_back(reply);
                    }
                    _ => {}
                }
            }
            (HID_OP_WRITE, c) if c == HidCommand::BtControl.as_u8() && is_v2_full_like => {
                match frame[4] {
                    HID_BT_CTRL_SUBOP_GAME_MODE if frame[3] >= 2 => {
                        st.bt_game_mode = frame[5] != 0;
                    }
                    HID_BT_CTRL_SUBOP_ENTER_PAIRING if frame[3] >= 2 && frame[5] == 1 => {
                        st.bt_pairing_trigger_count += 1;
                    }
                    HID_BT_CTRL_SUBOP_CLEAR_PDL if frame[3] >= 2 && frame[5] == 1 => {
                        st.bt_pdl_clear_count += 1;
                    }
                    HID_BT_CTRL_SUBOP_MULTIPOINT_LABS if frame[3] >= 3 => {
                        let enable = frame[5] != 0;
                        let force_disable_ldac = frame[6] != 0;
                        if !enable || force_disable_ldac {
                            st.bt_multipoint_labs = enable;
                            if enable {
                                st.ldac_enabled = false;
                            }
                        }
                    }
                    _ => {}
                }
            }
            (HID_OP_READ, c) if c == HidCommand::AcousticCalib.as_u8() && is_v2_full_like => {
                match frame[4] {
                    HID_ACOUSTIC_SUBOP_LR_BALANCE => {
                        reply[3] = HID_LR_BALANCE_RSP_LEN;
                        reply[4] = HID_ACOUSTIC_SUBOP_LR_BALANCE;
                        reply[5..7].copy_from_slice(&st.lr_balance_left_steps.to_le_bytes());
                        reply[7..9].copy_from_slice(&st.lr_balance_right_steps.to_le_bytes());
                        st.hid_rx_queue.push_back(reply);
                    }
                    HID_ACOUSTIC_SUBOP_MONO_DOWNMIX => {
                        reply[3] = HID_MONO_DOWNMIX_RSP_LEN;
                        reply[4] = HID_ACOUSTIC_SUBOP_MONO_DOWNMIX;
                        reply[5] = u8::from(st.mono_downmix_enabled);
                        st.hid_rx_queue.push_back(reply);
                    }
                    _ => {}
                }
            }
            (HID_OP_WRITE, c) if c == HidCommand::AcousticCalib.as_u8() && is_v2_full_like => {
                match frame[4] {
                    HID_ACOUSTIC_SUBOP_LR_BALANCE if frame[3] >= 6 => {
                        let left_steps = u16::from_le_bytes([frame[5], frame[6]]);
                        let right_steps = u16::from_le_bytes([frame[7], frame[8]]);
                        if left_steps <= LR_BALANCE_MAX_STEPS && right_steps <= LR_BALANCE_MAX_STEPS
                        {
                            st.lr_balance_left_steps = left_steps;
                            st.lr_balance_right_steps = right_steps;
                        }
                    }
                    HID_ACOUSTIC_SUBOP_MONO_DOWNMIX if frame[3] >= 2 => {
                        st.mono_downmix_enabled = frame[5] != 0;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_lines)]
    fn handle_gaia_pdu(st: &mut MockState, pdu: &[u8]) {
        if st.ble_gaia_timeout {
            return;
        }
        if pdu.len() < GAIA_PDU_HEADER_LEN || pdu[0] != GAIA_VENDOR_HI || pdu[1] != GAIA_VENDOR_LO {
            return;
        }
        let is_v2_full_like = matches!(st.track, FirmwareTrack::V2Full | FirmwareTrack::V2Debug);
        match (pdu[2], pdu[3]) {
            // F0 CORE
            (f, gaia_ops::F0_GET_DEVICE_NAME) if f == GaiaFeature::Core.request_byte() => {
                let mut rsp = vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::Core.response_byte(),
                    gaia_ops::F0_GET_DEVICE_NAME,
                ];
                rsp.extend_from_slice(st.device_model_name.as_bytes());
                st.gaia_rx_queue.push_back(rsp);
            }
            (f, gaia_ops::F0_GET_FIRMWARE_VERSION) if f == GaiaFeature::Core.request_byte() => {
                let mut rsp = vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::Core.response_byte(),
                    gaia_ops::F0_GET_FIRMWARE_VERSION,
                ];
                rsp.extend_from_slice(st.firmware_version.as_bytes());
                st.gaia_rx_queue.push_back(rsp);
            }
            // F5 EQ
            (f, gaia_ops::F5_GET_EQ_PRESET) if f == GaiaFeature::Eq.request_byte() => {
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::Eq.response_byte(),
                    gaia_ops::F5_GET_EQ_PRESET,
                    st.eq_preset.as_u8(),
                ]);
            }
            (f, gaia_ops::F5_SET_EQ_PRESET)
                if f == GaiaFeature::Eq.request_byte() && pdu.len() >= 5 =>
            {
                if let Ok(preset) = EqPreset::try_from(pdu[4]) {
                    st.eq_preset = preset;
                }
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::Eq.response_byte(),
                    gaia_ops::F5_SET_EQ_PRESET,
                    0x01,
                ]);
            }
            // F23 InputSource (v2-lite / v2-full / v2-debug)
            (f, gaia_ops::F23_GET_INPUT_SOURCE)
                if f == GaiaFeature::AudioResource.request_byte()
                    && st.track != FirmwareTrack::Stock125 =>
            {
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::AudioResource.response_byte(),
                    gaia_ops::F23_GET_INPUT_SOURCE,
                    st.source.as_u8(),
                ]);
            }
            (f, gaia_ops::F23_SET_INPUT_SOURCE)
                if f == GaiaFeature::AudioResource.request_byte()
                    && st.track != FirmwareTrack::Stock125
                    && pdu.len() >= 5 =>
            {
                if let Ok(src) = InputSource::try_from(pdu[4]) {
                    st.source = src;
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::AudioResource.response_byte(),
                        gaia_ops::F23_SET_INPUT_SOURCE,
                        src.as_u8(),
                    ]);
                }
            }
            // F30 L/R Reverse
            (f, gaia_ops::F30_GET_LR_REVERSE) if f == GaiaFeature::LrReverse.request_byte() => {
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::LrReverse.response_byte(),
                    gaia_ops::F30_GET_LR_REVERSE,
                    GAIA_F30_STATUS_TAG,
                    u8::from(st.lr_reverse),
                ]);
            }
            (f, gaia_ops::F30_SET_LR_REVERSE)
                if f == GaiaFeature::LrReverse.request_byte() && pdu.len() >= 5 =>
            {
                st.lr_reverse = pdu[4] != 0;
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::LrReverse.response_byte(),
                    gaia_ops::F30_SET_LR_REVERSE,
                    GAIA_F30_STATUS_TAG,
                    u8::from(st.lr_reverse),
                ]);
            }
            // F31 Unified v2 (v2-full / v2-debug)
            (f, gaia_ops::F31_GET_AUTO_SLEEP)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                let tmo = st.sleep_timeout_sec.to_le_bytes();
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_GET_AUTO_SLEEP,
                    u8::from(st.auto_sleep_enabled),
                    tmo[0],
                    tmo[1],
                ]);
            }
            (f, gaia_ops::F31_SET_AUTO_SLEEP)
                if f == GaiaFeature::UnifiedV2.request_byte()
                    && is_v2_full_like
                    && pdu.len() >= 5 =>
            {
                st.auto_sleep_enabled = pdu[4] != 0;
                if pdu.len() >= 7 {
                    st.sleep_timeout_sec = u16::from_le_bytes([pdu[5], pdu[6]]);
                }
                let tmo = st.sleep_timeout_sec.to_le_bytes();
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_SET_AUTO_SLEEP,
                    u8::from(st.auto_sleep_enabled),
                    tmo[0],
                    tmo[1],
                ]);
            }
            (f, gaia_ops::F31_GET_MASTER_VOL)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_GET_MASTER_VOL,
                    st.master_volume,
                    u8::from(st.muted),
                    MASTER_VOL_MAX,
                ]);
            }
            (f, gaia_ops::F31_SET_MASTER_VOL)
                if f == GaiaFeature::UnifiedV2.request_byte()
                    && is_v2_full_like
                    && pdu.len() >= 5 =>
            {
                st.master_volume = pdu[4].min(MASTER_VOL_MAX);
                if pdu.len() >= 6 && pdu[5] != HID_MASTER_VOL_MUTE_UNCHANGED {
                    st.muted = pdu[5] != 0;
                }
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_SET_MASTER_VOL,
                    st.master_volume,
                    u8::from(st.muted),
                ]);
            }
            (f, gaia_ops::F31_GET_LED_CTRL)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_GET_LED_CTRL,
                    u8::from(st.led.custom_rgb_enabled),
                    st.led.brightness,
                    st.led.r,
                    st.led.g,
                    st.led.b,
                ]);
            }
            (f, gaia_ops::F31_SET_LED_CTRL)
                if f == GaiaFeature::UnifiedV2.request_byte()
                    && is_v2_full_like
                    && pdu.len() >= 9 =>
            {
                st.led.custom_rgb_enabled = pdu[4] != 0;
                st.led.brightness = pdu[5];
                st.led.r = pdu[6];
                st.led.g = pdu[7];
                st.led.b = pdu[8];
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_SET_LED_CTRL,
                    u8::from(st.led.custom_rgb_enabled),
                    st.led.brightness,
                    st.led.r,
                    st.led.g,
                    st.led.b,
                ]);
            }
            (f, gaia_ops::F31_GET_COMPACT_SNAPSHOT)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                let pg = st.pre_gain_60th.to_be_bytes();
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_GET_COMPACT_SNAPSHOT,
                    V2_SNAPSHOT_PAGE0_MAGIC,
                    Self::profile_id(st.track),
                    st.source.as_u8(),
                    st.source.internal_mode(),
                    st.master_volume,
                    u8::from(st.muted),
                    st.eq_preset.as_u8(),
                    pg[0],
                    pg[1],
                    u8::from(st.lr_reverse),
                    Self::compute_v2_flags(st),
                    st.led.brightness,
                    st.led.r,
                    st.led.g,
                    st.led.b,
                    COMPACT_LDAC_HIRES_BIT | SYS52_RATE_96K,
                ]);
            }
            (f, gaia_ops::F31_GET_BOOT_CONFIG)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_GET_BOOT_CONFIG,
                    st.boot_default_source
                        .map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8),
                    Self::compute_v2_flags(st),
                    u8::from(st.prompt_tone_muted),
                ]);
            }
            (f, gaia_ops::F31_SET_BOOT_CONFIG)
                if f == GaiaFeature::UnifiedV2.request_byte()
                    && is_v2_full_like
                    && pdu.len() >= 5 =>
            {
                st.boot_default_source = if pdu[4] == BOOT_SOURCE_FOLLOW_LAST {
                    None
                } else {
                    InputSource::try_from(pdu[4]).ok()
                };
                if pdu.len() >= 7 {
                    let mask = pdu[5];
                    let val = pdu[6];
                    if (mask & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0 {
                        st.boot_source_override = (val & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0;
                    }
                    if (mask & V2_FLAG_USB_KEEPALIVE) != 0 {
                        st.usb_keepalive_enabled = (val & V2_FLAG_USB_KEEPALIVE) != 0;
                    }
                    if (mask & V2_FLAG_PROMPT_TONE_MUTED) != 0 {
                        st.prompt_tone_muted = (val & V2_FLAG_PROMPT_TONE_MUTED) != 0;
                    }
                }
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_SET_BOOT_CONFIG,
                    st.boot_default_source
                        .map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8),
                    Self::compute_v2_flags(st),
                    u8::from(st.prompt_tone_muted),
                ]);
            }
            (f, gaia_ops::F31_GET_VU_TELEMETRY)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                let mut rsp = vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_GET_VU_TELEMETRY,
                ];
                rsp.extend_from_slice(&Self::encode_vu_v21_payload(st));
                st.gaia_rx_queue.push_back(rsp);
            }
            (f, gaia_ops::F31_BT_GAME_MODE)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                if pdu.len() >= 5 {
                    st.bt_game_mode = pdu[4] != 0;
                }
                let lat = Self::current_bt_latency_ms(st).to_le_bytes();
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_BT_GAME_MODE,
                    u8::from(st.bt_game_mode),
                    lat[0],
                    lat[1],
                ]);
            }
            (f, gaia_ops::F31_BT_ENTER_PAIRING)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                st.bt_pairing_trigger_count += 1;
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_BT_ENTER_PAIRING,
                    0x01,
                ]);
            }
            (f, gaia_ops::F31_BT_CLEAR_PDL)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                st.bt_pdl_clear_count += 1;
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_BT_CLEAR_PDL,
                    0x01,
                ]);
            }
            (f, gaia_ops::F31_BT_MULTIPOINT_LABS)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                if pdu.len() >= 6 {
                    let enable = pdu[4] != 0;
                    let force_disable_ldac = pdu[5] != 0;
                    if !enable || force_disable_ldac {
                        st.bt_multipoint_labs = enable;
                        if enable {
                            st.ldac_enabled = false;
                        }
                    }
                }
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_BT_MULTIPOINT_LABS,
                    u8::from(st.bt_multipoint_labs),
                    u8::from(!st.ldac_enabled),
                ]);
            }
            (f, gaia_ops::F31_ACOUSTIC_CAL)
                if f == GaiaFeature::UnifiedV2.request_byte()
                    && is_v2_full_like
                    && pdu.len() >= 5 =>
            {
                match pdu[4] {
                    HID_ACOUSTIC_SUBOP_LR_BALANCE => {
                        if pdu.len() >= 10 {
                            let l = u16::from_le_bytes([pdu[5], pdu[6]]);
                            let r = u16::from_le_bytes([pdu[7], pdu[8]]);
                            if l <= LR_BALANCE_MAX_STEPS && r <= LR_BALANCE_MAX_STEPS {
                                st.lr_balance_left_steps = l;
                                st.lr_balance_right_steps = r;
                            }
                        }
                        let l = st.lr_balance_left_steps.to_le_bytes();
                        let r = st.lr_balance_right_steps.to_le_bytes();
                        st.gaia_rx_queue.push_back(vec![
                            GAIA_VENDOR_HI,
                            GAIA_VENDOR_LO,
                            GaiaFeature::UnifiedV2.response_byte(),
                            gaia_ops::F31_ACOUSTIC_CAL,
                            HID_ACOUSTIC_SUBOP_LR_BALANCE,
                            l[0],
                            l[1],
                            r[0],
                            r[1],
                        ]);
                    }
                    HID_ACOUSTIC_SUBOP_MONO_DOWNMIX => {
                        if pdu.len() >= 6 {
                            st.mono_downmix_enabled = pdu[5] != 0;
                        }
                        st.gaia_rx_queue.push_back(vec![
                            GAIA_VENDOR_HI,
                            GAIA_VENDOR_LO,
                            GaiaFeature::UnifiedV2.response_byte(),
                            gaia_ops::F31_ACOUSTIC_CAL,
                            HID_ACOUSTIC_SUBOP_MONO_DOWNMIX,
                            u8::from(st.mono_downmix_enabled),
                        ]);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// 严格对齐实机 BLE `FF15` OTA 线协议：
    /// - Auth 无回复；
    /// - `91 00 01` → `91 00 01 40 00`；
    /// - 9 B Start `91 01 02 40 00 <token>` → 14 B `91 01 02 <cursor:u32> <512:u32> <peer_limit:u16> <ready=1>`；
    /// - 数据分片 `seq` 从 `2` 起按分片 `mod 256` 递增，每块 ACK 校验 `blk_seq = (block_idx + 2) & 0xFF`，终块回 `90 8B FF`。
    fn handle_ota_packet(st: &mut MockState, data: &[u8]) {
        if data == OTA_AUTH_HANDSHAKE {
            // 实机协议：Auth 仅解锁引擎，不回复任何 FF14 通知。
            st.ota_authed = true;
            st.ota_started = false;
            st.ota_expected_frag_seq = OTA_DATA_SEQ_START;
            st.ota_bytes_in_block = 0;
            st.ota_blocks_acked = 0;
            st.ota_commit_sent_at = None;
            return;
        }
        if !st.ota_authed || data.is_empty() {
            return;
        }
        if data == OTA_VERSION_QUERY {
            st.ota_rx_queue.push_back(OTA_VERSION_REPLY.to_vec());
            return;
        }
        if data.len() == OTA_START_REQ_LEN
            && data[0..OTA_START_PREFIX.len()] == OTA_START_PREFIX
            && data[3..5] == OTA_ENGINE_VERSION.to_le_bytes()
        {
            st.ota_started = true;
            st.ota_expected_frag_seq = OTA_DATA_SEQ_START;
            st.ota_bytes_in_block = 0;
            st.ota_blocks_acked = 0;
            let mut rsp = [0_u8; OTA_START_REPLY_LEN];
            rsp[0..OTA_START_PREFIX.len()].copy_from_slice(&OTA_START_PREFIX);
            rsp[3..7].copy_from_slice(&0_u32.to_le_bytes()); // cursor = 0
            #[allow(clippy::cast_possible_truncation)]
            rsp[7..11].copy_from_slice(&(FOT_BLOCK_SIZE as u32).to_le_bytes()); // block = 512
            rsp[11..13].copy_from_slice(&st.peer_ota_limit.to_le_bytes());
            rsp[13] = 1; // ready = 1
            st.ota_rx_queue.push_back(rsp.to_vec());
            return;
        }
        if !st.ota_started {
            return;
        }

        match data[0] {
            OTA_FRAG_FIRST_OPCODE if data.len() >= OTA_FRAG_FIRST_HDR_LEN => {
                let seq = data[1];
                if seq != st.ota_expected_frag_seq {
                    #[allow(clippy::cast_possible_truncation)]
                    let blk_seq =
                        ((st.ota_blocks_acked + usize::from(OTA_DATA_SEQ_START)) & 0xFF) as u8;
                    st.ota_rx_queue
                        .push_back(vec![OTA_ACK_OPCODE, blk_seq, MOCK_OTA_ERR_SEQUENCE]);
                    return;
                }
                st.ota_expected_frag_seq = st.ota_expected_frag_seq.wrapping_add(1);
                st.ota_bytes_in_block = data.len() - OTA_FRAG_FIRST_HDR_LEN;
                if st.ota_bytes_in_block >= FOT_BLOCK_SIZE {
                    Self::ack_ota_block(st);
                }
            }
            OTA_FRAG_CONT_OPCODE if data.len() >= OTA_FRAG_CONT_HDR_LEN => {
                let seq = data[1];
                if seq != st.ota_expected_frag_seq {
                    #[allow(clippy::cast_possible_truncation)]
                    let blk_seq =
                        ((st.ota_blocks_acked + usize::from(OTA_DATA_SEQ_START)) & 0xFF) as u8;
                    st.ota_rx_queue
                        .push_back(vec![OTA_ACK_OPCODE, blk_seq, MOCK_OTA_ERR_SEQUENCE]);
                    return;
                }
                st.ota_expected_frag_seq = st.ota_expected_frag_seq.wrapping_add(1);
                st.ota_bytes_in_block += data.len() - OTA_FRAG_CONT_HDR_LEN;
                if st.ota_bytes_in_block >= FOT_BLOCK_SIZE {
                    Self::ack_ota_block(st);
                }
            }
            _ => {}
        }
    }

    fn ack_ota_block(st: &mut MockState) {
        let block_idx = st.ota_blocks_acked;
        st.ota_bytes_in_block = 0;

        #[allow(clippy::cast_possible_truncation)]
        let default_blk_seq = ((block_idx + usize::from(OTA_DATA_SEQ_START)) & 0xFF) as u8;
        let blk_seq = st
            .ota_wrong_seq_injections
            .remove(&block_idx)
            .unwrap_or(default_blk_seq);

        if let Some(err_code) = st.ota_error_injections.remove(&block_idx) {
            st.ota_rx_queue
                .push_back(vec![OTA_ACK_OPCODE, blk_seq, err_code]);
            return;
        }

        st.ota_blocks_acked += 1;
        if st.ota_blocks_acked >= st.ota_total_blocks {
            st.ota_commit_sent_at = Some(Instant::now());
            if blk_seq == OTA_FINAL_COMMIT_ACK[1] {
                st.ota_rx_queue.push_back(OTA_FINAL_COMMIT_ACK.to_vec());
            } else {
                st.ota_rx_queue
                    .push_back(vec![OTA_ACK_OPCODE, blk_seq, OTA_STATUS_FINAL_COMMIT]);
            }
        } else {
            st.ota_rx_queue
                .push_back(vec![OTA_ACK_OPCODE, blk_seq, OTA_STATUS_OK]);
        }
    }
}

impl HidTransport for InMemoryMockTransport {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if frame[1] == HID_OP_WRITE
                && frame[2] == HidCommand::PeqBand.as_u8()
                && st.fail_peq_band_write == Some(frame[5])
            {
                return Err(TransportError::Timeout {
                    timeout_ms: MOCK_HID_TIMEOUT_MS,
                });
            }
            st.hid_tx_log.push(*frame);
            Self::handle_hid_frame(&mut st, frame);
            Ok(())
        })
    }

    fn read_report(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
        Box::pin(async move {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Ok(st.hid_rx_queue.pop_front())
        })
    }

    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        self.hid_identity.as_ref()
    }
}

impl GaiaTransport for InMemoryMockTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !st.ble_connected {
                return Err(TransportError::Disconnected);
            }
            st.gaia_tx_log.push(pdu.to_vec());
            Self::handle_gaia_pdu(&mut st, pdu);
            Ok(())
        })
    }

    fn read_gaia_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !st.ble_connected {
                return Err(TransportError::Disconnected);
            }
            Ok(st.gaia_rx_queue.pop_front())
        })
    }

    fn max_rx_payload_len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .gaia_max_rx_len
    }

    fn negotiated_mtu(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .negotiated_mtu
    }

    fn is_connected(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ble_connected
    }
}

impl BleTransport for InMemoryMockTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        <Self as GaiaTransport>::write_gaia(self, pdu)
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        <Self as GaiaTransport>::read_gaia_notification(self, timeout_ms)
    }

    fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !st.ble_connected {
                return Err(TransportError::Disconnected);
            }
            st.ota_tx_log.push(data.to_vec());
            Self::handle_ota_packet(&mut st, data);
            Ok(())
        })
    }

    fn read_ota_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !st.ble_connected {
                return Err(TransportError::Disconnected);
            }
            Ok(st.ota_rx_queue.pop_front())
        })
    }

    fn identity(&self) -> Option<&BleDeviceIdentity> {
        self.ble_identity.as_ref()
    }

    fn negotiated_mtu(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .negotiated_mtu
    }

    fn is_connected(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ble_connected
    }

    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        Box::pin(async move {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.ble_connected = false;
            st.ble_disconnected_at = Some(Instant::now());
            Ok(())
        })
    }
}
