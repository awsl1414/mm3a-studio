//! 内存仿真传输层共享状态与协议状态机辅助函数。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use mm3a_protocol::constants::{
    BOOT_SOURCE_FOLLOW_LAST, FOT_BLOCKS, GAIA_VENDOR_ID, HID_DEBUG_AGENT_RING_LOG_LEN,
    HID_REPORT_LEN, HID_VU_TELEMETRY_V21_RSP_LEN, MASTER_VOL_MAX_FINE, MASTER_VOL_MAX_LEGACY,
    OTA_DATA_SEQ_START, OTA_MAX_ATT_PAYLOAD, PEQ_BAND_COUNT_MAX, SYS52_RATE_96K,
    V2_PROFILE_ID_DEBUG, V2_PROFILE_ID_FULL, V2_PROFILE_ID_LITE, V2_SNAPSHOT_PAGE0_MAGIC,
};
use mm3a_protocol::{
    EqPreset, FirmwareTrack, InputSource, LedConfig, LedMode, MuteAction, PeqBand, PersistenceMode,
    V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LED_CUSTOM_RGB,
    V2_FLAG_LED_MODE_MASK, V2_FLAG_LED_VU_RHYTHM, V2_FLAG_LR_REVERSE, V2_FLAG_PROMPT_TONE_MUTED,
    V2_FLAG_USB_KEEPALIVE, V2_FLAG_VALID_MASK, V2NvramConfig, V2NvramExtConfig, VolumeCommand, hid,
};
use tokio::time::Instant;

pub(super) const GAIA_VENDOR_HI: u8 = (GAIA_VENDOR_ID >> 8) as u8;
pub(super) const GAIA_VENDOR_LO: u8 = (GAIA_VENDOR_ID & 0xFF) as u8;
pub(super) const MOCK_OTA_ERR_SEQUENCE: u8 = 0x40;
pub(super) const MOCK_HID_TIMEOUT_MS: u64 = 250;
pub(super) const MOCK_BT_LATENCY_GAME_MS: u16 = 60;
pub(super) const MOCK_BT_LATENCY_NORMAL_MS: u16 = 280;
pub(super) const MOCK_BT_CODEC_LDAC_SEID: u8 = 5;
pub(super) const MOCK_BT_CODEC_AAC_SEID: u8 = 2;
pub(super) const DEFAULT_MOCK_V2_BUILD_REV: u16 = 2;

#[derive(Debug)]
pub(super) struct MockState {
    pub(super) track: FirmwareTrack,
    pub(super) firmware_build_rev: u16,
    pub(super) device_model_name: String,
    pub(super) firmware_version: String,
    pub(super) source: InputSource,
    /// 当前内部硬件模式值（如 USB 激活态 `MODE 6` vs 挂起态 `MODE 19`），用于对齐 `F23 SET` 同源幂等守卫。
    pub(super) internal_mode: u8,
    pub(super) master_volume: u8,
    pub(super) master_vol_max: u8,
    pub(super) muted: bool,
    pub(super) eq_preset: EqPreset,
    pub(super) pre_gain_60th: i16,
    pub(super) lr_reverse: bool,
    pub(super) auto_sleep_enabled: bool,
    pub(super) sleep_timeout_sec: u16,
    pub(super) off_timer_enabled: bool,
    pub(super) off_timer_minutes: u8,
    pub(super) led: LedConfig,
    pub(super) boot_default_source: Option<InputSource>,
    pub(super) boot_source_override: bool,
    pub(super) usb_keepalive_enabled: bool,
    pub(super) prompt_tone_muted: bool,
    pub(super) ldac_enabled: bool,
    pub(super) bt_game_mode: bool,
    pub(super) bt_multipoint_labs: bool,
    pub(super) bt_pairing_trigger_count: u32,
    pub(super) bt_pdl_clear_count: u32,
    pub(super) lr_balance_left_steps: u16,
    pub(super) lr_balance_right_steps: u16,
    pub(super) mono_downmix_enabled: bool,
    pub(super) nvram_cfg: V2NvramConfig,
    pub(super) nvram_ext: V2NvramExtConfig,
    /// 模拟原厂 NVRAM Page 0 `0x04` 独立持久主音量（静音态与单声道绝不持久化）。
    pub(super) nvram_master_vol: Option<u8>,
    pub(super) nvram_write_count: u32,
    pub(super) debug_armed: bool,
    pub(super) debug_ring_head: u8,
    pub(super) debug_ring_log: [u8; HID_DEBUG_AGENT_RING_LOG_LEN],
    pub(super) acm_i2c_regs: BTreeMap<(u8, u8, u8), u8>,
    pub(super) acm_i2c_nack_injections: BTreeSet<(u8, u8, u8)>,
    pub(super) acm_i2c_guard_block_injections: BTreeSet<(u8, u8, u8)>,
    pub(super) gaia_error_injections: BTreeMap<(u8, u8), u8>,
    pub(super) peq_bands: [PeqBand; PEQ_BAND_COUNT_MAX],
    pub(super) nvram_peq_bands: [PeqBand; PEQ_BAND_COUNT_MAX],
    pub(super) legacy_8band_v2full: bool,
    pub(super) hid_rx_queue: VecDeque<[u8; HID_REPORT_LEN]>,
    pub(super) hid_tx_log: Vec<[u8; HID_REPORT_LEN]>,
    pub(super) gaia_rx_queue: VecDeque<Vec<u8>>,
    pub(super) gaia_tx_log: Vec<Vec<u8>>,
    pub(super) ota_rx_queue: VecDeque<Vec<u8>>,
    pub(super) ota_tx_log: Vec<Vec<u8>>,
    pub(super) ble_connected: bool,
    pub(super) negotiated_mtu: usize,
    pub(super) peer_ota_limit: u16,
    pub(super) gaia_max_rx_len: usize,
    pub(super) ota_authed: bool,
    pub(super) ota_started: bool,
    pub(super) ota_expected_frag_seq: u8,
    pub(super) ota_bytes_in_block: usize,
    pub(super) ota_blocks_acked: usize,
    pub(super) ota_total_blocks: usize,
    pub(super) ota_commit_sent_at: Option<Instant>,
    pub(super) ble_disconnected_at: Option<Instant>,
    pub(super) ota_error_injections: BTreeMap<usize, u8>,
    pub(super) ota_wrong_seq_injections: BTreeMap<usize, u8>,
    pub(super) hid_collision_injections: BTreeMap<u8, [u8; HID_REPORT_LEN]>,
    pub(super) fail_peq_band_write: Option<u8>,
    pub(super) ble_gaia_timeout: bool,
}

impl MockState {
    pub(super) fn new(track: FirmwareTrack) -> Self {
        let version = match track {
            FirmwareTrack::Stock125 => "1.2.5",
            FirmwareTrack::V2Lite => "1.2.5-v2-lite",
            FirmwareTrack::V2Full => "1.2.5-v2-full",
            FirmwareTrack::V2Debug => "1.2.5-v2-debug",
        };
        let master_vol_max = match track {
            FirmwareTrack::Stock125 => MASTER_VOL_MAX_LEGACY,
            FirmwareTrack::V2Lite | FirmwareTrack::V2Full | FirmwareTrack::V2Debug => {
                MASTER_VOL_MAX_FINE
            }
        };
        let firmware_build_rev = match track {
            FirmwareTrack::Stock125 => 0,
            FirmwareTrack::V2Lite | FirmwareTrack::V2Full | FirmwareTrack::V2Debug => {
                DEFAULT_MOCK_V2_BUILD_REV
            }
        };
        let peq_bands: [PeqBand; PEQ_BAND_COUNT_MAX] = std::array::from_fn(|i| {
            #[allow(clippy::cast_possible_truncation)]
            PeqBand::flat(i as u8, 100 * (i as u16 + 1))
        });
        Self {
            track,
            firmware_build_rev,
            device_model_name: "MOONDROP MM3A".to_owned(),
            firmware_version: version.to_owned(),
            source: InputSource::Usb,
            internal_mode: InputSource::Usb.internal_mode(),
            master_volume: 10,
            master_vol_max,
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
            negotiated_mtu: mm3a_protocol::constants::BLE_DEFAULT_MTU,
            #[allow(clippy::cast_possible_truncation)]
            peer_ota_limit: OTA_MAX_ATT_PAYLOAD as u16,
            gaia_max_rx_len: mm3a_protocol::constants::BLE_GAIA_MAX_RX_LEN,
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
        }
    }

    pub(super) fn is_v2_full_like(&self) -> bool {
        matches!(self.track, FirmwareTrack::V2Full | FirmwareTrack::V2Debug)
    }

    pub(super) fn supports_18band(&self) -> bool {
        self.is_v2_full_like() && !self.legacy_8band_v2full
    }

    pub(super) fn supports_fine_vol_100(&self) -> bool {
        self.master_vol_max >= MASTER_VOL_MAX_FINE
    }

    pub(super) fn push_debug_ring_event(&mut self, evt: u8) {
        let head = usize::from(self.debug_ring_head) % HID_DEBUG_AGENT_RING_LOG_LEN;
        self.debug_ring_log[head] = evt;
        #[allow(clippy::cast_possible_truncation)]
        {
            self.debug_ring_head = ((head + 1) % HID_DEBUG_AGENT_RING_LOG_LEN) as u8;
        }
    }

    pub(super) fn reboot(&mut self) {
        self.lr_reverse = self.nvram_cfg.lr_reverse();
        self.auto_sleep_enabled = self.nvram_cfg.auto_sleep_enabled();
        self.sleep_timeout_sec = self.nvram_cfg.sleep_timeout_sec;
        let led_mode = self.nvram_cfg.led_mode().unwrap_or(LedMode::Stock);
        self.led = LedConfig::from_mode(
            led_mode,
            self.nvram_cfg.led_brightness,
            self.nvram_cfg.custom_rgb,
            true,
        );
        self.boot_default_source = self.nvram_cfg.boot_default_source;
        self.boot_source_override = self.nvram_cfg.boot_source_override();
        self.usb_keepalive_enabled = self.nvram_cfg.usb_keepalive_enabled();
        self.prompt_tone_muted = self.nvram_cfg.prompt_tone_muted();

        self.bt_game_mode = self.nvram_ext.bt_game_mode();
        self.bt_multipoint_labs = self.nvram_ext.multipoint_labs();
        if self.bt_multipoint_labs {
            self.ldac_enabled = false;
        }
        self.lr_balance_left_steps = self.nvram_ext.left_trim_steps;
        self.lr_balance_right_steps = self.nvram_ext.right_trim_steps;
        // 固件将持久主音量写入原厂 Page 0 0x04，静音态与单声道绝不持久化。
        self.master_volume = self.nvram_master_vol.unwrap_or(10);
        self.muted = false;
        self.peq_bands = self.nvram_peq_bands;
        // 易失控制块与纯 RAM 倒计时关机开机自动清零。
        self.mono_downmix_enabled = false;
        self.off_timer_enabled = false;
        self.off_timer_minutes = 0;
        self.debug_armed = false;
        self.debug_ring_head = 0;
        self.debug_ring_log = [0; HID_DEBUG_AGENT_RING_LOG_LEN];
    }

    pub(super) fn compute_v2_flags(&self) -> u8 {
        let mut flags = 0_u8;
        if self.lr_reverse {
            flags |= V2_FLAG_LR_REVERSE;
        }
        if self.auto_sleep_enabled {
            flags |= V2_FLAG_AUTO_SLEEP;
        }
        match self.led.effective_mode() {
            LedMode::Stock => {}
            LedMode::CustomRgb => flags |= V2_FLAG_LED_CUSTOM_RGB,
            LedMode::VuRhythm => flags |= V2_FLAG_LED_VU_RHYTHM,
        }
        if self.prompt_tone_muted {
            flags |= V2_FLAG_PROMPT_TONE_MUTED;
        }
        if self.boot_source_override {
            flags |= V2_FLAG_BOOT_SOURCE_OVERRIDE;
        }
        if self.usb_keepalive_enabled {
            flags |= V2_FLAG_USB_KEEPALIVE;
        }
        flags
    }

    pub(super) fn profile_id(&self) -> u8 {
        match self.track {
            FirmwareTrack::Stock125 => 0,
            FirmwareTrack::V2Lite => V2_PROFILE_ID_LITE,
            FirmwareTrack::V2Full => V2_PROFILE_ID_FULL,
            FirmwareTrack::V2Debug => V2_PROFILE_ID_DEBUG,
        }
    }

    pub(super) fn persist_nvram_cfg(&mut self) {
        self.nvram_cfg.flags = self.compute_v2_flags();
        self.nvram_cfg.sleep_timeout_sec = self.sleep_timeout_sec;
        self.nvram_cfg.led_brightness = self.led.brightness;
        self.nvram_cfg.custom_rgb = [self.led.r, self.led.g, self.led.b];
        self.nvram_cfg.boot_default_source = self.boot_default_source;
        self.nvram_write_count = self.nvram_write_count.saturating_add(1);
    }

    pub(super) fn set_ext_flag(&mut self, bit: u8, enabled: bool) {
        if enabled {
            self.nvram_ext.ext_flags |= bit;
        } else {
            self.nvram_ext.ext_flags &= !bit;
        }
    }

    fn apply_mute_action(&mut self, action: MuteAction) {
        match action {
            MuteAction::Unmute => self.muted = false,
            MuteAction::Mute => self.muted = true,
            MuteAction::Toggle => self.muted = !self.muted,
            MuteAction::Unchanged => {}
        }
    }

    pub(super) fn apply_volume_payload(&mut self, payload: &[u8]) -> bool {
        let Ok(cmd) = hid::decode_volume_command_payload(payload) else {
            return false;
        };
        if cmd.validate_for_max(self.master_vol_max).is_err() {
            return false;
        }
        let max_vol = self.master_vol_max;
        match cmd {
            VolumeCommand::Absolute {
                level,
                mute,
                persistence,
            } => {
                self.master_volume = level.min(max_vol);
                self.apply_mute_action(mute);
                if persistence == PersistenceMode::Persistent {
                    // 协议契约：持久化当前精细/传统主音量（原厂 Page 0 0x04 保持 0..=16 回滚安全），绝不持久化静音态。
                    self.nvram_master_vol = Some(self.master_volume);
                    self.nvram_write_count = self.nvram_write_count.saturating_add(1);
                }
            }
            VolumeCommand::RelativeStep {
                delta,
                unmute_on_up,
            } => {
                let next =
                    (i16::from(self.master_volume) + i16::from(delta)).clamp(0, i16::from(max_vol));
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    self.master_volume = next as u8;
                }
                if delta > 0 && unmute_on_up {
                    self.muted = false;
                }
            }
            VolumeCommand::MuteOnly(action) => {
                self.apply_mute_action(action);
            }
        }
        true
    }

    /// 模拟 `module_c_gaia_f31.S::v2_apply_boot`（自动联动 `V2_FLAG_BOOT_OVR`、全 7 位 `0x7F` 掩码与 `0x44` 互斥零副作用拒收）。
    pub(super) fn apply_boot_config(&mut self, payload: &[u8]) -> bool {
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
        let mut flags = self.compute_v2_flags();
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
        self.boot_default_source = parsed_src;
        self.lr_reverse = (flags & V2_FLAG_LR_REVERSE) != 0;
        self.auto_sleep_enabled = (flags & V2_FLAG_AUTO_SLEEP) != 0;
        self.led.mode = led_mode;
        self.led.custom_rgb_enabled = matches!(led_mode, LedMode::CustomRgb);
        self.prompt_tone_muted = (flags & V2_FLAG_PROMPT_TONE_MUTED) != 0;
        self.boot_source_override = (flags & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0;
        self.usb_keepalive_enabled = (flags & V2_FLAG_USB_KEEPALIVE) != 0;
        if persist {
            self.persist_nvram_cfg();
        }
        true
    }

    pub(super) fn apply_led_payload(&mut self, payload: &[u8]) -> bool {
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
        self.led.mode = mode;
        self.led.custom_rgb_enabled = matches!(mode, LedMode::CustomRgb);
        self.led.brightness = payload[1];
        if payload.len() >= 5 {
            self.led.r = payload[2];
            self.led.g = payload[3];
            self.led.b = payload[4];
        }
        if persist {
            self.persist_nvram_cfg();
        }
        true
    }

    pub(super) fn current_bt_latency_ms(&self) -> u16 {
        if self.bt_game_mode {
            MOCK_BT_LATENCY_GAME_MS
        } else {
            MOCK_BT_LATENCY_NORMAL_MS
        }
    }

    pub(super) fn encode_vu_v21_payload(&self) -> [u8; HID_VU_TELEMETRY_V21_RSP_LEN as usize] {
        let mut out = [0_u8; HID_VU_TELEMETRY_V21_RSP_LEN as usize];
        out[0..2].copy_from_slice(&8_192_u16.to_le_bytes());
        out[2..4].copy_from_slice(&9_216_u16.to_le_bytes());
        out[4..6].copy_from_slice(&8_704_u16.to_le_bytes());
        out[6] = SYS52_RATE_96K;
        out[7] = 0; // clipping
        out[8] = 0x01; // bt_conn_state (0x1005D9BE 布尔真值: 0=未连, 1=已连)
        out[9] = if self.bt_multipoint_labs { 2 } else { 1 };
        out[10] = if self.ldac_enabled {
            MOCK_BT_CODEC_LDAC_SEID
        } else {
            MOCK_BT_CODEC_AAC_SEID
        };
        out[11..13].copy_from_slice(&self.current_bt_latency_ms().to_le_bytes());
        out[13] = u8::from(self.bt_game_mode);
        out
    }

    /// 按 `module_debug.S` 白名单窗口构建模拟硬件 RAM 字节镜像。
    pub(super) fn read_mock_ram_bytes(&self, addr: u32, len: u8) -> Option<Vec<u8>> {
        if !hid::is_whitelisted_debug_ram_window(addr, len) {
            return None;
        }
        let n = usize::from(len);
        let mut out = vec![0_u8; n];

        let cfg_ram = V2NvramConfig {
            flags: self.compute_v2_flags(),
            sleep_timeout_sec: self.sleep_timeout_sec,
            led_brightness: self.led.brightness,
            custom_rgb: [self.led.r, self.led.g, self.led.b],
            boot_default_source: self.boot_default_source,
            ..V2NvramConfig::default()
        }
        .encode()
        .unwrap_or([0_u8; 16]);

        let mut r1_block = [0_u8; 32];
        r1_block[0..16].copy_from_slice(&cfg_ram);
        // 0x2BBF1 = V2_VOL_EXT_FLAGS_OFF (bit0=multipoint, bit1=bt_game)，对齐 v2_common.inc。
        r1_block[17] = self.nvram_ext.ext_flags;
        r1_block[18] = V2_SNAPSHOT_PAGE0_MAGIC;
        r1_block[19] = self.profile_id();
        r1_block[20] = u8::from(self.debug_armed);
        r1_block[21] = u8::from(self.mono_downmix_enabled);
        r1_block[22..24].copy_from_slice(&self.lr_balance_left_steps.to_le_bytes());
        r1_block[24..26].copy_from_slice(&self.lr_balance_right_steps.to_le_bytes());
        r1_block[26] = self.debug_ring_head;
        r1_block[27..32].copy_from_slice(&self.debug_ring_log);

        let mut sys_block = [0_u8; 256];
        sys_block[0x00] = self.internal_mode; // 0x4E4C0 MODE
        sys_block[0x31] = self.master_volume; // 0x4E4F1 master_volume
        sys_block[0x34] = self.eq_preset.as_u8(); // 0x4E4F4 EQ_ACTIVE
        sys_block[0x7B] = u8::from(self.ldac_enabled); // 0x4E53B LDAC
        sys_block[0x7E] = SYS52_RATE_96K; // 0x4E53E sample_rate
        sys_block[0x87] = 2; // 0x4E547 led_state
        sys_block[0x8C] = u8::from(self.prompt_tone_muted); // 0x4E54C prompt_mute
        sys_block[0x91] = u8::from(self.lr_reverse); // 0x4E551 lr_reverse
        sys_block[0x97] = self.source.as_u8(); // 0x4E557 SOURCE
        sys_block[0x9A] = 1; // 0x4E55A awake
        sys_block[0xAD] = u8::from(self.muted); // 0x4E56D spk_mute

        let mut vu_block = [0_u8; 0x2C0];
        // 0x14366 - 0x14240 = 0x126
        vu_block[0x126..0x128].copy_from_slice(&8_192_u16.to_le_bytes());
        vu_block[0x128..0x12A].copy_from_slice(&8_704_u16.to_le_bytes());
        vu_block[0x12A..0x12C].copy_from_slice(&9_216_u16.to_le_bytes());

        let mut bt_block = [0_u8; 256];
        // 0x41770..0x41780: BT 延迟与遥测区
        let lat = self.current_bt_latency_ms().to_le_bytes();
        bt_block[0x74..0x76].copy_from_slice(&lat);
        bt_block[0x76] = if self.ldac_enabled {
            MOCK_BT_CODEC_LDAC_SEID
        } else {
            MOCK_BT_CODEC_AAC_SEID
        };
        bt_block[0x77] = u8::from(self.bt_game_mode);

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
}
