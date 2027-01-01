//! 同时实现 `HidTransport`、`BleTransport` 与 `GaiaTransport` 的确定性内存仿真传输层（`mock` feature）。
//!
//! 精确模拟 `Stock125` / `V2Lite` / `V2Full` / `V2Debug` 四档固件行为、实机 BLE `FF15` OTA 状态机
//! 与多种故障注入（低 MTU、错误码、错序 ACK、`WebHID` 串包、PEQ 写入中途失败、无身份拒绝）。

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

use mm3a_protocol::constants::{
    ACM8625S_ADDR_MASTER_RIGHT, ACM8625S_ADDR_SLAVE_LEFT, ACM8625S_MAX_IO_LEN, ACM8625S_MAX_PAGE,
    BLE_ATT_ERR_INSUFFICIENT_AUTH, BLE_ATT_HEADER_LEN, BLE_DEFAULT_MTU, BLE_GAIA_MAX_RX_LEN,
    BOOT_SOURCE_FOLLOW_LAST, COMPACT_CAP_PEQ_18BAND, COMPACT_LDAC_HIRES_BIT, FOT_BLOCK_SIZE,
    FOT_BLOCKS, GAIA_ERR_INVALID_PARAMETER, GAIA_F30_STATUS_TAG, GAIA_OP_ERROR_BIT,
    GAIA_PDU_HEADER_LEN, GAIA_SERVICE_UUID, GAIA_VENDOR_ID, HID_ACOUSTIC_SUBOP_LR_BALANCE,
    HID_ACOUSTIC_SUBOP_MONO_DOWNMIX, HID_BOOT_CONFIG_RSP_LEN, HID_BT_CTRL_GAME_MODE_RSP_LEN,
    HID_BT_CTRL_MULTIPOINT_RSP_LEN, HID_BT_CTRL_SUBOP_CLEAR_PDL, HID_BT_CTRL_SUBOP_ENTER_PAIRING,
    HID_BT_CTRL_SUBOP_GAME_MODE, HID_BT_CTRL_SUBOP_MULTIPOINT_LABS, HID_CAP_PEQ_18BAND,
    HID_DEBUG_AGENT_ARM_RSP_LEN, HID_DEBUG_AGENT_RING_LOG_LEN, HID_DEBUG_AGENT_RING_LOG_RSP_LEN,
    HID_DEBUG_AGENT_SUBOP_ARM, HID_DEBUG_AGENT_SUBOP_RAM_PEEK, HID_DEBUG_AGENT_SUBOP_RING_LOG,
    HID_DEBUG_SUBOP_ACM_I2C_READ, HID_DEBUG_SUBOP_ACM_I2C_WRITE, HID_HEADER_LEN,
    HID_LED_CTRL_RSP_LEN, HID_LR_BALANCE_RSP_LEN, HID_MASTER_VOL_RSP_LEN, HID_MAX_PAYLOAD_LEN,
    HID_MONO_DOWNMIX_RSP_LEN, HID_OFF_TIMER_V2_RSP_LEN, HID_OP_READ, HID_OP_WRITE,
    HID_PEQ_BAND_PAYLOAD_LEN, HID_PRE_GAIN_RSP_LEN, HID_REPORT_ID, HID_REPORT_LEN,
    HID_SLEEP_TIMEOUT_RSP_LEN, HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU,
    HID_SNAPSHOT_PAYLOAD_LEN, HID_VU_TELEMETRY_V21_RSP_LEN, LR_BALANCE_MAX_STEPS, MASTER_VOL_MAX,
    OTA_ACK_OPCODE, OTA_AUTH_HANDSHAKE, OTA_DATA_SEQ_START, OTA_ENGINE_VERSION,
    OTA_FINAL_COMMIT_ACK, OTA_FRAG_CONT_HDR_LEN, OTA_FRAG_CONT_OPCODE, OTA_FRAG_FIRST_HDR_LEN,
    OTA_FRAG_FIRST_OPCODE, OTA_MAX_ATT_PAYLOAD, OTA_SERVICE_UUID, OTA_START_PREFIX,
    OTA_START_REPLY_LEN, OTA_START_REQ_LEN, OTA_STATUS_FINAL_COMMIT, OTA_STATUS_OK,
    OTA_VERSION_QUERY, OTA_VERSION_REPLY, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX, PEQ_BAND_MAX_INDEX,
    PEQ_BAND_MAX_INDEX_EXT, Q12_SCALE_F64, Q88_SCALE_F32, Q88_SCALE_F64, SIXTIETH_DB_SCALE_F64,
    SLEEP_TIMEOUT_MAX_SEC, SLEEP_TIMEOUT_MIN_SEC, STOCK_OFF_TIMER_DISABLED_BUG, SYS52_RATE_96K,
    USB_PID, USB_VID, V2_DBG_EVT_ARM, V2_DBG_EVT_DISARM, V2_DBG_EVT_I2C_BLOCK, V2_DBG_EVT_I2C_NACK,
    V2_DBG_EVT_I2C_READ, V2_DBG_EVT_I2C_WRITE, V2_DBG_EVT_PEEK, V2_PROFILE_ID_DEBUG,
    V2_PROFILE_ID_FULL, V2_PROFILE_ID_LITE, V2_SNAPSHOT_PAGE0_MAGIC, V2_SNAPSHOT_PAGE1_MAGIC,
};
use mm3a_protocol::{
    EqPreset, FilterType, FirmwareTrack, GaiaFeature, HidCommand, InputSource, LedConfig, LedMode,
    MuteAction, PeqBand, PersistenceMode, V2_EXT_FLAG_BT_GAME_MODE, V2_EXT_FLAG_MULTIPOINT_LABS,
    V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LED_CUSTOM_RGB,
    V2_FLAG_LED_MODE_MASK, V2_FLAG_LED_VU_RHYTHM, V2_FLAG_LR_REVERSE, V2_FLAG_PROMPT_TONE_MUTED,
    V2_FLAG_USB_KEEPALIVE, V2_FLAG_VALID_MASK, V2NvramConfig, V2NvramExtConfig, VolumeCommand,
    encode_pre_gain_sixtieth_strict, gaia, gaia_ops, hid, q88_to_sixtieth_db, sixtieth_db_to_q88,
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
    /// 当前内部硬件模式值（如 USB 激活态 `MODE 6` vs 挂起态 `MODE 19`），用于对齐 `F23 SET` 同源幂等守卫。
    internal_mode: u8,
    master_volume: u8,
    muted: bool,
    eq_preset: EqPreset,
    pre_gain_60th: i16,
    lr_reverse: bool,
    auto_sleep_enabled: bool,
    sleep_timeout_sec: u16,
    off_timer_enabled: bool,
    off_timer_minutes: u8,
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
    nvram_cfg: V2NvramConfig,
    nvram_ext: V2NvramExtConfig,
    /// 模拟原厂 NVRAM Page 0 `0x04` 独立持久主音量（静音态与单声道绝不持久化）。
    nvram_master_vol: Option<u8>,
    nvram_write_count: u32,
    debug_armed: bool,
    debug_ring_head: u8,
    debug_ring_log: [u8; HID_DEBUG_AGENT_RING_LOG_LEN],
    acm_i2c_regs: BTreeMap<(u8, u8, u8), u8>,
    acm_i2c_nack_injections: BTreeSet<(u8, u8, u8)>,
    acm_i2c_guard_block_injections: BTreeSet<(u8, u8, u8)>,
    gaia_error_injections: BTreeMap<(u8, u8), u8>,
    peq_bands: [PeqBand; PEQ_BAND_COUNT_MAX],
    nvram_peq_bands: [PeqBand; PEQ_BAND_COUNT_MAX],
    legacy_8band_v2full: bool,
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
        let peq_bands: [PeqBand; PEQ_BAND_COUNT_MAX] = std::array::from_fn(|i| {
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
                internal_mode: InputSource::Usb.internal_mode(),
                master_volume: 10,
                muted: false,
                eq_preset: EqPreset::Monitor,
                pre_gain_60th: 0,
                lr_reverse: false,
                auto_sleep_enabled: false,
                sleep_timeout_sec: 0,
                off_timer_enabled: false,
                off_timer_minutes: 0,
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
                nvram_cfg: V2NvramConfig::default(),
                nvram_ext: V2NvramExtConfig::default(),
                nvram_master_vol: None,
                nvram_write_count: 0,
                debug_armed: false,
                debug_ring_head: 0,
                debug_ring_log: [0; HID_DEBUG_AGENT_RING_LOG_LEN],
                acm_i2c_regs: BTreeMap::new(),
                acm_i2c_nack_injections: BTreeSet::new(),
                acm_i2c_guard_block_injections: BTreeSet::new(),
                gaia_error_injections: BTreeMap::new(),
                peq_bands,
                nvram_peq_bands: peq_bands,
                legacy_8band_v2full: false,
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

    /// 模拟尚未包含 18 段扩展能力位的旧版 `v2-full` 固件（`HID 0x26 page=1 p[11]==0` 且 `F31 op 0x07 bit4==0`）。
    #[must_use]
    pub fn with_legacy_8band_v2full(self, legacy: bool) -> Self {
        {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.legacy_8band_v2full = legacy;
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

    pub fn nvram_cfg(&self) -> V2NvramConfig {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .nvram_cfg
    }

    pub fn nvram_ext(&self) -> V2NvramExtConfig {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .nvram_ext
    }

    pub fn nvram_master_vol(&self) -> Option<u8> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .nvram_master_vol
    }

    pub fn off_timer(&self) -> (bool, u8) {
        let st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (st.off_timer_enabled, st.off_timer_minutes)
    }

    pub fn debug_ring_log(&self) -> (u8, [u8; HID_DEBUG_AGENT_RING_LOG_LEN]) {
        let st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (st.debug_ring_head, st.debug_ring_log)
    }

    /// 供单测注入 `ACM8625S` I2C 写入 NACK（固件 `C10` 推入 `0xDE`）。
    pub fn inject_acm_i2c_nack(&self, chip: u8, page: u8, reg: u8) {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .acm_i2c_nack_injections
            .insert((chip, page, reg));
    }

    /// 供单测注入 `ACM8625S` 固件护栏拦截（固件 `C10` 推入 `0xDF`）。
    pub fn inject_acm_i2c_guard_block(&self, chip: u8, page: u8, reg: u8) {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .acm_i2c_guard_block_injections
            .insert((chip, page, reg));
    }

    /// 供单测注入指定 `(feature_req_byte, op)` 的 GAIA 错误回包（`op | 0x80`, `status_code`）。
    pub fn inject_gaia_error(&self, feature_req_byte: u8, op: u8, status_code: u8) {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .gaia_error_injections
            .insert((feature_req_byte, op), status_code);
    }

    /// 供单测直接设定当前输入源（同步刷新默认 `internal_mode`，用于验证 Guard v2 在蓝牙态 vs 非蓝牙背景态行为）。
    pub fn set_input_source_for_test(&self, source: InputSource) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.source = source;
        st.internal_mode = source.internal_mode();
    }

    /// 供单测直接设定当前输入源与精确内部 `MODE`（如 USB `MODE 6` vs `MODE 19`），用于验证 `F23 SET` 同源幂等守卫。
    pub fn set_input_source_and_mode_for_test(&self, source: InputSource, internal_mode: u8) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.source = source;
        st.internal_mode = internal_mode;
    }

    /// 返回当前模拟设备的内部 `MODE` 字节（`SYS 0x4E4C0`）。
    pub fn internal_mode(&self) -> u8 {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .internal_mode
    }

    /// 供单测向 5 字节环形日志推入自定义事件码。
    pub fn push_debug_ring_event_for_test(&self, evt: u8) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Self::push_debug_ring_event(&mut st, evt);
    }

    pub fn nvram_write_count(&self) -> u32 {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .nvram_write_count
    }

    pub fn debug_agent_armed(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .debug_armed
    }

    /// 供单测直接设定模拟设备的 LDAC 开关与底层状态（不触发额外帧日志）。
    pub fn set_ldac_enabled_for_test(&self, enabled: bool) {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ldac_enabled = enabled;
    }

    /// 模拟断电重启：从 `nvram_cfg` / `nvram_ext` / `nvram_master_vol`（原厂 Page 0 `0x04`）恢复持久化设置，
    /// 恒清零 `muted`、`mono_downmix`、`off_timer` 与 `debug_armed` 等易失 RAM 状态。
    pub fn simulate_reboot(&self) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.lr_reverse = st.nvram_cfg.lr_reverse();
        st.auto_sleep_enabled = st.nvram_cfg.auto_sleep_enabled();
        st.sleep_timeout_sec = st.nvram_cfg.sleep_timeout_sec;
        let led_mode = st.nvram_cfg.led_mode().unwrap_or(LedMode::Stock);
        st.led = LedConfig::from_mode(
            led_mode,
            st.nvram_cfg.led_brightness,
            st.nvram_cfg.custom_rgb,
            true,
        );
        st.boot_default_source = st.nvram_cfg.boot_default_source;
        st.boot_source_override = st.nvram_cfg.boot_source_override();
        st.usb_keepalive_enabled = st.nvram_cfg.usb_keepalive_enabled();
        st.prompt_tone_muted = st.nvram_cfg.prompt_tone_muted();

        st.bt_game_mode = st.nvram_ext.bt_game_mode();
        st.bt_multipoint_labs = st.nvram_ext.multipoint_labs();
        if st.bt_multipoint_labs {
            st.ldac_enabled = false;
        }
        st.lr_balance_left_steps = st.nvram_ext.left_trim_steps;
        st.lr_balance_right_steps = st.nvram_ext.right_trim_steps;
        // 固件将持久主音量写入原厂 Page 0 0x04，静音态与单声道绝不持久化。
        st.master_volume = st.nvram_master_vol.unwrap_or(10);
        st.muted = false;
        st.peq_bands = st.nvram_peq_bands;
        // 易失控制块与纯 RAM 倒计时关机开机自动清零。
        st.mono_downmix_enabled = false;
        st.off_timer_enabled = false;
        st.off_timer_minutes = 0;
        st.debug_armed = false;
        st.debug_ring_head = 0;
        st.debug_ring_log = [0; HID_DEBUG_AGENT_RING_LOG_LEN];
    }

    fn push_debug_ring_event(st: &mut MockState, evt: u8) {
        let head = usize::from(st.debug_ring_head) % HID_DEBUG_AGENT_RING_LOG_LEN;
        st.debug_ring_log[head] = evt;
        #[allow(clippy::cast_possible_truncation)]
        {
            st.debug_ring_head = ((head + 1) % HID_DEBUG_AGENT_RING_LOG_LEN) as u8;
        }
    }

    /// 模拟固件 `C10` ACM8625S I2C 写护栏（全量硬拦截规则）。
    fn c10_firmware_acm_write_allowed(chip_addr: u8, page: u8, reg: u8, data: &[u8]) -> bool {
        let valid_chip =
            chip_addr == ACM8625S_ADDR_MASTER_RIGHT || chip_addr == ACM8625S_ADDR_SLAVE_LEFT;
        let len = data.len();
        if !valid_chip
            || page > ACM8625S_MAX_PAGE
            || !(1..=ACM8625S_MAX_IO_LEN).contains(&len)
            || usize::from(reg) + len > 256
        {
            return false;
        }
        // 0) 永久禁止写入所有页的全局页切换寄存器 reg == 0x00（防跨页突发写绕过）
        if reg == 0x00 {
            return false;
        }
        let start = usize::from(reg);
        let end = start + len;
        // 1) 整页封锁 Page 0x05..=0x09 (保护 DRC 与 2.5 kHz 分频 Biquad)
        if (0x05..=0x09).contains(&page) {
            return false;
        }
        // 2) 封锁其余末级保护 DRC/AGL 区间（P04:0x8C..0xFF, P0A:0x00..0x77, P0C:0xD4..0xFF, P0D, P0E:0x00..0x27）
        if (page == 0x04 && end > 0x8C)
            || (page == 0x0A && start <= 0x77)
            || (page == 0x0C && end > 0xD4)
            || page == 0x0D
            || (page == 0x0E && start <= 0x27)
        {
            return false;
        }
        // 3) 禁止写 Page 0x01:0x02 (Biquad 写锁存)
        if page == 0x01 && start <= 0x02 && end > 0x02 {
            return false;
        }
        // 4) Page 0x00: 禁止写 0xFC..=0xFE 解锁密钥；禁止 0x0F/0x10 > 0xCF
        if page == 0x00 {
            if start < 0xFF && end > 0xFC {
                return false;
            }
            for (i, &val) in data.iter().enumerate() {
                let r = start + i;
                if (r == 0x0F || r == 0x10) && val > 0xCF {
                    return false;
                }
            }
        }
        // 5) Page 0x04: 禁止 0x20..=0x2F 局部写（仅允许完整 16 B 原子写）
        if page == 0x04 && start < 0x30 && end > 0x20 && !(reg == 0x20 && len == 16) {
            return false;
        }
        // 6) Page 0x04:0x7C..=0x83 声道数字平衡仅允许原子 8 B 等幅且 <= 0.00 dB (0x00800000)
        if page == 0x04 && start < 0x84 && end > 0x7C {
            if reg != 0x7C || len != 8 {
                return false;
            }
            let ch1 = i32::from_be_bytes([data[0], data[1], data[2], data[3]]);
            let ch2 = i32::from_be_bytes([data[4], data[5], data[6], data[7]]);
            if ch1 < 0 || ch2 < 0 || ch1 != ch2 || ch1 > 0x0080_0000 {
                return false;
            }
        }
        true
    }

    /// 模拟 `module_c_gaia_f31.S::v2_apply_boot`（自动联动 `V2_FLAG_BOOT_OVR`、全 7 位 `0x7F` 掩码与 `0x44` 互斥零副作用拒收）。
    fn apply_boot_config(st: &mut MockState, payload: &[u8]) -> bool {
        if payload.is_empty() {
            return false;
        }
        let raw_src = payload[0];
        let parsed_src = if raw_src == BOOT_SOURCE_FOLLOW_LAST {
            None
        } else {
            let Ok(src) = InputSource::try_from(raw_src) else {
                return false;
            };
            Some(src)
        };
        let persist = if payload.len() >= 4 {
            if payload[3] > 1 {
                return false;
            }
            payload[3] != 0
        } else {
            true
        };
        let mut flags = Self::compute_v2_flags(st);
        // 先根据 boot_src != 0xFF 自动联动 bit4，再按 mask & 0x7F 计算新 flags，最后核验互斥不变式
        flags &= !V2_FLAG_BOOT_SOURCE_OVERRIDE;
        if parsed_src.is_some() {
            flags |= V2_FLAG_BOOT_SOURCE_OVERRIDE;
        }
        if payload.len() >= 3 {
            let mask = payload[1];
            let val = payload[2];
            // 对齐固件 v2_apply_boot：保留位 bit7 (0x80) 在写 RAM/NVRAM 前零副作用拒收。
            if ((mask | val) & !V2_FLAG_VALID_MASK) != 0 {
                return false;
            }
            flags = (flags & !mask) | (val & mask);
        }
        if (flags & V2_FLAG_LED_MODE_MASK) == V2_FLAG_LED_MODE_MASK {
            return false;
        }
        let Ok(led_mode) = LedMode::from_v2_flags(flags) else {
            return false;
        };
        st.boot_default_source = parsed_src;
        st.lr_reverse = (flags & V2_FLAG_LR_REVERSE) != 0;
        st.auto_sleep_enabled = (flags & V2_FLAG_AUTO_SLEEP) != 0;
        st.led.mode = led_mode;
        st.led.custom_rgb_enabled = matches!(led_mode, LedMode::CustomRgb);
        st.prompt_tone_muted = (flags & V2_FLAG_PROMPT_TONE_MUTED) != 0;
        st.boot_source_override = (flags & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0;
        st.usb_keepalive_enabled = (flags & V2_FLAG_USB_KEEPALIVE) != 0;
        if persist {
            Self::persist_nvram_cfg(st);
        }
        true
    }

    fn apply_led_payload(st: &mut MockState, payload: &[u8]) -> bool {
        if payload.len() < 2 {
            return false;
        }
        let Ok(mode) = LedMode::try_from(payload[0]) else {
            return false;
        };
        let persist = if payload.len() >= 6 {
            if payload[5] > 1 {
                return false;
            }
            payload[5] != 0
        } else {
            true
        };
        st.led.mode = mode;
        st.led.custom_rgb_enabled = matches!(mode, LedMode::CustomRgb);
        st.led.brightness = payload[1];
        if payload.len() >= 5 {
            st.led.r = payload[2];
            st.led.g = payload[3];
            st.led.b = payload[4];
        }
        if persist {
            Self::persist_nvram_cfg(st);
        }
        true
    }

    fn persist_nvram_cfg(st: &mut MockState) {
        st.nvram_cfg.flags = Self::compute_v2_flags(st);
        st.nvram_cfg.sleep_timeout_sec = st.sleep_timeout_sec;
        st.nvram_cfg.led_brightness = st.led.brightness;
        st.nvram_cfg.custom_rgb = [st.led.r, st.led.g, st.led.b];
        st.nvram_cfg.boot_default_source = st.boot_default_source;
        st.nvram_write_count = st.nvram_write_count.saturating_add(1);
    }

    fn set_ext_flag(ext: &mut V2NvramExtConfig, bit: u8, enabled: bool) {
        if enabled {
            ext.ext_flags |= bit;
        } else {
            ext.ext_flags &= !bit;
        }
    }

    fn apply_mute_action(st: &mut MockState, action: MuteAction) {
        match action {
            MuteAction::Unmute => st.muted = false,
            MuteAction::Mute => st.muted = true,
            MuteAction::Toggle => st.muted = !st.muted,
            MuteAction::Unchanged => {}
        }
    }

    fn apply_volume_payload(st: &mut MockState, payload: &[u8]) -> bool {
        let Ok(cmd) = hid::decode_volume_command_payload(payload) else {
            return false;
        };
        match cmd {
            VolumeCommand::Absolute {
                level,
                mute,
                persistence,
            } => {
                st.master_volume = level.min(MASTER_VOL_MAX);
                Self::apply_mute_action(st, mute);
                if persistence == PersistenceMode::Persistent {
                    // 协议契约：仅将 1 B 主音量写入原厂 Page 0 0x04，绝不持久化静音态。
                    st.nvram_master_vol = Some(st.master_volume);
                    st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                }
            }
            VolumeCommand::RelativeStep {
                delta,
                unmute_on_up,
            } => {
                let next = (i16::from(st.master_volume) + i16::from(delta))
                    .clamp(0, i16::from(MASTER_VOL_MAX));
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    st.master_volume = next as u8;
                }
                if delta > 0 && unmute_on_up {
                    st.muted = false;
                }
            }
            VolumeCommand::MuteOnly(action) => {
                Self::apply_mute_action(st, action);
            }
        }
        true
    }

    /// 按 `module_debug.S` 白名单窗口构建模拟硬件 RAM 字节镜像。
    fn read_mock_ram_bytes(st: &MockState, addr: u32, len: u8) -> Option<Vec<u8>> {
        if !hid::is_whitelisted_debug_ram_window(addr, len) {
            return None;
        }
        let n = usize::from(len);
        let mut out = vec![0_u8; n];

        let cfg_ram = V2NvramConfig {
            flags: Self::compute_v2_flags(st),
            sleep_timeout_sec: st.sleep_timeout_sec,
            led_brightness: st.led.brightness,
            custom_rgb: [st.led.r, st.led.g, st.led.b],
            boot_default_source: st.boot_default_source,
            ..V2NvramConfig::default()
        }
        .encode()
        .unwrap_or([0_u8; 16]);

        let mut r1_block = [0_u8; 32];
        r1_block[0..16].copy_from_slice(&cfg_ram);
        // 0x2BBF1 = V2_VOL_EXT_FLAGS_OFF (bit0=multipoint, bit1=bt_game)，对齐 v2_common.inc。
        r1_block[17] = st.nvram_ext.ext_flags;
        r1_block[18] = V2_SNAPSHOT_PAGE0_MAGIC;
        r1_block[19] = Self::profile_id(st.track);
        r1_block[20] = u8::from(st.debug_armed);
        r1_block[21] = u8::from(st.mono_downmix_enabled);
        r1_block[22..24].copy_from_slice(&st.lr_balance_left_steps.to_le_bytes());
        r1_block[24..26].copy_from_slice(&st.lr_balance_right_steps.to_le_bytes());
        r1_block[26] = st.debug_ring_head;
        r1_block[27..32].copy_from_slice(&st.debug_ring_log);

        let mut sys_block = [0_u8; 256];
        sys_block[0x00] = st.internal_mode; // 0x4E4C0 MODE
        sys_block[0x31] = st.master_volume; // 0x4E4F1 master_volume
        sys_block[0x34] = st.eq_preset.as_u8(); // 0x4E4F4 EQ_ACTIVE
        sys_block[0x7B] = u8::from(st.ldac_enabled); // 0x4E53B LDAC
        sys_block[0x7E] = SYS52_RATE_96K; // 0x4E53E sample_rate
        sys_block[0x87] = 2; // 0x4E547 led_state
        sys_block[0x8C] = u8::from(st.prompt_tone_muted); // 0x4E54C prompt_mute
        sys_block[0x91] = u8::from(st.lr_reverse); // 0x4E551 lr_reverse
        sys_block[0x97] = st.source.as_u8(); // 0x4E557 SOURCE
        sys_block[0x9A] = 1; // 0x4E55A awake
        sys_block[0xAD] = u8::from(st.muted); // 0x4E56D spk_mute

        let mut vu_block = [0_u8; 0x2C0];
        // 0x14366 - 0x14240 = 0x126
        vu_block[0x126..0x128].copy_from_slice(&8_192_u16.to_le_bytes());
        vu_block[0x128..0x12A].copy_from_slice(&8_704_u16.to_le_bytes());
        vu_block[0x12A..0x12C].copy_from_slice(&9_216_u16.to_le_bytes());

        let mut bt_block = [0_u8; 256];
        // 0x41770..0x41780: BT 延迟与遥测区
        let lat = Self::current_bt_latency_ms(st).to_le_bytes();
        bt_block[0x74..0x76].copy_from_slice(&lat);
        bt_block[0x76] = if st.ldac_enabled {
            MOCK_BT_CODEC_LDAC_SEID
        } else {
            MOCK_BT_CODEC_AAC_SEID
        };
        bt_block[0x77] = u8::from(st.bt_game_mode);

        for (i, slot) in out.iter_mut().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let cur = addr + i as u32;
            *slot = if (0x0002_BBE0..0x0002_BC00).contains(&cur) {
                r1_block[(cur - 0x0002_BBE0) as usize]
            } else if (0x0004_E4C0..0x0004_E5C0).contains(&cur) {
                sys_block[(cur - 0x0004_E4C0) as usize]
            } else if (0x0001_4240..0x0001_4500).contains(&cur) {
                vu_block[(cur - 0x0001_4240) as usize]
            } else if (0x0004_1700..0x0004_1800).contains(&cur) {
                bt_block[(cur - 0x0004_1700) as usize]
            } else {
                0
            };
        }
        Some(out)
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
        match st.led.effective_mode() {
            LedMode::Stock => {}
            LedMode::CustomRgb => flags |= V2_FLAG_LED_CUSTOM_RGB,
            LedMode::VuRhythm => flags |= V2_FLAG_LED_VU_RHYTHM,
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
        let max_peq_bands = if is_v2_full_like && !st.legacy_8band_v2full {
            PEQ_BAND_COUNT_MAX
        } else {
            PEQ_BAND_COUNT
        };

        match (op, cmd) {
            (HID_OP_WRITE, c) if c == HidCommand::EqSaveFlash.as_u8() => {
                if st.track != FirmwareTrack::Stock125 {
                    st.nvram_peq_bands = st.peq_bands;
                    st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                }
            }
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
            (HID_OP_READ, c) if c == HidCommand::PeqBand.as_u8() => {
                let idx = usize::from(frame[5]);
                if frame[3] == 2 && idx < max_peq_bands {
                    let band = st.peq_bands[idx];
                    reply[3] = HID_PEQ_BAND_PAYLOAD_LEN;
                    reply[4] = 0x00;
                    reply[5] = band.index;
                    reply[6] = 0x00;
                    reply[7] = 0x00;
                    reply[8..10].copy_from_slice(&band.freq_hz.to_le_bytes());
                    #[allow(clippy::cast_possible_truncation)]
                    let q_q8 = (f64::from(band.q) * Q88_SCALE_F64).round() as i16;
                    #[allow(clippy::cast_possible_truncation)]
                    let g_q8 = (f64::from(band.gain_db) * Q88_SCALE_F64).round() as i16;
                    reply[10..12].copy_from_slice(&q_q8.to_le_bytes());
                    reply[12..14].copy_from_slice(&g_q8.to_le_bytes());
                    reply[14] = band.filter_type.as_u8();
                    st.hid_rx_queue.push_back(reply);
                }
            }
            (HID_OP_WRITE, c) if c == HidCommand::PeqBand.as_u8() => {
                let idx = usize::from(frame[5]);
                if frame[3] == HID_PEQ_BAND_PAYLOAD_LEN && frame[6] <= 1 && idx < max_peq_bands {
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
                let len = usize::from(frame[3]).min(HID_MAX_PAYLOAD_LEN);
                Self::apply_volume_payload(st, &frame[HID_HEADER_LEN..HID_HEADER_LEN + len]);
            }
            (HID_OP_READ, c) if c == HidCommand::LedCtrl.as_u8() && is_v2_full_like => {
                reply[3] = HID_LED_CTRL_RSP_LEN;
                reply[4] = st.led.effective_mode().as_u8();
                reply[5] = st.led.brightness;
                reply[6] = st.led.r;
                reply[7] = st.led.g;
                reply[8] = st.led.b;
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::LedCtrl.as_u8() && is_v2_full_like => {
                let len = usize::from(frame[3]).min(HID_MAX_PAYLOAD_LEN);
                let _ = Self::apply_led_payload(st, &frame[HID_HEADER_LEN..HID_HEADER_LEN + len]);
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
                let len = usize::from(frame[3]).min(HID_MAX_PAYLOAD_LEN);
                let _ = Self::apply_boot_config(st, &frame[HID_HEADER_LEN..HID_HEADER_LEN + len]);
            }
            (HID_OP_READ, c) if c == HidCommand::SleepTimeout.as_u8() && is_v2_full_like => {
                reply[3] = HID_SLEEP_TIMEOUT_RSP_LEN;
                reply[4] = u8::from(st.auto_sleep_enabled);
                reply[5..7].copy_from_slice(&st.sleep_timeout_sec.to_le_bytes());
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::SleepTimeout.as_u8() && is_v2_full_like => {
                st.sleep_timeout_sec = u16::from_le_bytes([frame[4], frame[5]]);
                let persist = frame[3] < 3 || frame[6] != 0;
                if persist {
                    Self::persist_nvram_cfg(st);
                }
            }
            (HID_OP_READ, c) if c == HidCommand::LrReverse.as_u8() => {
                reply[3] = u8::from(st.track != FirmwareTrack::Stock125);
                reply[4] = u8::from(st.lr_reverse);
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::LrReverse.as_u8() => {
                st.lr_reverse = frame[4] != 0;
                // 固件契约：v2-lite 仅实现持久写（忽略第 2 字节 persist），v2-full+ 支持 persist=0/1。
                let persist = st.track == FirmwareTrack::V2Lite || frame[3] < 2 || frame[5] != 0;
                if persist && st.track != FirmwareTrack::Stock125 {
                    Self::persist_nvram_cfg(st);
                }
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
                    let persist = frame[3] < 2 || frame[5] != 0;
                    if persist {
                        Self::persist_nvram_cfg(st);
                    }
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
                    && src != st.source
                {
                    st.source = src;
                    st.internal_mode = src.internal_mode();
                }
            }
            (HID_OP_READ, c) if c == HidCommand::OffTimer.as_u8() => {
                if is_v2_full_like {
                    reply[3] = HID_OFF_TIMER_V2_RSP_LEN;
                    reply[4] = u8::from(st.off_timer_enabled);
                    reply[5] = if st.off_timer_enabled {
                        st.off_timer_minutes
                    } else {
                        0
                    };
                } else if st.off_timer_enabled {
                    reply[3] = 0;
                    reply[4] = 1;
                    reply[5] = st.off_timer_minutes;
                } else {
                    reply[3] = 0;
                    reply[4] = STOCK_OFF_TIMER_DISABLED_BUG.0;
                    reply[5] = STOCK_OFF_TIMER_DISABLED_BUG.1;
                }
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::OffTimer.as_u8() => {
                // 纯 RAM 倒计时关机（0 次 Flash 写入）。
                let enabled = frame[4] != 0;
                st.off_timer_enabled = enabled;
                st.off_timer_minutes = if enabled { frame[5] } else { 0 };
            }
            (HID_OP_READ, c) if c == HidCommand::PromptTone.as_u8() => {
                reply[3] = 0;
                reply[4] = u8::from(st.prompt_tone_muted);
                reply[5] = if st.prompt_tone_muted { 0 } else { 100 };
                st.hid_rx_queue.push_back(reply);
            }
            (HID_OP_WRITE, c) if c == HidCommand::PromptTone.as_u8() => {
                // 原厂 HID 0x2B 仅改运行态 RAM 提示音静音（极性 1=静音，E-12），不写 NVRAM。
                st.prompt_tone_muted = frame[4] != 0;
            }
            (HID_OP_READ, c) if c == HidCommand::StatusSnapshot.as_u8() && is_v2_full_like => {
                let page = if frame[3] >= 1 {
                    frame[4]
                } else {
                    HID_SNAPSHOT_PAGE_STATUS
                };
                if page > HID_SNAPSHOT_PAGE_VU {
                    return;
                }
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
                    if !st.legacy_8band_v2full {
                        #[allow(clippy::cast_possible_truncation)]
                        {
                            reply[15] = PEQ_BAND_COUNT_MAX as u8;
                        }
                        reply[16..18].copy_from_slice(&HID_CAP_PEQ_18BAND.to_le_bytes());
                    }
                } else {
                    reply[4] = V2_SNAPSHOT_PAGE0_MAGIC;
                    reply[5] = Self::profile_id(st.track);
                    reply[6] = st.source.as_u8();
                    reply[7] = st.internal_mode;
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
                    reply[22] = u8::from(st.ldac_enabled);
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
                        // 冻结固件线协议：[0x04, multipoint_en, ldac_en]（1=LDAC 开，0=LDAC 关）。
                        reply[3] = HID_BT_CTRL_MULTIPOINT_RSP_LEN;
                        reply[4] = HID_BT_CTRL_SUBOP_MULTIPOINT_LABS;
                        reply[5] = u8::from(st.bt_multipoint_labs);
                        reply[6] = u8::from(st.ldac_enabled);
                        st.hid_rx_queue.push_back(reply);
                    }
                    _ => {}
                }
            }
            (HID_OP_WRITE, c) if c == HidCommand::BtControl.as_u8() && is_v2_full_like => {
                match frame[4] {
                    HID_BT_CTRL_SUBOP_GAME_MODE if frame[3] >= 2 => {
                        st.bt_game_mode = frame[5] != 0;
                        let persist = frame[3] >= 3 && frame[6] != 0;
                        if persist {
                            Self::set_ext_flag(
                                &mut st.nvram_ext,
                                V2_EXT_FLAG_BT_GAME_MODE,
                                st.bt_game_mode,
                            );
                            st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                        }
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
                            let persist = frame[3] < 4 || frame[7] != 0;
                            if persist {
                                Self::set_ext_flag(
                                    &mut st.nvram_ext,
                                    V2_EXT_FLAG_MULTIPOINT_LABS,
                                    st.bt_multipoint_labs,
                                );
                                st.nvram_write_count = st.nvram_write_count.saturating_add(1);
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
                    HID_DEBUG_SUBOP_ACM_I2C_READ
                        if st.track == FirmwareTrack::V2Debug && st.debug_armed =>
                    {
                        if frame[3] < 5 {
                            Self::push_debug_ring_event(st, V2_DBG_EVT_I2C_BLOCK);
                        } else {
                            let chip_addr = frame[5];
                            let page = frame[6];
                            let reg = frame[7];
                            let len = usize::from(frame[8]);
                            let valid_chip = chip_addr == ACM8625S_ADDR_MASTER_RIGHT
                                || chip_addr == ACM8625S_ADDR_SLAVE_LEFT;
                            if !valid_chip
                                || page > ACM8625S_MAX_PAGE
                                || !(1..=ACM8625S_MAX_IO_LEN).contains(&len)
                                || usize::from(reg) + len > 256
                            {
                                Self::push_debug_ring_event(st, V2_DBG_EVT_I2C_BLOCK);
                            } else if st.acm_i2c_nack_injections.remove(&(chip_addr, page, reg)) {
                                Self::push_debug_ring_event(st, V2_DBG_EVT_I2C_NACK);
                            } else {
                                #[allow(clippy::cast_possible_truncation)]
                                {
                                    reply[3] = (len + 1) as u8;
                                }
                                reply[4] = HID_DEBUG_SUBOP_ACM_I2C_READ;
                                for i in 0..len {
                                    #[allow(clippy::cast_possible_truncation)]
                                    let cur_reg = reg.wrapping_add(i as u8);
                                    reply[5 + i] = st
                                        .acm_i2c_regs
                                        .get(&(chip_addr, page, cur_reg))
                                        .copied()
                                        .unwrap_or(0);
                                }
                                Self::push_debug_ring_event(st, V2_DBG_EVT_I2C_READ);
                                st.hid_rx_queue.push_back(reply);
                            }
                        }
                    }
                    _ => {}
                }
            }
            (HID_OP_WRITE, c) if c == HidCommand::AcousticCalib.as_u8() && is_v2_full_like => {
                match frame[4] {
                    // 线协议契约：LEN=5 省略 persist 默认 0（仅 RAM）；LEN=6 第 6 字节为 persist(0|1)。
                    HID_ACOUSTIC_SUBOP_LR_BALANCE if frame[3] == 5 || frame[3] == 6 => {
                        let left_steps = u16::from_le_bytes([frame[5], frame[6]]);
                        let right_steps = u16::from_le_bytes([frame[7], frame[8]]);
                        let persist_raw = if frame[3] == 6 { frame[9] } else { 0 };
                        if left_steps <= LR_BALANCE_MAX_STEPS
                            && right_steps <= LR_BALANCE_MAX_STEPS
                            && persist_raw <= 1
                        {
                            st.lr_balance_left_steps = left_steps;
                            st.lr_balance_right_steps = right_steps;
                            if persist_raw != 0 {
                                st.nvram_ext.left_trim_steps = left_steps;
                                st.nvram_ext.right_trim_steps = right_steps;
                                st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                            }
                        }
                    }
                    HID_ACOUSTIC_SUBOP_MONO_DOWNMIX if frame[3] >= 2 => {
                        st.mono_downmix_enabled = frame[5] != 0;
                    }
                    HID_DEBUG_SUBOP_ACM_I2C_WRITE
                        if st.track == FirmwareTrack::V2Debug && st.debug_armed =>
                    {
                        if frame[3] < 6 {
                            Self::push_debug_ring_event(st, V2_DBG_EVT_I2C_BLOCK);
                        } else {
                            let chip_addr = frame[5];
                            let page = frame[6];
                            let reg = frame[7];
                            let len = usize::from(frame[8]);
                            if usize::from(frame[3]) < 5 + len || 9 + len > HID_REPORT_LEN {
                                Self::push_debug_ring_event(st, V2_DBG_EVT_I2C_BLOCK);
                            } else {
                                let data = &frame[9..9 + len];
                                if !Self::c10_firmware_acm_write_allowed(chip_addr, page, reg, data)
                                    || st
                                        .acm_i2c_guard_block_injections
                                        .remove(&(chip_addr, page, reg))
                                {
                                    Self::push_debug_ring_event(st, V2_DBG_EVT_I2C_BLOCK);
                                } else if st.acm_i2c_nack_injections.remove(&(chip_addr, page, reg))
                                {
                                    Self::push_debug_ring_event(st, V2_DBG_EVT_I2C_NACK);
                                } else {
                                    for (i, &byte) in data.iter().enumerate() {
                                        #[allow(clippy::cast_possible_truncation)]
                                        let cur_reg = reg.wrapping_add(i as u8);
                                        st.acm_i2c_regs.insert((chip_addr, page, cur_reg), byte);
                                    }
                                    Self::push_debug_ring_event(st, V2_DBG_EVT_I2C_WRITE);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            (HID_OP_READ, c)
                if c == HidCommand::DebugAgent.as_u8()
                    && st.track == FirmwareTrack::V2Debug
                    && frame[3] >= 1 =>
            {
                match frame[4] {
                    HID_DEBUG_AGENT_SUBOP_ARM => {
                        reply[3] = HID_DEBUG_AGENT_ARM_RSP_LEN;
                        reply[4] = HID_DEBUG_AGENT_SUBOP_ARM;
                        reply[5] = u8::from(st.debug_armed);
                        reply[6] = st.debug_ring_head;
                        st.hid_rx_queue.push_back(reply);
                    }
                    HID_DEBUG_AGENT_SUBOP_RING_LOG if st.debug_armed => {
                        reply[3] = HID_DEBUG_AGENT_RING_LOG_RSP_LEN;
                        reply[4] = HID_DEBUG_AGENT_SUBOP_RING_LOG;
                        reply[5] = st.debug_ring_head;
                        reply[6..6 + HID_DEBUG_AGENT_RING_LOG_LEN]
                            .copy_from_slice(&st.debug_ring_log);
                        st.hid_rx_queue.push_back(reply);
                    }
                    HID_DEBUG_AGENT_SUBOP_RAM_PEEK if st.debug_armed && frame[3] >= 6 => {
                        let addr = u32::from_le_bytes([frame[5], frame[6], frame[7], frame[8]]);
                        let peek_len = frame[9];
                        if let Some(bytes) = Self::read_mock_ram_bytes(st, addr, peek_len) {
                            reply[3] = peek_len.saturating_add(2);
                            reply[4] = HID_DEBUG_AGENT_SUBOP_RAM_PEEK;
                            reply[5] = peek_len;
                            reply[6..6 + bytes.len()].copy_from_slice(&bytes);
                            Self::push_debug_ring_event(st, V2_DBG_EVT_PEEK);
                            st.hid_rx_queue.push_back(reply);
                        }
                    }
                    _ => {}
                }
            }
            (HID_OP_WRITE, c)
                if c == HidCommand::DebugAgent.as_u8()
                    && st.track == FirmwareTrack::V2Debug
                    && frame[3] >= 2 =>
            {
                match frame[4] {
                    HID_DEBUG_AGENT_SUBOP_ARM if frame[5] <= 1 => {
                        st.debug_armed = frame[5] == 1;
                        let evt = if st.debug_armed {
                            V2_DBG_EVT_ARM
                        } else {
                            V2_DBG_EVT_DISARM
                        };
                        Self::push_debug_ring_event(st, evt);
                    }
                    HID_DEBUG_AGENT_SUBOP_RING_LOG if st.debug_armed => {
                        Self::push_debug_ring_event(st, frame[5]);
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
        if let Some(err_code) = st.gaia_error_injections.remove(&(pdu[2], pdu[3])) {
            st.gaia_rx_queue.push_back(vec![
                GAIA_VENDOR_HI,
                GAIA_VENDOR_LO,
                pdu[2] | 0x01,
                pdu[3] | GAIA_OP_ERROR_BIT,
                err_code,
            ]);
            return;
        }
        let is_v2_full_like = matches!(st.track, FirmwareTrack::V2Full | FirmwareTrack::V2Debug);
        let supports_18band = is_v2_full_like && !st.legacy_8band_v2full;
        let max_peq_bands = if supports_18band {
            PEQ_BAND_COUNT_MAX
        } else {
            PEQ_BAND_COUNT
        };
        match (pdu[2], pdu[3]) {
            // F0 CORE
            (f, gaia_ops::F0_GET_API_FEATURES) if f == GaiaFeature::Core.request_byte() => {
                let mut rsp = vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::Core.response_byte(),
                    gaia_ops::F0_GET_API_FEATURES,
                ];
                // 对齐 ROM 0x100932A8 23 字节只读特性表响应长度。
                rsp.extend_from_slice(&[0u8; 23]);
                st.gaia_rx_queue.push_back(rsp);
            }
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
            (f, gaia_ops::F5_GET_PEQ_ALL) if f == GaiaFeature::Eq.request_byte() => {
                let page = match pdu.len() {
                    4 => Some(0_u8),
                    5 => Some(pdu[4]),
                    _ => None,
                };
                let encode_band_7b = |band: &PeqBand, out: &mut Vec<u8>| {
                    out.extend_from_slice(&band.freq_hz.to_be_bytes());
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let q_q12 = (f64::from(band.q) * Q12_SCALE_F64)
                        .round()
                        .clamp(0.0, f64::from(u16::MAX)) as u16;
                    out.extend_from_slice(&q_q12.to_be_bytes());
                    out.push(band.filter_type.to_internal_byte());
                    #[allow(clippy::cast_possible_truncation)]
                    let gain_60th = (f64::from(band.gain_db) * SIXTIETH_DB_SCALE_F64)
                        .round()
                        .clamp(f64::from(i16::MIN), f64::from(i16::MAX))
                        as i16;
                    out.extend_from_slice(&gain_60th.to_be_bytes());
                };
                match page {
                    Some(0) => {
                        let mut rsp = vec![
                            GAIA_VENDOR_HI,
                            GAIA_VENDOR_LO,
                            GaiaFeature::Eq.response_byte(),
                            gaia_ops::F5_GET_PEQ_ALL,
                            0x00,
                            PEQ_BAND_MAX_INDEX,
                        ];
                        rsp.extend_from_slice(&st.pre_gain_60th.to_be_bytes());
                        for band in &st.peq_bands[..PEQ_BAND_COUNT] {
                            encode_band_7b(band, &mut rsp);
                        }
                        st.gaia_rx_queue.push_back(rsp);
                    }
                    Some(1) if supports_18band => {
                        #[allow(clippy::cast_possible_truncation)]
                        let mut rsp = vec![
                            GAIA_VENDOR_HI,
                            GAIA_VENDOR_LO,
                            GaiaFeature::Eq.response_byte(),
                            gaia_ops::F5_GET_PEQ_ALL,
                            PEQ_BAND_COUNT as u8,
                            PEQ_BAND_MAX_INDEX_EXT,
                        ];
                        rsp.extend_from_slice(&st.pre_gain_60th.to_be_bytes());
                        for band in &st.peq_bands[PEQ_BAND_COUNT..PEQ_BAND_COUNT_MAX] {
                            encode_band_7b(band, &mut rsp);
                        }
                        st.gaia_rx_queue.push_back(rsp);
                    }
                    _ => {
                        st.gaia_rx_queue.push_back(vec![
                            GAIA_VENDOR_HI,
                            GAIA_VENDOR_LO,
                            GaiaFeature::Eq.response_byte(),
                            gaia_ops::F5_GET_PEQ_ALL | GAIA_OP_ERROR_BIT,
                            GAIA_ERR_INVALID_PARAMETER,
                        ]);
                    }
                }
            }
            (f, gaia_ops::F5_SET_PEQ_BAND) if f == GaiaFeature::Eq.request_byte() => {
                match gaia::decode_f5_peq_band_request_ext(pdu) {
                    Ok((pre_gain_db, band, _apply_now))
                        if usize::from(band.index) < max_peq_bands =>
                    {
                        if let Ok(pg_60th) = encode_pre_gain_sixtieth_strict(pre_gain_db) {
                            st.pre_gain_60th = pg_60th;
                            st.peq_bands[usize::from(band.index)] = band;
                            st.eq_preset = EqPreset::CustomPeq;
                        } else {
                            st.gaia_rx_queue.push_back(vec![
                                GAIA_VENDOR_HI,
                                GAIA_VENDOR_LO,
                                GaiaFeature::Eq.response_byte(),
                                gaia_ops::F5_SET_PEQ_BAND | GAIA_OP_ERROR_BIT,
                                GAIA_ERR_INVALID_PARAMETER,
                            ]);
                        }
                    }
                    _ => {
                        st.gaia_rx_queue.push_back(vec![
                            GAIA_VENDOR_HI,
                            GAIA_VENDOR_LO,
                            GaiaFeature::Eq.response_byte(),
                            gaia_ops::F5_SET_PEQ_BAND | GAIA_OP_ERROR_BIT,
                            GAIA_ERR_INVALID_PARAMETER,
                        ]);
                    }
                }
            }
            // F14 PromptTone (E-12: enabled = !muted, 恒持久化)
            (f, gaia_ops::F14_GET_PROMPT_TONE) if f == GaiaFeature::PromptTone.request_byte() => {
                let enabled = !st.prompt_tone_muted;
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::PromptTone.response_byte(),
                    gaia_ops::F14_GET_PROMPT_TONE,
                    u8::from(enabled),
                    if enabled { 100 } else { 0 },
                    0,
                ]);
            }
            (f, gaia_ops::F14_SET_PROMPT_TONE)
                if f == GaiaFeature::PromptTone.request_byte() && pdu.len() >= 7 =>
            {
                let enabled = pdu[4] != 0;
                st.prompt_tone_muted = !enabled;
                Self::persist_nvram_cfg(st);
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::PromptTone.response_byte(),
                    gaia_ops::F14_SET_PROMPT_TONE,
                    u8::from(enabled),
                    pdu[5],
                    pdu[6],
                ]);
            }
            // F16 LDAC
            (f, gaia_ops::F16_GET_LDAC) if f == GaiaFeature::Ldac.request_byte() => {
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::Ldac.response_byte(),
                    gaia_ops::F16_GET_LDAC,
                    u8::from(st.ldac_enabled),
                ]);
            }
            (f, gaia_ops::F16_SET_LDAC)
                if f == GaiaFeature::Ldac.request_byte() && pdu.len() >= 5 =>
            {
                st.ldac_enabled = pdu[4] != 0;
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::Ldac.response_byte(),
                    gaia_ops::F16_SET_LDAC,
                    u8::from(st.ldac_enabled),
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
                    // 对齐 W73 固件 mm3a_switch_gaia.S 同源幂等护栏：目标输入源与当前一致时保持原 MODE，
                    // 防止 USB MODE 6 被误回写 MODE 19 重启 USB 控制器。
                    if src != st.source {
                        st.source = src;
                        st.internal_mode = src.internal_mode();
                    }
                    // 对齐实机固件 mm3a_switch_gaia.S (.Lf23_set)：返回 4 字节空载荷 ACK (00 1D 2F 02)。
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::AudioResource.response_byte(),
                        gaia_ops::F23_SET_INPUT_SOURCE,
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
                // 对齐固件 module_b_shared.S::v2_gaia_f30_lr_hook：纯 BLE F30 恒定写 NVRAM (persist=1)。
                Self::persist_nvram_cfg(st);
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
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                // 线协议契约：支持 4 种合法长度 5 B [en]、6 B [en, persist]、7 B [en, lo, hi]、8 B [en, lo, hi, persist]。
                let payload = &pdu[GAIA_PDU_HEADER_LEN..];
                let valid = match payload {
                    [en] if *en <= 1 => Some((*en != 0, None, true)),
                    [en, p] if *en <= 1 && *p <= 1 => Some((*en != 0, None, *p != 0)),
                    [en, lo, hi] if *en <= 1 => {
                        let tmo = u16::from_le_bytes([*lo, *hi]);
                        if tmo == 0
                            || (SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&tmo)
                        {
                            Some((*en != 0, Some(tmo), true))
                        } else {
                            None
                        }
                    }
                    [en, lo, hi, p] if *en <= 1 && *p <= 1 => {
                        let tmo = u16::from_le_bytes([*lo, *hi]);
                        if tmo == 0
                            || (SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&tmo)
                        {
                            Some((*en != 0, Some(tmo), *p != 0))
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some((enabled, maybe_tmo, persist)) = valid {
                    st.auto_sleep_enabled = enabled;
                    if let Some(tmo) = maybe_tmo {
                        st.sleep_timeout_sec = tmo;
                    }
                    if persist {
                        Self::persist_nvram_cfg(st);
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
                } else {
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::UnifiedV2.response_byte(),
                        gaia_ops::F31_SET_AUTO_SLEEP | GAIA_OP_ERROR_BIT,
                        GAIA_ERR_INVALID_PARAMETER,
                    ]);
                }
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
                if Self::apply_volume_payload(st, &pdu[GAIA_PDU_HEADER_LEN..]) {
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::UnifiedV2.response_byte(),
                        gaia_ops::F31_SET_MASTER_VOL,
                        st.master_volume,
                        u8::from(st.muted),
                    ]);
                } else {
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::UnifiedV2.response_byte(),
                        gaia_ops::F31_SET_MASTER_VOL | GAIA_OP_ERROR_BIT,
                        GAIA_ERR_INVALID_PARAMETER,
                    ]);
                }
            }
            (f, gaia_ops::F31_GET_LED_CTRL)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_GET_LED_CTRL,
                    st.led.effective_mode().as_u8(),
                    st.led.brightness,
                    st.led.r,
                    st.led.g,
                    st.led.b,
                ]);
            }
            (f, gaia_ops::F31_SET_LED_CTRL)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                if Self::apply_led_payload(st, &pdu[GAIA_PDU_HEADER_LEN..]) {
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::UnifiedV2.response_byte(),
                        gaia_ops::F31_SET_LED_CTRL,
                        st.led.effective_mode().as_u8(),
                        st.led.brightness,
                        st.led.r,
                        st.led.g,
                        st.led.b,
                    ]);
                } else {
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::UnifiedV2.response_byte(),
                        gaia_ops::F31_SET_LED_CTRL | GAIA_OP_ERROR_BIT,
                        GAIA_ERR_INVALID_PARAMETER,
                    ]);
                }
            }
            (f, gaia_ops::F31_GET_COMPACT_SNAPSHOT)
                if f == GaiaFeature::UnifiedV2.request_byte() && is_v2_full_like =>
            {
                let pg = st.pre_gain_60th.to_be_bytes();
                let mut sr_ldac = if st.ldac_enabled {
                    COMPACT_LDAC_HIRES_BIT | SYS52_RATE_96K
                } else {
                    SYS52_RATE_96K
                };
                if supports_18band {
                    sr_ldac |= COMPACT_CAP_PEQ_18BAND;
                }
                st.gaia_rx_queue.push_back(vec![
                    GAIA_VENDOR_HI,
                    GAIA_VENDOR_LO,
                    GaiaFeature::UnifiedV2.response_byte(),
                    gaia_ops::F31_GET_COMPACT_SNAPSHOT,
                    V2_SNAPSHOT_PAGE0_MAGIC,
                    Self::profile_id(st.track),
                    st.source.as_u8(),
                    st.internal_mode,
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
                    sr_ldac,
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
                if Self::apply_boot_config(st, &pdu[GAIA_PDU_HEADER_LEN..]) {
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
                } else {
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::UnifiedV2.response_byte(),
                        gaia_ops::F31_SET_BOOT_CONFIG | GAIA_OP_ERROR_BIT,
                        GAIA_ERR_INVALID_PARAMETER,
                    ]);
                }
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
                    let persist = pdu.len() >= 6 && pdu[5] != 0;
                    if persist {
                        Self::set_ext_flag(
                            &mut st.nvram_ext,
                            V2_EXT_FLAG_BT_GAME_MODE,
                            st.bt_game_mode,
                        );
                        st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                    }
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
                        let persist = pdu.len() < 7 || pdu[6] != 0;
                        if persist {
                            Self::set_ext_flag(
                                &mut st.nvram_ext,
                                V2_EXT_FLAG_MULTIPOINT_LABS,
                                st.bt_multipoint_labs,
                            );
                            st.nvram_write_count = st.nvram_write_count.saturating_add(1);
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
                        // 线协议契约：9 B 省略 persist 默认 0（仅 RAM）；10 B 显式 persist(0|1)。
                        let mut param_err = false;
                        if pdu.len() == 9 || pdu.len() == 10 {
                            let l = u16::from_le_bytes([pdu[5], pdu[6]]);
                            let r = u16::from_le_bytes([pdu[7], pdu[8]]);
                            let persist_raw = if pdu.len() == 10 { pdu[9] } else { 0 };
                            if l <= LR_BALANCE_MAX_STEPS
                                && r <= LR_BALANCE_MAX_STEPS
                                && persist_raw <= 1
                            {
                                st.lr_balance_left_steps = l;
                                st.lr_balance_right_steps = r;
                                if persist_raw != 0 {
                                    st.nvram_ext.left_trim_steps = l;
                                    st.nvram_ext.right_trim_steps = r;
                                    st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                                }
                            } else {
                                param_err = true;
                            }
                        } else if pdu.len() != 5 {
                            param_err = true;
                        }
                        if param_err {
                            st.gaia_rx_queue.push_back(vec![
                                GAIA_VENDOR_HI,
                                GAIA_VENDOR_LO,
                                GaiaFeature::UnifiedV2.response_byte(),
                                gaia_ops::F31_ACOUSTIC_CAL | GAIA_OP_ERROR_BIT,
                                GAIA_ERR_INVALID_PARAMETER,
                            ]);
                        } else {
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
            (f, gaia_ops::F31_EQ_SAVE_FLASH)
                if f == GaiaFeature::UnifiedV2.request_byte() && supports_18band =>
            {
                if pdu.len() == GAIA_PDU_HEADER_LEN {
                    st.nvram_peq_bands = st.peq_bands;
                    st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::UnifiedV2.response_byte(),
                        gaia_ops::F31_EQ_SAVE_FLASH,
                        0x01,
                    ]);
                } else {
                    st.gaia_rx_queue.push_back(vec![
                        GAIA_VENDOR_HI,
                        GAIA_VENDOR_LO,
                        GaiaFeature::UnifiedV2.response_byte(),
                        gaia_ops::F31_EQ_SAVE_FLASH | GAIA_OP_ERROR_BIT,
                        GAIA_ERR_INVALID_PARAMETER,
                    ]);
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
            // 对齐固件非蓝牙背景态 Guard（module_c_guard_v2.S 与 v2-lite module_b_shared.S）：
            // 1) F0 CORE 仅放行严格 4 字节只读 op ∈ {0x01, 0x04, 0x05}，拒绝其它 op 或 len != 4（ATT 0x08）；
            // 2) v2-full / v2-debug 严格拒绝 F31 op 0x0C/0x0D/0x0E（ATT 0x08）。
            let is_v2_full_like =
                matches!(st.track, FirmwareTrack::V2Full | FirmwareTrack::V2Debug);
            if st.track != FirmwareTrack::Stock125
                && st.source != InputSource::Bluetooth
                && pdu.len() >= GAIA_PDU_HEADER_LEN
                && pdu[0] == GAIA_VENDOR_HI
                && pdu[1] == GAIA_VENDOR_LO
            {
                if pdu[2] == GaiaFeature::Core.request_byte() {
                    let allowed_f0 = pdu.len() == GAIA_PDU_HEADER_LEN
                        && matches!(
                            pdu[3],
                            gaia_ops::F0_GET_API_FEATURES
                                | gaia_ops::F0_GET_DEVICE_NAME
                                | gaia_ops::F0_GET_FIRMWARE_VERSION
                        );
                    if !allowed_f0 {
                        st.gaia_tx_log.push(pdu.to_vec());
                        return Err(TransportError::BleAttRejected {
                            att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                            operation: "GAIA F0 CORE",
                            hint: "设备当前处于非蓝牙输入源背景态，固件 Guard v2 仅放行严格 4 字节只读 GAIA F0 CORE (op 0x01/0x04/0x05)，拒绝其它 F0 指令或非 4 字节帧（ATT 0x08）",
                        });
                    }
                }
                if is_v2_full_like && pdu[2] == GaiaFeature::UnifiedV2.request_byte() {
                    let rejected_op = match pdu[3] {
                        gaia_ops::F31_BT_ENTER_PAIRING => Some("GAIA F31 op 0x0C BT_ENTER_PAIRING"),
                        gaia_ops::F31_BT_CLEAR_PDL => Some("GAIA F31 op 0x0D BT_CLEAR_PDL"),
                        gaia_ops::F31_BT_MULTIPOINT_LABS => {
                            Some("GAIA F31 op 0x0E BT_MULTIPOINT_LABS")
                        }
                        _ => None,
                    };
                    if let Some(operation) = rejected_op {
                        st.gaia_tx_log.push(pdu.to_vec());
                        return Err(TransportError::BleAttRejected {
                            att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                            operation,
                            hint: "设备当前处于非蓝牙输入源背景态，固件 Guard v2 拒绝经 BLE 执行蓝牙控制操作（ATT 0x08）；请先切换至蓝牙输入源，或通过 USB HID 0x3C 执行",
                        });
                    }
                }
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
