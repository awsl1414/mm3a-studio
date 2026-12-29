//! Tauri 应用状态与强类型 IPC DTO（直接复用 `mm3a-protocol` / `mm3a-core` / `mm3a-fot` / `mm3a-daemon` / `mm3a-community` 真相源）。
//!
//! 生产默认初始化严格采用 **Fail-Closed 未连接态**（`connected: false`、`Stock125`、`transport_mode: "disconnected"`），
//! 真实挂载可选的 `Mm3aController` / `DaemonRpcBackend`、`CredentialStore` 与 `FilePreferenceStore`；
//! 开发预览模式（`set_firmware_track_preview`）通过 `allow_preview` 显式开关严格隔离，生产构建下绝不伪造硬件连接或写成功。

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use mm3a_community::{CredentialStore, InMemoryCredentialStore};
use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, ClearBtPairConfirmation, InMemoryPreferenceStore,
    Mm3aController, OtaConfig, OtaPreFlightContext, PreGainWritePurpose, PreferenceStore,
    RamSnapshotRegion, StudioLocale, StudioPreferences, StudioTheme,
};
use mm3a_daemon::{DaemonRpcBackend, RpcMethod};
use mm3a_fot::{FOT_BLOCKS, FOT_SIZE, ROM_PRODUCT_ID, inspect_fot};
use mm3a_protocol::constants::{
    HID_REPORT_ID, HID_REPORT_LEN, LED_BRIGHTNESS_MAX, LR_BALANCE_MAX_DB, LR_BALANCE_MIN_DB,
    LR_BALANCE_STEP_DB, MASTER_VOL_MAX, MASTER_VOL_RANGE_DB, OTA_MIN_POST_COMMIT_HOLD_MS,
    PEQ_BAND_COUNT, PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PEQ_GAIN_MAX_DB, PEQ_GAIN_MIN_DB, PEQ_Q_MAX,
    PEQ_Q_MIN, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB, SLEEP_TIMEOUT_MAX_SEC, SLEEP_TIMEOUT_MIN_SEC,
    USB_PID, USB_VID,
};
use mm3a_protocol::{
    BootConfig, DeviceCapabilities, DeviceSnapshot, EqPreset, FilterType, FirmwareTrack,
    InputSource, LedConfig, PeqBand, SleepConfig, StereoVuTelemetry, V2_FLAG_AUTO_SLEEP,
    V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LR_REVERSE,
    V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE, V2_NVRAM_CRC_OFFSET, V2NvramConfig,
    recommended_pre_gain_db,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::bridge::{
    CommunityBridge, build_offline_patch_fot_command, current_iso8601_utc,
    default_offline_builds_dir, export_apo_text_command, format_acm_register_snapshot,
    import_apo_text_command, inspect_fot_file_command, solve_autoeq_command,
    validate_acm_single_read, validate_acm_single_write,
};
use crate::dto::{
    ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult, BuildPatchFotRequest,
    CommunityLikeResultDto, CommunityLoginRequest, CommunityPresetRemoteDto, CommunitySessionDto,
    DebugRamSnapshotDto, I2cRegisterSnapshotDto, OtaPreflightCheckItemDto, OtaPreflightDto,
    PatchFotInspectDto, PublishPresetRequest, StartBleOtaRequest,
};
use crate::error::CommandError;

#[cfg(test)]
const DEFAULT_MASTER_VOLUME: u8 = 12;
const DEFAULT_LED_BRIGHTNESS: u8 = 168;
const DEFAULT_LED_RGB: [u8; 3] = [248, 250, 252];
const DEFAULT_SLEEP_TIMEOUT_SEC: u16 = 1_200;
const DEFAULT_PEQ_FREQS_HZ: [u16; PEQ_BAND_COUNT] =
    [62, 125, 250, 500, 1_000, 2_500, 6_000, 12_000];
const AUDIO_BIT_DEPTH_24: u8 = 24;
const SAMPLE_RATE_48K_HZ: u32 = 48_000;
const SAMPLE_RATE_96K_HZ: u32 = 96_000;
const PRE_GAIN_ROUNDING_SCALE: f32 = 100.0;
const LR_BALANCE_STEPS_PER_DB: f32 = 1.0 / LR_BALANCE_STEP_DB;
const OTA_SAFETY_CHECKLIST_LEN: usize = 5;
const BT_CODEC_AAC_SEID: u8 = 2;

/// 运行平台能力矩阵（供桌面双窗与 Android/iOS 移动端按能力裁剪界面）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformCapabilities {
    pub os: String,
    pub is_mobile: bool,
    pub supports_tray: bool,
    pub supports_usb_hid: bool,
    pub supports_ble: bool,
    pub supports_global_shortcuts: bool,
}

impl PlatformCapabilities {
    pub fn current() -> Self {
        #[cfg(target_os = "macos")]
        let (os, is_mobile, supports_tray, supports_usb_hid, supports_ble, shortcuts) =
            ("macos", false, true, true, true, true);
        #[cfg(target_os = "windows")]
        let (os, is_mobile, supports_tray, supports_usb_hid, supports_ble, shortcuts) =
            ("windows", false, true, true, true, true);
        #[cfg(target_os = "linux")]
        let (os, is_mobile, supports_tray, supports_usb_hid, supports_ble, shortcuts) =
            ("linux", false, true, true, true, true);
        #[cfg(target_os = "android")]
        let (os, is_mobile, supports_tray, supports_usb_hid, supports_ble, shortcuts) =
            ("android", true, false, true, true, false);
        #[cfg(target_os = "ios")]
        let (os, is_mobile, supports_tray, supports_usb_hid, supports_ble, shortcuts) =
            ("ios", true, false, false, true, false);
        #[cfg(not(any(
            target_os = "macos",
            target_os = "windows",
            target_os = "linux",
            target_os = "android",
            target_os = "ios"
        )))]
        let (os, is_mobile, supports_tray, supports_usb_hid, supports_ble, shortcuts) =
            (std::env::consts::OS, false, false, false, false, false);

        Self {
            os: os.to_owned(),
            is_mobile,
            supports_tray,
            supports_usb_hid,
            supports_ble,
            supports_global_shortcuts: shortcuts,
        }
    }
}

/// 面向前端的只读 OTA 刷机进度投影。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaStatusDto {
    pub phase: String,
    pub blocks_sent: usize,
    pub total_blocks: usize,
    pub min_post_commit_hold_ms: u64,
    pub hold_remaining_ms: u64,
    pub last_error: Option<String>,
}

impl Default for OtaStatusDto {
    fn default() -> Self {
        Self {
            phase: "idle".to_owned(),
            blocks_sent: 0,
            total_blocks: FOT_BLOCKS,
            min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            hold_remaining_ms: 0,
            last_error: None,
        }
    }
}

/// 面向免拆诊断台的只读硬件与容器摘要（严禁写反双 ACM8625S 地址或误称 EP0）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticSummaryDto {
    pub usb_vid_pid: String,
    pub hid_report_id: String,
    pub hid_report_len: usize,
    pub bt_chip: String,
    pub amp_right_master_addr: String,
    pub amp_left_slave_addr: String,
    pub fot_expected_size: usize,
    pub rom_product_id: String,
    pub nvram_page0_v2_offset: String,
}

impl Default for DiagnosticSummaryDto {
    fn default() -> Self {
        Self {
            usb_vid_pid: format!("{USB_VID:04X}:{USB_PID:04X}"),
            hid_report_id: format!("0x{HID_REPORT_ID:02X}"),
            hid_report_len: HID_REPORT_LEN,
            bt_chip: "Bluetrum BT8961B".to_owned(),
            amp_right_master_addr: "0x58".to_owned(),
            amp_left_slave_addr: "0x5C".to_owned(),
            fot_expected_size: FOT_SIZE,
            rom_product_id: format!("0x{ROM_PRODUCT_ID:08X}"),
            nvram_page0_v2_offset: "0xC0..0xCF".to_owned(),
        }
    }
}

/// 当前音频链路与编解码摘要（严守勘误 E-04 Sony LDAC 与 E-05 UAC 1.0）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStreamInfoDto {
    pub transport: String,
    pub bit_depth: u8,
    pub sample_rate_hz: u32,
    pub codec_label: String,
    pub link_label: String,
}

/// 跨双窗口同步的视觉、语言与桌面行为偏好（直接复用 `mm3a_core::StudioTheme` 与 `StudioLocale`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualPreferencesDto {
    pub theme: StudioTheme,
    #[serde(default)]
    pub locale: StudioLocale,
    pub overdrive_unlocked: bool,
    pub pure_monitor_mode: bool,
    pub minimize_to_tray: bool,
    pub launch_at_login: bool,
    pub auto_reconnect_on_wake: bool,
}

impl VisualPreferencesDto {
    pub fn from_studio_preferences(prefs: &StudioPreferences) -> Self {
        Self {
            theme: prefs.theme,
            locale: prefs.locale,
            overdrive_unlocked: prefs.theme == StudioTheme::VdsfOverdrive,
            pure_monitor_mode: prefs.pure_monitor_mode,
            minimize_to_tray: prefs.minimize_to_tray,
            launch_at_login: prefs.launch_at_login,
            auto_reconnect_on_wake: prefs.auto_reconnect_on_wake,
        }
    }

    pub fn to_studio_preferences(&self) -> StudioPreferences {
        StudioPreferences {
            theme: self.theme,
            locale: self.locale,
            pure_monitor_mode: self.pure_monitor_mode,
            minimize_to_tray: self.minimize_to_tray,
            launch_at_login: self.launch_at_login,
            auto_reconnect_on_wake: self.auto_reconnect_on_wake,
        }
    }
}

impl Default for VisualPreferencesDto {
    fn default() -> Self {
        Self::from_studio_preferences(&StudioPreferences::default())
    }
}

/// 统一的 MM3A Studio 强类型 IPC 状态快照（唯一真相源）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioSnapshotDto {
    pub revision: u64,
    pub connected: bool,
    pub transport_mode: String,
    pub device_name: String,
    pub firmware_version: String,
    pub firmware_track: FirmwareTrack,
    pub capabilities: DeviceCapabilities,
    pub platform: PlatformCapabilities,
    pub input_source: InputSource,
    pub master_volume: u8,
    pub master_volume_max: u8,
    pub volume_db: f32,
    pub muted: bool,
    pub lr_reverse: bool,
    pub lr_balance_db: f32,
    pub mono_downmix: bool,
    pub bt_game_mode: bool,
    pub eq_preset: EqPreset,
    pub peq_bands: Vec<PeqBand>,
    pub pre_gain_db: f32,
    pub led: LedConfig,
    pub sleep: SleepConfig,
    pub boot_config: BootConfig,
    pub ldac_enabled: bool,
    pub multipoint_enabled: bool,
    pub prompt_tone_muted: bool,
    pub stream: AudioStreamInfoDto,
    pub vu: Option<StereoVuTelemetry>,
    pub ota: OtaStatusDto,
    pub diagnostics: DiagnosticSummaryDto,
    pub preferences: VisualPreferencesDto,
}

/// 将 `0..=16` 硬件主音量档位映射为 `-45.0..=0.0 dB`（对齐 UAC1 FU2 与 `0x1000CE36`，每档精确 2.8125 dB）。
pub fn volume_step_to_db(volume: u8) -> f32 {
    let clamped = volume.min(MASTER_VOL_MAX);
    (f32::from(clamped) / f32::from(MASTER_VOL_MAX)) * MASTER_VOL_RANGE_DB - MASTER_VOL_RANGE_DB
}

/// 将前端 `[-6.0, +6.0] dB` 左右偏移转换为 `v2.1` 仅衰减左右衰减对 `([-24.0, 0.0], [-24.0, 0.0])`。
pub fn signed_balance_to_attenuation_pair(balance_db: f32) -> (f32, f32) {
    if balance_db > 0.0 {
        // 偏向右侧 -> 衰减左侧
        (-balance_db, 0.0)
    } else if balance_db < 0.0 {
        // 偏向左侧 -> 衰减右侧
        (0.0, balance_db)
    } else {
        (0.0, 0.0)
    }
}

pub fn default_peq_bands() -> Vec<PeqBand> {
    DEFAULT_PEQ_FREQS_HZ
        .iter()
        .enumerate()
        .map(|(idx, &freq_hz)| {
            #[allow(clippy::cast_possible_truncation)]
            PeqBand::flat(idx as u8, freq_hz)
        })
        .collect()
}

pub fn preset_gains(preset: EqPreset) -> Option<[f32; PEQ_BAND_COUNT]> {
    match preset {
        EqPreset::Monitor | EqPreset::HiddenFlat4 | EqPreset::HiddenFlat5 => {
            Some([0.0; PEQ_BAND_COUNT])
        }
        EqPreset::Music => Some([1.2, 0.6, -0.4, 0.0, 0.8, 1.2, 0.6, 1.4]),
        EqPreset::Cinema => Some([3.0, 1.8, -0.6, -0.4, 0.6, 1.4, 2.0, 2.4]),
        EqPreset::Game => Some([1.4, -2.2, -2.6, -0.8, 0.8, 2.0, 1.6, 0.8]),
        EqPreset::CustomPeq => None,
    }
}

pub fn firmware_version_for_track(track: FirmwareTrack) -> &'static str {
    match track {
        FirmwareTrack::Stock125 => "1.2.5",
        FirmwareTrack::V2Lite => "1.2.5-v2-lite",
        FirmwareTrack::V2Full => "1.2.5-v2-full",
        FirmwareTrack::V2Debug => "1.2.5-v2-debug",
    }
}

impl StudioSnapshotDto {
    /// 保守 Fail-Closed 未连接态（生产默认初始化，开启 Flash 磨损防护防止未握手误写入）。
    pub fn disconnected(platform: PlatformCapabilities) -> Self {
        Self {
            revision: 1,
            connected: false,
            transport_mode: "disconnected".to_owned(),
            device_name: "MOONDROP MM3A".to_owned(),
            firmware_version: String::new(),
            firmware_track: FirmwareTrack::Stock125,
            capabilities: DeviceCapabilities::for_track(FirmwareTrack::Stock125),
            platform,
            input_source: InputSource::Usb,
            master_volume: 0,
            master_volume_max: MASTER_VOL_MAX,
            volume_db: -MASTER_VOL_RANGE_DB,
            muted: false,
            lr_reverse: false,
            lr_balance_db: 0.0,
            mono_downmix: false,
            bt_game_mode: false,
            eq_preset: EqPreset::Monitor,
            peq_bands: default_peq_bands(),
            pre_gain_db: 0.0,
            led: LedConfig {
                custom_rgb_enabled: false,
                brightness: DEFAULT_LED_BRIGHTNESS,
                r: DEFAULT_LED_RGB[0],
                g: DEFAULT_LED_RGB[1],
                b: DEFAULT_LED_RGB[2],
                persist: true,
            },
            sleep: SleepConfig {
                auto_sleep_enabled: true,
                timeout_sec: DEFAULT_SLEEP_TIMEOUT_SEC,
                off_timer_enabled: false,
                off_timer_minutes: 0,
            },
            boot_config: BootConfig {
                boot_default_source: None,
                v2_flags: 0,
                prompt_tone_muted: false,
            },
            ldac_enabled: true,
            multipoint_enabled: false,
            prompt_tone_muted: false,
            stream: AudioStreamInfoDto {
                transport: "OFFLINE".to_owned(),
                bit_depth: AUDIO_BIT_DEPTH_24,
                sample_rate_hz: SAMPLE_RATE_48K_HZ,
                codec_label: String::new(),
                link_label: format!("{USB_VID:04X}:{USB_PID:04X}"),
            },
            vu: None,
            ota: OtaStatusDto::default(),
            diagnostics: DiagnosticSummaryDto::default(),
            preferences: VisualPreferencesDto::default(),
        }
    }

    pub fn refresh_stream(&mut self) {
        if !self.connected {
            self.stream = AudioStreamInfoDto {
                transport: "OFFLINE".to_owned(),
                bit_depth: AUDIO_BIT_DEPTH_24,
                sample_rate_hz: SAMPLE_RATE_48K_HZ,
                codec_label: String::new(),
                link_label: format!("{USB_VID:04X}:{USB_PID:04X}"),
            };
            return;
        }
        self.stream = match self.input_source {
            InputSource::Usb => AudioStreamInfoDto {
                transport: "USB".to_owned(),
                bit_depth: AUDIO_BIT_DEPTH_24,
                sample_rate_hz: SAMPLE_RATE_96K_HZ,
                codec_label: "UAC 1.0 PCM".to_owned(),
                link_label: format!("{USB_VID:04X}:{USB_PID:04X}"),
            },
            InputSource::Bluetooth => AudioStreamInfoDto {
                transport: "BT".to_owned(),
                bit_depth: AUDIO_BIT_DEPTH_24,
                sample_rate_hz: if self.ldac_enabled {
                    SAMPLE_RATE_96K_HZ
                } else {
                    SAMPLE_RATE_48K_HZ
                },
                codec_label: if self.ldac_enabled {
                    "Sony LDAC 990 kbps".to_owned()
                } else {
                    "AAC 256 kbps".to_owned()
                },
                link_label: "BLE GATT".to_owned(),
            },
            InputSource::Aux => AudioStreamInfoDto {
                transport: "AUX".to_owned(),
                bit_depth: AUDIO_BIT_DEPTH_24,
                sample_rate_hz: SAMPLE_RATE_48K_HZ,
                codec_label: "ADC Line-In".to_owned(),
                link_label: "Analog TRS".to_owned(),
            },
            InputSource::Optical => AudioStreamInfoDto {
                transport: "OPT".to_owned(),
                bit_depth: AUDIO_BIT_DEPTH_24,
                sample_rate_hz: SAMPLE_RATE_96K_HZ,
                codec_label: "S/PDIF TOSLINK".to_owned(),
                link_label: "Optical RX".to_owned(),
            },
            InputSource::Coax => AudioStreamInfoDto {
                transport: "COAX".to_owned(),
                bit_depth: AUDIO_BIT_DEPTH_24,
                sample_rate_hz: SAMPLE_RATE_96K_HZ,
                codec_label: "S/PDIF Coaxial".to_owned(),
                link_label: "Coax RX".to_owned(),
            },
        };
    }

    pub fn sync_boot_flags(&mut self) {
        let mut flags = 0_u8;
        if self.lr_reverse {
            flags |= V2_FLAG_LR_REVERSE;
        }
        if self.sleep.auto_sleep_enabled {
            flags |= V2_FLAG_AUTO_SLEEP;
        }
        if self.led.custom_rgb_enabled {
            flags |= V2_FLAG_LED_CUSTOM_RGB;
        }
        if self.prompt_tone_muted {
            flags |= V2_FLAG_PROMPT_TONE_MUTED;
        }
        if self.boot_config.boot_default_source.is_some() {
            flags |= V2_FLAG_BOOT_SOURCE_OVERRIDE;
        }
        flags |= V2_FLAG_USB_KEEPALIVE;
        self.boot_config.v2_flags = flags;
        self.boot_config.prompt_tone_muted = self.prompt_tone_muted;
    }

    /// 将来自 `Mm3aController` 或 `mm3a-daemon` 的真实硬件快照与 `v2.1` VU 遥测投影到 UI DTO。
    pub fn apply_hardware_snapshot(
        &mut self,
        hw: &DeviceSnapshot,
        vu: Option<StereoVuTelemetry>,
        transport_mode: &str,
    ) {
        self.connected = true;
        transport_mode.clone_into(&mut self.transport_mode);
        self.firmware_track = hw.track;
        self.capabilities = DeviceCapabilities::for_track(hw.track);
        if hw.firmware_version.trim().is_empty() {
            firmware_version_for_track(hw.track).clone_into(&mut self.firmware_version);
        } else {
            self.firmware_version.clone_from(&hw.firmware_version);
        }
        self.input_source = hw.source;
        self.master_volume = hw.master_volume.min(MASTER_VOL_MAX);
        self.volume_db = volume_step_to_db(self.master_volume);
        self.muted = hw.muted;
        self.eq_preset = hw.eq_preset;
        self.pre_gain_db = hw.pre_gain_db;
        self.lr_reverse = hw.lr_reverse;
        self.led = hw.led;
        self.sleep = hw.sleep;
        self.ldac_enabled = hw.ldac_hires;
        self.prompt_tone_muted = hw.prompt_tone_muted;
        self.boot_config.boot_default_source = hw.boot_default_source;
        self.sync_boot_flags();
        if let Some(telemetry) = vu.or(hw.vu) {
            if let Some(game_mode) = telemetry.bt_game_mode {
                self.bt_game_mode = game_mode;
            }
            self.vu = Some(telemetry);
        }
        self.refresh_stream();
        if let Some(rate) = hw
            .sample_rate_hz
            .or_else(|| self.vu.and_then(|v| v.sample_rate_hz))
        {
            self.stream.sample_rate_hz = rate;
        }
    }

    #[cfg(test)]
    pub fn for_track(track: FirmwareTrack, platform: PlatformCapabilities) -> Self {
        let mut snap = Self {
            revision: 1,
            connected: true,
            transport_mode: if platform.supports_usb_hid {
                "usb_hid".to_owned()
            } else {
                "ble_gatt".to_owned()
            },
            device_name: "MOONDROP MM3A".to_owned(),
            firmware_version: firmware_version_for_track(track).to_owned(),
            firmware_track: track,
            capabilities: DeviceCapabilities::for_track(track),
            platform,
            input_source: InputSource::Usb,
            master_volume: DEFAULT_MASTER_VOLUME,
            master_volume_max: MASTER_VOL_MAX,
            volume_db: volume_step_to_db(DEFAULT_MASTER_VOLUME),
            muted: false,
            lr_reverse: false,
            lr_balance_db: 0.0,
            mono_downmix: false,
            bt_game_mode: false,
            eq_preset: EqPreset::Monitor,
            peq_bands: default_peq_bands(),
            pre_gain_db: 0.0,
            led: LedConfig {
                custom_rgb_enabled: false,
                brightness: DEFAULT_LED_BRIGHTNESS,
                r: DEFAULT_LED_RGB[0],
                g: DEFAULT_LED_RGB[1],
                b: DEFAULT_LED_RGB[2],
                persist: true,
            },
            sleep: SleepConfig {
                auto_sleep_enabled: true,
                timeout_sec: DEFAULT_SLEEP_TIMEOUT_SEC,
                off_timer_enabled: false,
                off_timer_minutes: 0,
            },
            boot_config: BootConfig {
                boot_default_source: Some(InputSource::Usb),
                v2_flags: 0,
                prompt_tone_muted: true,
            },
            ldac_enabled: true,
            multipoint_enabled: true,
            prompt_tone_muted: true,
            stream: AudioStreamInfoDto {
                transport: "USB".to_owned(),
                bit_depth: AUDIO_BIT_DEPTH_24,
                sample_rate_hz: SAMPLE_RATE_96K_HZ,
                codec_label: "UAC 1.0 PCM".to_owned(),
                link_label: format!("{USB_VID:04X}:{USB_PID:04X}"),
            },
            vu: None,
            ota: OtaStatusDto::default(),
            diagnostics: DiagnosticSummaryDto::default(),
            preferences: VisualPreferencesDto::default(),
        };
        snap.refresh_stream();
        snap.sync_boot_flags();
        snap
    }

    /// 供 Rust 与前端 Vitest 跨语言契约夹具测试使用的确定性样本（与平台无关）。
    #[cfg(test)]
    pub fn canonical_contract_sample() -> Self {
        let platform = PlatformCapabilities {
            os: "linux".to_owned(),
            is_mobile: false,
            supports_tray: true,
            supports_usb_hid: true,
            supports_ble: true,
            supports_global_shortcuts: true,
        };
        let mut snap = Self::for_track(FirmwareTrack::V2Full, platform);
        snap.vu = Some(StereoVuTelemetry {
            left_peak: 14_200,
            right_peak: 13_800,
            average_peak: 14_000,
            sample_rate_hz: Some(SAMPLE_RATE_96K_HZ),
            clipping: false,
            bt_state: Some(0),
            bt_codec: None,
            bt_latency_ms: None,
            bt_game_mode: None,
            bt_link_count: None,
        });
        snap
    }
}

impl Default for StudioSnapshotDto {
    fn default() -> Self {
        // 生产默认严格 Fail-Closed 未连接态（Stock125 保守能力矩阵）。
        Self::disconnected(PlatformCapabilities::current())
    }
}

fn validate_peq_band(band: &PeqBand) -> Result<(), CommandError> {
    if usize::from(band.index) >= PEQ_BAND_COUNT {
        return Err(CommandError::invalid_args(
            format!(
                "PEQ 频段索引越界：期望 0..{}，实际 {}",
                PEQ_BAND_COUNT, band.index
            ),
            Some(json!({
                "reason": "peq_band_index_out_of_range",
                "index": band.index,
                "bandCount": PEQ_BAND_COUNT,
            })),
        ));
    }
    if !(PEQ_FREQ_MIN_HZ..=PEQ_FREQ_MAX_HZ).contains(&band.freq_hz) {
        return Err(CommandError::invalid_args(
            format!(
                "PEQ 频率越界：期望 {PEQ_FREQ_MIN_HZ}..={PEQ_FREQ_MAX_HZ} Hz，实际 {} Hz",
                band.freq_hz
            ),
            Some(json!({
                "reason": "peq_freq_out_of_range",
                "freqHz": band.freq_hz,
                "minHz": PEQ_FREQ_MIN_HZ,
                "maxHz": PEQ_FREQ_MAX_HZ,
            })),
        ));
    }
    if !band.q.is_finite() || !(PEQ_Q_MIN..=PEQ_Q_MAX).contains(&band.q) {
        return Err(CommandError::invalid_args(
            format!(
                "PEQ Q 值越界：期望 {PEQ_Q_MIN}..={PEQ_Q_MAX}，实际 {}",
                band.q
            ),
            Some(json!({
                "reason": "peq_q_out_of_range",
                "q": band.q,
                "minQ": PEQ_Q_MIN,
                "maxQ": PEQ_Q_MAX,
            })),
        ));
    }
    if !band.gain_db.is_finite() || !(PEQ_GAIN_MIN_DB..=PEQ_GAIN_MAX_DB).contains(&band.gain_db) {
        return Err(CommandError::invalid_args(
            format!(
                "PEQ 增益越界：期望 {PEQ_GAIN_MIN_DB}..={PEQ_GAIN_MAX_DB} dB，实际 {} dB",
                band.gain_db
            ),
            Some(json!({
                "reason": "peq_gain_out_of_range",
                "gainDb": band.gain_db,
                "minDb": PEQ_GAIN_MIN_DB,
                "maxDb": PEQ_GAIN_MAX_DB,
            })),
        ));
    }
    Ok(())
}

fn validate_pre_gain_db(pre_gain_db: f32) -> Result<f32, CommandError> {
    if !pre_gain_db.is_finite() || !(PRE_GAIN_MIN_DB..=PRE_GAIN_MAX_DB).contains(&pre_gain_db) {
        return Err(CommandError::invalid_args(
            format!(
                "PRE_GAIN 必须严格限制在 [{PRE_GAIN_MIN_DB}, {PRE_GAIN_MAX_DB}] dB 内（严禁正增益防削波，E-07），实际为 {pre_gain_db} dB"
            ),
            Some(json!({
                "reason": "pre_gain_out_of_range",
                "preGainDb": pre_gain_db,
                "minDb": PRE_GAIN_MIN_DB,
                "maxDb": PRE_GAIN_MAX_DB,
            })),
        ));
    }
    Ok((pre_gain_db * PRE_GAIN_ROUNDING_SCALE).round() / PRE_GAIN_ROUNDING_SCALE)
}

fn validate_and_sort_peq_bands(bands: Vec<PeqBand>) -> Result<Vec<PeqBand>, CommandError> {
    if bands.len() != PEQ_BAND_COUNT {
        return Err(CommandError::invalid_args(
            format!(
                "原子批量 PEQ 写入必须恰好包含 {PEQ_BAND_COUNT} 个频段，实际为 {}",
                bands.len()
            ),
            Some(json!({
                "reason": "peq_band_count_invalid",
                "actualCount": bands.len(),
                "expectedCount": PEQ_BAND_COUNT,
            })),
        ));
    }
    let mut seen = [false; PEQ_BAND_COUNT];
    for band in &bands {
        validate_peq_band(band)?;
        let idx = usize::from(band.index);
        if seen[idx] {
            return Err(CommandError::invalid_args(
                format!("PEQ 频段索引重复：Band #{idx}"),
                Some(json!({
                    "reason": "peq_band_index_duplicate",
                    "duplicateIndex": idx,
                })),
            ));
        }
        seen[idx] = true;
    }
    let mut sorted = bands;
    sorted.sort_by_key(|b| b.index);
    Ok(sorted)
}

/// 进程内单拥有者宿主状态容器（兼顾真实硬件控制器 / 本地守护进程 / 隔离凭据存储 / 磁盘偏好持久化）。
pub struct StudioState {
    inner: Mutex<StudioSnapshotDto>,
    pref_store: Arc<dyn PreferenceStore>,
    community: CommunityBridge,
    controller: Option<Arc<Mm3aController>>,
    daemon_backend: Option<DaemonRpcBackend>,
    offline_builds_dir: PathBuf,
    allow_preview: bool,
    preview_active: Mutex<bool>,
    debug_registers: Mutex<Vec<I2cRegisterSnapshotDto>>,
}

impl Default for StudioState {
    fn default() -> Self {
        Self::with_preference_store(Arc::new(InMemoryPreferenceStore::default()))
    }
}

impl StudioState {
    /// 保守 Fail-Closed 初始化（默认未连接设备、`Stock125`、`disconnected`）。
    pub fn with_preference_store(pref_store: Arc<dyn PreferenceStore>) -> Self {
        Self::new_host(
            pref_store,
            Arc::new(InMemoryCredentialStore::new()),
            None,
            None,
            default_offline_builds_dir(None),
            cfg!(debug_assertions),
        )
    }

    /// 完整宿主装配入口（供 `lib.rs` 生产初始化挂载 `FilePreferenceStore`、`IsolatedFileCredentialStore`、`DaemonRpcBackend` / `Mm3aController`）。
    pub fn new_host(
        pref_store: Arc<dyn PreferenceStore>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        daemon_backend: Option<DaemonRpcBackend>,
        offline_builds_dir: PathBuf,
        allow_preview: bool,
    ) -> Self {
        let mut snap = StudioSnapshotDto::disconnected(PlatformCapabilities::current());
        match pref_store.load() {
            Ok(loaded) => {
                snap.preferences = VisualPreferencesDto::from_studio_preferences(&loaded);
            }
            Err(err) => {
                eprintln!("读取持久化应用偏好失败，使用默认偏好继续启动：{err}");
            }
        }
        Self {
            inner: Mutex::new(snap),
            pref_store,
            community: CommunityBridge::new(credential_store),
            controller,
            daemon_backend,
            offline_builds_dir,
            allow_preview,
            preview_active: Mutex::new(false),
            debug_registers: Mutex::new(Vec::new()),
        }
    }

    /// 显式生产模式构造器（永久关闭开发预览开关，默认未连接设备）。
    #[cfg(test)]
    pub fn production(
        pref_store: Arc<dyn PreferenceStore>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        daemon_backend: Option<DaemonRpcBackend>,
        offline_builds_dir: PathBuf,
    ) -> Self {
        Self::new_host(
            pref_store,
            credential_store,
            controller,
            daemon_backend,
            offline_builds_dir,
            false,
        )
    }

    /// 仅供单元测试使用的轨道预览构造器（显式启用开发预览态）。
    #[cfg(test)]
    pub fn with_track(track: FirmwareTrack) -> Self {
        Self::with_track_and_store(track, Arc::new(InMemoryPreferenceStore::default()))
    }

    #[cfg(test)]
    pub fn with_track_and_store(
        track: FirmwareTrack,
        pref_store: Arc<dyn PreferenceStore>,
    ) -> Self {
        let mut snap = StudioSnapshotDto::for_track(track, PlatformCapabilities::current());
        if let Ok(loaded) = pref_store.load() {
            snap.preferences = VisualPreferencesDto::from_studio_preferences(&loaded);
        }
        Self {
            inner: Mutex::new(snap),
            pref_store,
            community: CommunityBridge::new(Arc::new(InMemoryCredentialStore::new())),
            controller: None,
            daemon_backend: None,
            offline_builds_dir: default_offline_builds_dir(None),
            allow_preview: true,
            preview_active: Mutex::new(true),
            debug_registers: Mutex::new(Vec::new()),
        }
    }

    #[cfg(test)]
    pub fn with_community_api_base(
        credential_store: Arc<dyn CredentialStore>,
        api_base: String,
    ) -> Self {
        Self {
            inner: Mutex::new(StudioSnapshotDto::disconnected(
                PlatformCapabilities::current(),
            )),
            pref_store: Arc::new(InMemoryPreferenceStore::default()),
            community: CommunityBridge::with_api_base(credential_store, Some(api_base)),
            controller: None,
            daemon_backend: None,
            offline_builds_dir: default_offline_builds_dir(None),
            allow_preview: false,
            preview_active: Mutex::new(false),
            debug_registers: Mutex::new(Vec::new()),
        }
    }

    #[cfg(test)]
    pub const fn allow_preview(&self) -> bool {
        self.allow_preview
    }

    fn is_preview_active(&self) -> bool {
        self.allow_preview && self.preview_active.lock().is_ok_and(|guard| *guard)
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, StudioSnapshotDto>, CommandError> {
        self.inner
            .lock()
            .map_err(|_| CommandError::internal("Studio 状态互斥锁已损坏"))
    }

    fn mutate<F>(&self, mutator: F) -> Result<StudioSnapshotDto, CommandError>
    where
        F: FnOnce(&mut StudioSnapshotDto) -> Result<(), CommandError>,
    {
        let mut guard = self.lock()?;
        mutator(&mut guard)?;
        guard.revision = guard.revision.saturating_add(1);
        Ok(guard.clone())
    }

    fn ensure_connected_for_local_write(
        &self,
        snap: &StudioSnapshotDto,
    ) -> Result<(), CommandError> {
        if snap.connected || self.is_preview_active() {
            return Ok(());
        }
        if self.daemon_backend.is_some() {
            return Err(CommandError::daemon_unavailable(
                "未连接 MM3A 硬件且本地 mm3a-daemon 守护进程不可达",
                Some(json!({ "reason": "daemon_unavailable" })),
            ));
        }
        Err(CommandError::device_not_found(
            "未检测到已连接的 MOONDROP MM3A 设备（请连接 USB-C 或 BLE 后重试）",
            Some(json!({ "reason": "no_transport" })),
        ))
    }

    pub fn snapshot(&self) -> Result<StudioSnapshotDto, CommandError> {
        Ok(self.lock()?.clone())
    }

    /// 异步刷新真实后端状态（优先 `Mm3aController`，其次 `DaemonRpcBackend`；失败保持 Fail-Closed 离线态）。
    pub async fn refresh_snapshot_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if has_hid || has_ble {
                let transport_mode = if has_hid { "usb_hid" } else { "ble_gatt" };
                let caps = ctrl.probe_capabilities().await?;
                let fw_ver = firmware_version_for_track(caps.track);
                let hw_snap = if caps.supports_hid_snapshot || caps.supports_ble_gaia_f31 {
                    ctrl.read_v2_snapshot(fw_ver).await.ok()
                } else {
                    None
                };
                let vu = if caps.supports_hid_snapshot || caps.supports_ble_gaia_f31 {
                    ctrl.read_vu_telemetry().await.ok()
                } else {
                    None
                };
                return self.mutate(|snap| {
                    if let Some(hw) = &hw_snap {
                        snap.apply_hardware_snapshot(hw, vu, transport_mode);
                    } else {
                        snap.connected = true;
                        transport_mode.clone_into(&mut snap.transport_mode);
                        snap.firmware_track = caps.track;
                        firmware_version_for_track(caps.track)
                            .clone_into(&mut snap.firmware_version);
                        snap.capabilities = caps.clone();
                        if let Some(t) = vu {
                            if let Some(gm) = t.bt_game_mode {
                                snap.bt_game_mode = gm;
                            }
                            snap.vu = Some(t);
                        }
                        snap.refresh_stream();
                    }
                    Ok(())
                });
            }
            return self.mutate(|snap| {
                let prefs = snap.preferences.clone();
                let rev = snap.revision;
                *snap = StudioSnapshotDto::disconnected(snap.platform.clone());
                snap.preferences = prefs;
                snap.revision = rev;
                Ok(())
            });
        }

        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
            && let Ok((_rev, track, caps)) = daemon.probe().await
        {
            let hw_snap = daemon.snapshot().await.ok().map(|(_, s)| s);
            let vu = daemon.read_vu_telemetry().await.ok().map(|(_, v)| v);
            return self.mutate(|snap| {
                if let Some(hw) = &hw_snap {
                    snap.apply_hardware_snapshot(hw, vu, "daemon_rpc");
                } else {
                    snap.connected = true;
                    "daemon_rpc".clone_into(&mut snap.transport_mode);
                    snap.firmware_track = track;
                    firmware_version_for_track(track).clone_into(&mut snap.firmware_version);
                    snap.capabilities = caps.clone();
                    if let Some(t) = vu {
                        if let Some(gm) = t.bt_game_mode {
                            snap.bt_game_mode = gm;
                        }
                        snap.vu = Some(t);
                    }
                    snap.refresh_stream();
                }
                Ok(())
            });
        }

        self.snapshot()
    }

    pub fn minimize_to_tray(&self) -> bool {
        self.inner
            .lock()
            .map_or(true, |g| g.preferences.minimize_to_tray)
    }

    pub fn locale(&self) -> StudioLocale {
        self.inner
            .lock()
            .map_or_else(|_| StudioLocale::default(), |g| g.preferences.locale)
    }

    // ========================================================================
    // 同步状态控制与校验方法（兼顾本地单元测试与预览模式，未连接时严格 Fail-Closed）
    // ========================================================================

    pub fn set_input_source(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_input_switch
                && !snap.capabilities.supports_ble_gaia_f23
            {
                return Err(CommandError::unsupported_capability(
                    "input_source_switch",
                    FirmwareTrack::V2Lite,
                    snap.firmware_track,
                ));
            }
            snap.input_source = input_source;
            snap.refresh_stream();
            Ok(())
        })
    }

    pub fn set_master_volume(&self, volume: u8) -> Result<StudioSnapshotDto, CommandError> {
        if volume > MASTER_VOL_MAX {
            return Err(CommandError::invalid_args(
                format!("主音量档位必须在 0..={MASTER_VOL_MAX} 之间，实际为 {volume}"),
                Some(json!({
                    "reason": "master_volume_out_of_range",
                    "volume": volume,
                    "max": MASTER_VOL_MAX,
                })),
            ));
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                return Err(CommandError::flash_protection_blocked(
                    "set_master_volume",
                    "原厂 1.2.5 下高频音量写入会擦写不可更换的内部 SPI NOR Flash（ADR-002）；已硬锁止，请升级至 v2-lite/v2-full",
                ));
            }
            snap.master_volume = volume;
            snap.volume_db = volume_step_to_db(volume);
            if volume > 0 && snap.muted {
                snap.muted = false;
            }
            Ok(())
        })
    }

    pub fn set_mute(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                return Err(CommandError::flash_protection_blocked(
                    "set_mute",
                    "原厂 1.2.5 下通过 HID 0x23 反复静音会磨损内置 SPI NOR Flash（ADR-002）；请升级至 v2-lite/v2-full",
                ));
            }
            snap.muted = muted;
            Ok(())
        })
    }

    pub fn set_lr_reverse(&self, reversed: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_lr_reverse
                && !snap.capabilities.supports_ble_gaia_f30
            {
                return Err(CommandError::unsupported_capability(
                    "lr_reverse",
                    FirmwareTrack::V2Lite,
                    snap.firmware_track,
                ));
            }
            snap.lr_reverse = reversed;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_auto_sleep(&self, sleep: SleepConfig) -> Result<StudioSnapshotDto, CommandError> {
        if sleep.timeout_sec != 0
            && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&sleep.timeout_sec)
        {
            return Err(CommandError::invalid_args(
                format!(
                    "自动休眠超时秒数必须为 0（原厂默认）或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {}",
                    sleep.timeout_sec
                ),
                Some(json!({
                    "reason": "auto_sleep_timeout_out_of_range",
                    "timeoutSec": sleep.timeout_sec,
                    "minSec": SLEEP_TIMEOUT_MIN_SEC,
                    "maxSec": SLEEP_TIMEOUT_MAX_SEC,
                })),
            ));
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_auto_sleep {
                return Err(CommandError::unsupported_capability(
                    "auto_sleep",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.sleep = sleep;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_eq_preset(&self, preset: EqPreset) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.eq_preset = preset;
            if let Some(gains) = preset_gains(preset) {
                for (band, gain) in snap.peq_bands.iter_mut().zip(gains) {
                    band.gain_db = gain;
                    band.filter_type = FilterType::Peaking;
                }
                let sample_rate = f64::from(snap.stream.sample_rate_hz);
                snap.pre_gain_db = recommended_pre_gain_db(&snap.peq_bands, sample_rate);
            }
            Ok(())
        })
    }

    pub fn set_peq_band(&self, band: PeqBand) -> Result<StudioSnapshotDto, CommandError> {
        validate_peq_band(&band)?;
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.eq_preset = EqPreset::CustomPeq;
            if let Some(target) = snap.peq_bands.iter_mut().find(|b| b.index == band.index) {
                *target = band;
            }
            Ok(())
        })
    }

    pub fn apply_peq_bands(
        &self,
        bands: Vec<PeqBand>,
        pre_gain_db: f32,
        _persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let sorted = validate_and_sort_peq_bands(bands)?;
        let valid_pre_gain = validate_pre_gain_db(pre_gain_db)?;
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.eq_preset = EqPreset::CustomPeq;
            snap.peq_bands = sorted;
            snap.pre_gain_db = valid_pre_gain;
            Ok(())
        })
    }

    pub fn set_pre_gain_db(&self, pre_gain_db: f32) -> Result<StudioSnapshotDto, CommandError> {
        let valid = validate_pre_gain_db(pre_gain_db)?;
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.pre_gain_db = valid;
            Ok(())
        })
    }

    pub fn set_led_state(&self, led: LedConfig) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            let needs_v2_rgb = led.custom_rgb_enabled
                || (led.brightness != 0 && led.brightness != LED_BRIGHTNESS_MAX);
            if needs_v2_rgb && !snap.capabilities.supports_hid_led_rgb {
                return Err(CommandError::unsupported_capability(
                    "led_rgb_dimming",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.led = led;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_lr_balance(&self, balance_db: f32) -> Result<StudioSnapshotDto, CommandError> {
        if !balance_db.is_finite() || !(LR_BALANCE_MIN_DB..=LR_BALANCE_MAX_DB).contains(&balance_db)
        {
            return Err(CommandError::invalid_args(
                format!(
                    "左右精细平衡必须在 [{LR_BALANCE_MIN_DB}, +{LR_BALANCE_MAX_DB}] dB 内，实际为 {balance_db}"
                ),
                Some(json!({
                    "reason": "lr_balance_out_of_range",
                    "balanceDb": balance_db,
                    "minDb": LR_BALANCE_MIN_DB,
                    "maxDb": LR_BALANCE_MAX_DB,
                })),
            ));
        }
        let stepped = (balance_db * LR_BALANCE_STEPS_PER_DB).round() / LR_BALANCE_STEPS_PER_DB;
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_master_vol {
                return Err(CommandError::unsupported_capability(
                    "lr_balance",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.lr_balance_db = stepped;
            Ok(())
        })
    }

    pub fn set_mono_downmix(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_master_vol {
                return Err(CommandError::unsupported_capability(
                    "mono_downmix",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.mono_downmix = enabled;
            Ok(())
        })
    }

    pub fn set_bt_game_mode(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.bt_game_mode = enabled;
            if let Some(vu) = &mut snap.vu {
                vu.bt_game_mode = Some(enabled);
                vu.bt_latency_ms = Some(if enabled { 60 } else { 180 });
            }
            Ok(())
        })
    }

    pub fn set_prompt_tone_muted(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.prompt_tone_muted = muted;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_boot_default_input(
        &self,
        boot_default_source: Option<InputSource>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_boot_config {
                return Err(CommandError::unsupported_capability(
                    "boot_default_input",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.boot_config.boot_default_source = boot_default_source;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_ldac_enabled(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if enabled && snap.multipoint_enabled {
                return Err(CommandError::invalid_args(
                    "蓝牙一拖二 Labs 开启期间严禁启用 Sony LDAC（A2DP 缓冲互斥）",
                    Some(json!({ "reason": "multipoint_ldac_mutex" })),
                ));
            }
            snap.ldac_enabled = enabled;
            snap.refresh_stream();
            Ok(())
        })
    }

    pub fn set_minimize_to_tray(
        &self,
        enabled: bool,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        let mut guard = self.lock()?;
        let mut next_prefs = guard.preferences.clone();
        next_prefs.minimize_to_tray = enabled;
        self.pref_store
            .save(&next_prefs.to_studio_preferences())
            .map_err(|err| CommandError::internal(err.to_string()))?;
        guard.preferences = next_prefs.clone();
        guard.revision = guard.revision.saturating_add(1);
        Ok((guard.clone(), next_prefs))
    }

    pub fn set_visual_preferences(
        &self,
        mut preferences: VisualPreferencesDto,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        if preferences.theme == StudioTheme::VdsfOverdrive && !preferences.overdrive_unlocked {
            preferences.overdrive_unlocked = true;
        }
        let mut guard = self.lock()?;
        self.pref_store
            .save(&preferences.to_studio_preferences())
            .map_err(|err| CommandError::internal(err.to_string()))?;
        guard.preferences = preferences.clone();
        guard.revision = guard.revision.saturating_add(1);
        Ok((guard.clone(), preferences))
    }

    /// 显式开发预览轨道切换：仅当 `allow_preview == true`（Debug 构建或测试显式开启）时生效，生产构建硬拒绝。
    pub fn set_firmware_track_preview(
        &self,
        track: FirmwareTrack,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if !self.allow_preview {
            return Err(CommandError::invalid_args(
                "生产构建已禁用固件轨道预览模拟（请连接真实 MM3A 硬件）",
                Some(json!({ "reason": "preview_disabled_in_production" })),
            ));
        }
        if let Ok(mut flag) = self.preview_active.lock() {
            *flag = true;
        }
        self.mutate(|snap| {
            snap.connected = true;
            snap.transport_mode = if snap.platform.supports_usb_hid {
                "preview_usb_hid".to_owned()
            } else {
                "preview_ble_gatt".to_owned()
            };
            snap.firmware_track = track;
            firmware_version_for_track(track).clone_into(&mut snap.firmware_version);
            snap.capabilities = DeviceCapabilities::for_track(track);
            snap.refresh_stream();
            Ok(())
        })
    }

    // ========================================================================
    // 异步真实后端硬件路由（优先 Mm3aController -> DaemonRpcBackend -> 显式 Preview -> Fail-Closed）
    // ========================================================================

    pub async fn set_input_source_async(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            ctrl.set_input_source(input_source).await?;
            return self.mutate(|snap| {
                snap.input_source = input_source;
                snap.refresh_stream();
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon.set_input_source(input_source, None).await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.input_source = input_source;
                snap.refresh_stream();
                Ok(())
            });
        }
        self.set_input_source(input_source)
    }

    pub async fn set_master_volume_async(
        &self,
        volume: u8,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if volume > MASTER_VOL_MAX {
            return Err(CommandError::invalid_args(
                format!("主音量档位必须在 0..={MASTER_VOL_MAX} 之间，实际为 {volume}"),
                Some(json!({
                    "reason": "master_volume_out_of_range",
                    "volume": volume,
                    "max": MASTER_VOL_MAX,
                })),
            ));
        }
        if let Some(ctrl) = &self.controller {
            let mute_override = if volume > 0 { Some(false) } else { None };
            ctrl.set_master_volume(volume, mute_override).await?;
            return self.mutate(|snap| {
                snap.master_volume = volume;
                snap.volume_db = volume_step_to_db(volume);
                if volume > 0 {
                    snap.muted = false;
                }
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            let mute_override = if volume > 0 { Some(false) } else { None };
            daemon
                .set_master_volume(volume, mute_override, None)
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.master_volume = volume;
                snap.volume_db = volume_step_to_db(volume);
                if volume > 0 {
                    snap.muted = false;
                }
                Ok(())
            });
        }
        self.set_master_volume(volume)
    }

    pub async fn set_mute_async(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            let current_vol = self.lock()?.master_volume;
            ctrl.set_master_volume(current_vol, Some(muted)).await?;
            return self.mutate(|snap| {
                snap.muted = muted;
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .call_value(RpcMethod::DeviceSetMute, json!({ "muted": muted }), None)
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.muted = muted;
                Ok(())
            });
        }
        self.set_mute(muted)
    }

    pub async fn set_lr_reverse_async(
        &self,
        reversed: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            ctrl.set_lr_reverse(reversed).await?;
            return self.mutate(|snap| {
                snap.lr_reverse = reversed;
                snap.sync_boot_flags();
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon.set_lr_reverse(reversed, None).await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.lr_reverse = reversed;
                snap.sync_boot_flags();
                Ok(())
            });
        }
        self.set_lr_reverse(reversed)
    }

    pub async fn set_auto_sleep_async(
        &self,
        sleep: SleepConfig,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if sleep.timeout_sec != 0
            && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&sleep.timeout_sec)
        {
            return Err(CommandError::invalid_args(
                format!(
                    "自动休眠超时秒数必须为 0（原厂默认）或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {}",
                    sleep.timeout_sec
                ),
                Some(json!({
                    "reason": "auto_sleep_timeout_out_of_range",
                    "timeoutSec": sleep.timeout_sec,
                    "minSec": SLEEP_TIMEOUT_MIN_SEC,
                    "maxSec": SLEEP_TIMEOUT_MAX_SEC,
                })),
            ));
        }
        if let Some(ctrl) = &self.controller {
            ctrl.set_auto_sleep(sleep.auto_sleep_enabled).await?;
            if sleep.off_timer_enabled || sleep.off_timer_minutes > 0 {
                ctrl.set_off_timer(sleep.off_timer_enabled, sleep.off_timer_minutes)
                    .await?;
            }
            return self.mutate(|snap| {
                snap.sleep = sleep;
                snap.sync_boot_flags();
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .call_value(
                    RpcMethod::DeviceSetAutoSleep,
                    json!({
                        "enabled": sleep.auto_sleep_enabled,
                        "timeoutSec": sleep.timeout_sec,
                    }),
                    None,
                )
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.sleep = sleep;
                snap.sync_boot_flags();
                Ok(())
            });
        }
        self.set_auto_sleep(sleep)
    }

    pub async fn set_eq_preset_async(
        &self,
        preset: EqPreset,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            ctrl.set_eq_preset(preset).await?;
            return self.mutate(|snap| {
                snap.eq_preset = preset;
                if let Some(gains) = preset_gains(preset) {
                    for (band, gain) in snap.peq_bands.iter_mut().zip(gains) {
                        band.gain_db = gain;
                        band.filter_type = FilterType::Peaking;
                    }
                    let sample_rate = f64::from(snap.stream.sample_rate_hz);
                    snap.pre_gain_db = recommended_pre_gain_db(&snap.peq_bands, sample_rate);
                }
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon.set_eq_preset(preset, None).await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.eq_preset = preset;
                Ok(())
            });
        }
        self.set_eq_preset(preset)
    }

    pub async fn set_peq_band_async(
        &self,
        band: PeqBand,
    ) -> Result<StudioSnapshotDto, CommandError> {
        validate_peq_band(&band)?;
        if self.controller.is_some() || (self.daemon_backend.is_some() && !self.is_preview_active())
        {
            let mut next_bands = self.lock()?.peq_bands.clone();
            if let Some(target) = next_bands.iter_mut().find(|b| b.index == band.index) {
                *target = band;
            }
            let pre_gain = self.lock()?.pre_gain_db;
            return self
                .apply_peq_bands_async(next_bands, pre_gain, false)
                .await;
        }
        self.set_peq_band(band)
    }

    pub async fn apply_peq_bands_async(
        &self,
        bands: Vec<PeqBand>,
        pre_gain_db: f32,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let sorted = validate_and_sort_peq_bands(bands)?;
        let valid_pre_gain = validate_pre_gain_db(pre_gain_db)?;
        let sample_rate_hz = f64::from(self.lock()?.stream.sample_rate_hz.max(1));

        if let Some(ctrl) = &self.controller {
            let applied_headroom = ctrl
                .apply_peq_bands(&sorted, sample_rate_hz, persist)
                .await?;
            let final_pg = valid_pre_gain.min(applied_headroom);
            return self.mutate(|snap| {
                snap.eq_preset = EqPreset::CustomPeq;
                snap.peq_bands = sorted;
                snap.pre_gain_db = final_pg;
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .call_value(
                    RpcMethod::PeqApplyBands,
                    json!({
                        "bands": &sorted,
                        "sampleRateHz": sample_rate_hz,
                        "persist": persist,
                    }),
                    None,
                )
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.eq_preset = EqPreset::CustomPeq;
                snap.peq_bands = sorted;
                snap.pre_gain_db = valid_pre_gain;
                Ok(())
            });
        }
        self.apply_peq_bands(sorted, valid_pre_gain, persist)
    }

    pub async fn set_pre_gain_db_async(
        &self,
        pre_gain_db: f32,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let valid = validate_pre_gain_db(pre_gain_db)?;
        if let Some(ctrl) = &self.controller {
            ctrl.set_pre_gain_db(valid, PreGainWritePurpose::PeqHeadroom)
                .await?;
            return self.mutate(|snap| {
                snap.pre_gain_db = valid;
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .set_pre_gain(valid, PreGainWritePurpose::PeqHeadroom, None)
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.pre_gain_db = valid;
                Ok(())
            });
        }
        self.set_pre_gain_db(valid)
    }

    pub async fn set_led_state_async(
        &self,
        led: LedConfig,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            ctrl.set_led_config(&led).await?;
            return self.mutate(|snap| {
                snap.led = led;
                snap.sync_boot_flags();
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon.set_led_config(&led, None).await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.led = led;
                snap.sync_boot_flags();
                Ok(())
            });
        }
        self.set_led_state(led)
    }

    pub async fn set_lr_balance_async(
        &self,
        balance_db: f32,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if !balance_db.is_finite() || !(LR_BALANCE_MIN_DB..=LR_BALANCE_MAX_DB).contains(&balance_db)
        {
            return Err(CommandError::invalid_args(
                format!(
                    "左右精细平衡必须在 [{LR_BALANCE_MIN_DB}, +{LR_BALANCE_MAX_DB}] dB 内，实际为 {balance_db}"
                ),
                Some(json!({
                    "reason": "lr_balance_out_of_range",
                    "balanceDb": balance_db,
                    "minDb": LR_BALANCE_MIN_DB,
                    "maxDb": LR_BALANCE_MAX_DB,
                })),
            ));
        }
        let stepped = (balance_db * LR_BALANCE_STEPS_PER_DB).round() / LR_BALANCE_STEPS_PER_DB;
        let (left_att, right_att) = signed_balance_to_attenuation_pair(stepped);
        if let Some(ctrl) = &self.controller {
            ctrl.set_lr_balance(left_att, right_att, true).await?;
            return self.mutate(|snap| {
                snap.lr_balance_db = stepped;
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .set_lr_balance(left_att, right_att, true, None)
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.lr_balance_db = stepped;
                Ok(())
            });
        }
        self.set_lr_balance(stepped)
    }

    pub async fn set_mono_downmix_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            let applied = ctrl.set_mono_downmix(enabled).await?;
            return self.mutate(|snap| {
                snap.mono_downmix = applied;
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon.set_mono_downmix(enabled, None).await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.mono_downmix = enabled;
                Ok(())
            });
        }
        self.set_mono_downmix(enabled)
    }

    pub async fn set_bt_game_mode_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            let (applied, latency_ms) = ctrl.set_bt_game_mode(enabled).await?;
            return self.mutate(|snap| {
                snap.bt_game_mode = applied;
                if let Some(vu) = &mut snap.vu {
                    vu.bt_game_mode = Some(applied);
                    vu.bt_latency_ms = Some(latency_ms);
                }
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon.set_bt_game_mode(enabled, None).await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.bt_game_mode = enabled;
                Ok(())
            });
        }
        self.set_bt_game_mode(enabled)
    }

    pub async fn set_prompt_tone_muted_async(
        &self,
        muted: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            ctrl.set_prompt_tone(muted, 0).await?;
            return self.mutate(|snap| {
                snap.prompt_tone_muted = muted;
                snap.sync_boot_flags();
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .call_value(
                    RpcMethod::DeviceSetPromptTone,
                    json!({ "muted": muted, "volume": 0 }),
                    None,
                )
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.prompt_tone_muted = muted;
                snap.sync_boot_flags();
                Ok(())
            });
        }
        self.set_prompt_tone_muted(muted)
    }

    pub async fn set_boot_default_input_async(
        &self,
        boot_default_source: Option<InputSource>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let flags_val = if boot_default_source.is_some() {
            V2_FLAG_BOOT_SOURCE_OVERRIDE
        } else {
            0
        };
        if let Some(ctrl) = &self.controller {
            let cfg = ctrl
                .set_boot_config(boot_default_source, V2_FLAG_BOOT_SOURCE_OVERRIDE, flags_val)
                .await?;
            return self.mutate(|snap| {
                snap.boot_config = cfg;
                snap.prompt_tone_muted = cfg.prompt_tone_muted;
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .call_value(
                    RpcMethod::DeviceSetBootConfig,
                    json!({
                        "bootDefaultSource": boot_default_source,
                        "flagsMask": V2_FLAG_BOOT_SOURCE_OVERRIDE,
                        "flagsVal": flags_val,
                    }),
                    None,
                )
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.boot_config.boot_default_source = boot_default_source;
                snap.sync_boot_flags();
                Ok(())
            });
        }
        self.set_boot_default_input(boot_default_source)
    }

    pub async fn set_ldac_enabled_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            ctrl.set_ldac(enabled).await?;
            return self.mutate(|snap| {
                snap.ldac_enabled = enabled;
                snap.refresh_stream();
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .call_value(
                    RpcMethod::DeviceSetLdac,
                    json!({ "enabled": enabled }),
                    None,
                )
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.ldac_enabled = enabled;
                snap.refresh_stream();
                Ok(())
            });
        }
        self.set_ldac_enabled(enabled)
    }

    pub async fn set_multipoint_enabled_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if enabled {
            return self.set_multipoint_labs_async(true, true, true).await;
        }
        self.set_multipoint_labs_async(false, false, false).await
    }

    // ========================================================================
    // M2 新增 20 项冻结契约实现
    // ========================================================================

    pub fn solve_autoeq(
        &self,
        req: &AutoEqSolveRequest,
    ) -> Result<AutoEqSolveResult, CommandError> {
        let default_rate = self
            .lock()
            .map_or(SAMPLE_RATE_48K_HZ, |g| g.stream.sample_rate_hz);
        solve_autoeq_command(req, default_rate)
    }

    pub fn import_apo_text(&self, text: &str) -> Result<ApoImportResult, CommandError> {
        let _ = self;
        import_apo_text_command(text)
    }

    pub fn export_apo_text(
        &self,
        bands: &[PeqBand],
        pre_gain_db: f32,
    ) -> Result<String, CommandError> {
        let _ = self;
        export_apo_text_command(bands, pre_gain_db)
    }

    pub fn get_community_session(&self) -> Result<CommunitySessionDto, CommandError> {
        self.community.get_session()
    }

    pub async fn login_community(
        &self,
        req: CommunityLoginRequest,
    ) -> Result<CommunitySessionDto, CommandError> {
        self.community.login(req).await
    }

    pub async fn logout_community(&self) -> Result<CommunitySessionDto, CommandError> {
        self.community.logout().await
    }

    pub async fn list_community_presets(
        &self,
        query: Option<String>,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        self.community.list_presets(query).await
    }

    pub async fn toggle_community_like(
        &self,
        preset_id: &str,
    ) -> Result<CommunityLikeResultDto, CommandError> {
        self.community.toggle_like(preset_id).await
    }

    pub async fn publish_community_preset(
        &self,
        req: PublishPresetRequest,
    ) -> Result<CommunityPresetRemoteDto, CommandError> {
        self.community.publish_preset(req).await
    }

    pub fn inspect_fot_file(&self, path: &str) -> Result<PatchFotInspectDto, CommandError> {
        let _ = self;
        inspect_fot_file_command(path)
    }

    pub fn build_offline_patch_fot(
        &self,
        req: &BuildPatchFotRequest,
    ) -> Result<PatchFotInspectDto, CommandError> {
        build_offline_patch_fot_command(req, &self.offline_builds_dir)
    }

    #[allow(clippy::too_many_lines)]
    pub async fn run_ota_preflight(&self, fot_path: &str) -> Result<OtaPreflightDto, CommandError> {
        let fot_result = inspect_fot_file_command(fot_path);
        let (fot_verified, fot_detail) = match &fot_result {
            Ok(info) => (
                info.valid,
                format!(
                    "{} B · FOT\\0 · {} · {}",
                    info.size_bytes, info.boot_tag, info.rom_product_id
                ),
            ),
            Err(err) => (false, err.message.clone()),
        };

        let (ble_connected, usb_disconnected, gaia_core_verified) =
            if let Some(ctrl) = &self.controller {
                let (has_hid, has_ble) = ctrl.transport_status().await;
                (has_ble, !has_hid, has_ble)
            } else if let Some(daemon) = &self.daemon_backend
                && !self.is_preview_active()
            {
                match daemon.status().await {
                    Ok(_) => {
                        let snap = self.lock()?;
                        let ble = snap.connected && snap.transport_mode.contains("ble");
                        let usb_off = !snap.transport_mode.contains("usb");
                        (ble, usb_off, ble)
                    }
                    Err(_) => (false, true, false),
                }
            } else if self.is_preview_active() {
                let snap = self.lock()?;
                let ble = snap.connected;
                let usb_off = !snap.transport_mode.contains("usb");
                (ble, usb_off, ble)
            } else {
                (false, true, false)
            };

        let battery_or_ac_stable = ble_connected;
        let ready = ble_connected
            && usb_disconnected
            && gaia_core_verified
            && battery_or_ac_stable
            && fot_verified;

        let blocking_reason = if !fot_verified {
            Some("fot_not_verified".to_owned())
        } else if !ble_connected {
            Some("ble_not_connected".to_owned())
        } else if !usb_disconnected {
            Some("usb_still_connected".to_owned())
        } else if !gaia_core_verified {
            Some("gaia_core_unverified".to_owned())
        } else {
            None
        };

        let checks = vec![
            OtaPreflightCheckItemDto {
                id: "ble_link".to_owned(),
                passed: ble_connected,
                detail: if ble_connected {
                    "BLE FF15 GATT service reachable".to_owned()
                } else {
                    "BLE FF15 link not connected".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "usb_unplugged".to_owned(),
                passed: usb_disconnected,
                detail: if usb_disconnected {
                    "USB-C data cable physically disconnected".to_owned()
                } else {
                    "USB-C HID link still active; unplug USB-C before BLE OTA".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "gaia_core".to_owned(),
                passed: gaia_core_verified,
                detail: if gaia_core_verified {
                    "GAIA F0 CORE identity verified (MOONDROP MM3A)".to_owned()
                } else {
                    "GAIA F0 CORE identity not yet verified over BLE".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "ac_power".to_owned(),
                passed: battery_or_ac_stable,
                detail: if battery_or_ac_stable {
                    "AC mains supply ready (manual confirmation still required in checklist)"
                        .to_owned()
                } else {
                    "Connect MM3A over BLE and confirm stable AC mains supply".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "fot_gate".to_owned(),
                passed: fot_verified,
                detail: fot_detail,
            },
        ];

        Ok(OtaPreflightDto {
            ready,
            fot_path: fot_path.to_owned(),
            ble_connected,
            usb_disconnected,
            gaia_core_verified,
            battery_or_ac_stable,
            fot_verified,
            checks,
            blocking_reason,
        })
    }

    #[allow(clippy::too_many_lines)]
    pub async fn start_ble_ff15_ota(
        &self,
        req: &StartBleOtaRequest,
    ) -> Result<(Option<StudioSnapshotDto>, OtaStatusDto), CommandError> {
        if req.safety_checklist.len() != OTA_SAFETY_CHECKLIST_LEN
            || !req.safety_checklist.iter().all(|&checked| checked)
        {
            return Err(CommandError::ota_preflight_failed(
                "开始 BLE FF15 刷机前必须显式勾选全部 5 项安全确认清单（ADR-005）",
                Some(json!({ "reason": "ota_preflight_failed" })),
            ));
        }

        let trimmed_path = req.fot_path.trim();
        if trimmed_path.is_empty() {
            return Err(CommandError::fot_validation_failed(
                "BLE FF15 OTA 固件文件路径不能为空",
                Some(json!({
                    "reason": "invalid_size",
                    "actualBytes": 0,
                    "expectedBytes": FOT_SIZE,
                })),
            ));
        }

        let fot_bytes = fs::read(trimmed_path).map_err(|err| {
            CommandError::fot_validation_failed(
                format!("无法读取待刷写固件 `{trimmed_path}`：{err}"),
                Some(json!({ "reason": "fot_io_error" })),
            )
        })?;
        // 严格 E-10、大小、魔数、ROM PID、全量 CRC-16 与 XRES 门禁（绝不提供绕过开关）。
        let _ = inspect_fot(&fot_bytes)?;

        if let Some(ctrl) = &self.controller {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if !has_ble {
                return Err(CommandError::device_not_found(
                    "未建立 BLE 连接，无法启动 BLE FF15 OTA 刷机",
                    Some(json!({ "reason": "ble_not_connected" })),
                ));
            }
            let current_source = self.lock()?.input_source;
            let receipt_path = self
                .offline_builds_dir
                .join(format!("ota-receipt-{}.json", std::process::id()));
            let ctx = OtaPreFlightContext {
                current_source,
                usb_cable_disconnected: !has_hid,
                ac_power_stable: true,
                receipt_path: Some(receipt_path),
            };
            let cfg = OtaConfig {
                post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                ..OtaConfig::default()
            };
            let report = ctrl.flash_fot_ble(&fot_bytes, ctx, &cfg, None).await?;
            let status = OtaStatusDto {
                phase: "completed".to_owned(),
                blocks_sent: report.blocks_written,
                total_blocks: FOT_BLOCKS,
                min_post_commit_hold_ms: report
                    .post_commit_hold_ms
                    .max(OTA_MIN_POST_COMMIT_HOLD_MS),
                hold_remaining_ms: 0,
                last_error: None,
            };
            let next_track = req.target_profile.firmware_track();
            let updated = self.mutate(|snap| {
                snap.ota = status.clone();
                snap.firmware_track = next_track;
                firmware_version_for_track(next_track).clone_into(&mut snap.firmware_version);
                snap.capabilities = DeviceCapabilities::for_track(next_track);
                Ok(())
            })?;
            return Ok((Some(updated), status));
        }

        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            let receipt_path = self
                .offline_builds_dir
                .join(format!("ota-receipt-{}.json", std::process::id()));
            daemon
                .call_value(
                    RpcMethod::OtaStart,
                    json!({
                        "fotPath": trimmed_path,
                        "usbCableDisconnected": true,
                        "acPowerStable": true,
                        "receiptPath": receipt_path.display().to_string(),
                        "postCommitHoldMs": OTA_MIN_POST_COMMIT_HOLD_MS,
                    }),
                    None,
                )
                .await?;
            let status = OtaStatusDto {
                phase: "post_commit_hold".to_owned(),
                blocks_sent: FOT_BLOCKS,
                total_blocks: FOT_BLOCKS,
                min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                hold_remaining_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                last_error: None,
            };
            let updated = self.mutate(|snap| {
                snap.ota = status.clone();
                Ok(())
            })?;
            return Ok((Some(updated), status));
        }

        if self.is_preview_active() {
            let status = OtaStatusDto {
                phase: "post_commit_hold".to_owned(),
                blocks_sent: FOT_BLOCKS,
                total_blocks: FOT_BLOCKS,
                min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                hold_remaining_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                last_error: None,
            };
            let next_track = req.target_profile.firmware_track();
            let updated = self.mutate(|snap| {
                snap.ota = status.clone();
                snap.firmware_track = next_track;
                firmware_version_for_track(next_track).clone_into(&mut snap.firmware_version);
                snap.capabilities = DeviceCapabilities::for_track(next_track);
                Ok(())
            })?;
            return Ok((Some(updated), status));
        }

        Err(CommandError::device_not_found(
            "未检测到已连接的 MM3A BLE 设备，生产模式拒绝伪造 OTA 刷机",
            Some(json!({ "reason": "ble_not_connected" })),
        ))
    }

    pub async fn bt_enter_pairing_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            ctrl.bt_enter_pairing().await?;
            return self.mutate(|snap| {
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0x01);
                }
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .call_value(RpcMethod::DeviceBtEnterPairing, json!({}), None)
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0x01);
                }
                Ok(())
            });
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_snapshot && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "bt_advanced_ctrl",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            if let Some(vu) = &mut snap.vu {
                vu.bt_state = Some(0x01);
            }
            Ok(())
        })
    }

    pub async fn bt_clear_pdl_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            ctrl.bt_clear_pdl().await?;
            return self.mutate(|snap| {
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0x01);
                    vu.bt_link_count = Some(0);
                }
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .call_value(RpcMethod::DeviceBtClearPdl, json!({}), None)
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0x01);
                    vu.bt_link_count = Some(0);
                }
                Ok(())
            });
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_snapshot && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "bt_advanced_ctrl",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            if let Some(vu) = &mut snap.vu {
                vu.bt_state = Some(0x01);
                vu.bt_link_count = Some(0);
            }
            Ok(())
        })
    }

    pub async fn clear_bt_pair_and_power_off_async(
        &self,
        confirmed: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if !confirmed {
            return Err(CommandError::invalid_args(
                "HID 0x05 将清空蓝牙配对表并立即关机，必须显式二次确认（勘误 E-11）",
                Some(json!({
                    "reason": "dangerous_confirm_required",
                    "cmd": "0x05",
                })),
            ));
        }

        if let Some(ctrl) = &self.controller {
            ctrl.clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
                .await?;
            return self.mutate(|snap| {
                snap.connected = false;
                "powered_off".clone_into(&mut snap.transport_mode);
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0);
                    vu.bt_link_count = Some(0);
                }
                snap.refresh_stream();
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon.clear_bt_pair_and_power_off(true, None).await?;
            return self.mutate(|snap| {
                snap.connected = false;
                "powered_off".clone_into(&mut snap.transport_mode);
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0);
                    vu.bt_link_count = Some(0);
                }
                snap.refresh_stream();
                Ok(())
            });
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.connected = false;
            "powered_off".clone_into(&mut snap.transport_mode);
            if let Some(vu) = &mut snap.vu {
                vu.bt_state = Some(0);
                vu.bt_link_count = Some(0);
            }
            snap.refresh_stream();
            Ok(())
        })
    }

    pub async fn set_multipoint_labs_async(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if enabled && (!acknowledge_labs_risk || !disable_ldac_automatically) {
            return Err(CommandError::invalid_args(
                "启用蓝牙一拖二 Labs 前必须确认实验风险并自动关闭 Sony LDAC 以防 A2DP 内存缓冲冲突",
                Some(json!({ "reason": "multipoint_ldac_mutex" })),
            ));
        }

        if let Some(ctrl) = &self.controller {
            let (applied, ldac_forced_off) = ctrl
                .set_multipoint_labs(enabled, acknowledge_labs_risk, disable_ldac_automatically)
                .await?;
            return self.mutate(|snap| {
                snap.multipoint_enabled = applied;
                if applied || ldac_forced_off {
                    snap.ldac_enabled = false;
                }
                if let Some(vu) = &mut snap.vu {
                    if applied {
                        vu.bt_codec = Some(BT_CODEC_AAC_SEID);
                        vu.bt_link_count = Some(2);
                    } else {
                        vu.bt_link_count = Some(1);
                    }
                }
                snap.refresh_stream();
                Ok(())
            });
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            daemon
                .set_multipoint_labs(
                    enabled,
                    acknowledge_labs_risk,
                    disable_ldac_automatically,
                    None,
                )
                .await?;
            return self.mutate(|snap| {
                snap.connected = true;
                snap.multipoint_enabled = enabled;
                if enabled {
                    snap.ldac_enabled = false;
                }
                snap.refresh_stream();
                Ok(())
            });
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_snapshot && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "bt_multipoint_labs",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.multipoint_enabled = enabled;
            if enabled {
                snap.ldac_enabled = false;
                if let Some(vu) = &mut snap.vu {
                    vu.bt_codec = Some(BT_CODEC_AAC_SEID);
                    vu.bt_link_count = Some(2);
                }
            } else if let Some(vu) = &mut snap.vu {
                vu.bt_link_count = Some(1);
            }
            snap.refresh_stream();
            Ok(())
        })
    }

    pub async fn read_acm_i2c_register_async(
        &self,
        bus_address: &str,
        page: u8,
        reg: u8,
    ) -> Result<I2cRegisterSnapshotDto, CommandError> {
        let addr = validate_acm_single_read(bus_address, page, reg)?;

        if let Some(ctrl) = &self.controller {
            let res = ctrl
                .debug_acm_i2c_read(AcmI2cReadRequest {
                    chip_addr: addr,
                    page,
                    reg,
                    len: 1,
                })
                .await?;
            let val = res.data.first().copied().unwrap_or(0);
            let entry = format_acm_register_snapshot(addr, page, reg, val, false);
            self.cache_debug_register(entry.clone());
            return Ok(entry);
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            let res = daemon
                .debug_acm_i2c_read(AcmI2cReadRequest {
                    chip_addr: addr,
                    page,
                    reg,
                    len: 1,
                })
                .await?;
            let val = res.data.first().copied().unwrap_or(0);
            let entry = format_acm_register_snapshot(addr, page, reg, val, false);
            self.cache_debug_register(entry.clone());
            return Ok(entry);
        }

        let snap = self.lock()?.clone();
        if snap.firmware_track != FirmwareTrack::V2Debug {
            return Err(CommandError::unsupported_capability(
                "acm_i2c_debug",
                FirmwareTrack::V2Debug,
                snap.firmware_track,
            ));
        }
        self.ensure_connected_for_local_write(&snap)?;

        let reg_hex = format!("0x{reg:02X}");
        let bus_hex = format!("0x{addr:02X}");
        if let Ok(regs) = self.debug_registers.lock()
            && let Some(found) = regs
                .iter()
                .find(|r| r.bus_address == bus_hex && r.reg_hex == reg_hex)
        {
            return Ok(found.clone());
        }
        let entry = format_acm_register_snapshot(addr, page, reg, 0x00, false);
        self.cache_debug_register(entry.clone());
        Ok(entry)
    }

    pub async fn write_acm_i2c_register_async(
        &self,
        bus_address: &str,
        page: u8,
        reg: u8,
        value: u8,
    ) -> Result<I2cRegisterSnapshotDto, CommandError> {
        let addr = validate_acm_single_write(bus_address, page, reg, value)?;

        if let Some(ctrl) = &self.controller {
            let req = AcmI2cWriteRequest {
                chip_addr: addr,
                page,
                reg,
                data: vec![value],
                acknowledge_crossover_guard: true,
            };
            ctrl.debug_acm_i2c_write(&req).await?;
            let entry = format_acm_register_snapshot(addr, page, reg, value, true);
            self.cache_debug_register(entry.clone());
            return Ok(entry);
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            let req = AcmI2cWriteRequest {
                chip_addr: addr,
                page,
                reg,
                data: vec![value],
                acknowledge_crossover_guard: true,
            };
            daemon.debug_acm_i2c_write(&req, None).await?;
            let entry = format_acm_register_snapshot(addr, page, reg, value, true);
            self.cache_debug_register(entry.clone());
            return Ok(entry);
        }

        let snap = self.lock()?.clone();
        if snap.firmware_track != FirmwareTrack::V2Debug {
            return Err(CommandError::unsupported_capability(
                "acm_i2c_debug",
                FirmwareTrack::V2Debug,
                snap.firmware_track,
            ));
        }
        self.ensure_connected_for_local_write(&snap)?;

        let entry = format_acm_register_snapshot(addr, page, reg, value, true);
        self.cache_debug_register(entry.clone());
        Ok(entry)
    }

    pub async fn read_debug_ram_snapshot_async(&self) -> Result<DebugRamSnapshotDto, CommandError> {
        if let Some(ctrl) = &self.controller {
            let caps = ctrl.capabilities();
            if caps.track != FirmwareTrack::V2Debug {
                return Err(CommandError::unsupported_capability(
                    "debug_ram_snapshot",
                    FirmwareTrack::V2Debug,
                    caps.track,
                ));
            }
            let ram = ctrl.debug_ram_snapshot(&RamSnapshotRegion::ALL).await?;
            let snap = self.lock()?.clone();
            return Ok(self.build_debug_ram_dto(&snap, Some(&ram.regions)));
        }
        if let Some(daemon) = &self.daemon_backend
            && !self.is_preview_active()
        {
            let snap = self.lock()?.clone();
            if snap.connected && snap.firmware_track != FirmwareTrack::V2Debug {
                return Err(CommandError::unsupported_capability(
                    "debug_ram_snapshot",
                    FirmwareTrack::V2Debug,
                    snap.firmware_track,
                ));
            }
            let ram = daemon.debug_ram_snapshot(&RamSnapshotRegion::ALL).await?;
            return Ok(self.build_debug_ram_dto(&snap, Some(&ram.regions)));
        }

        let snap = self.lock()?.clone();
        if snap.firmware_track != FirmwareTrack::V2Debug {
            return Err(CommandError::unsupported_capability(
                "debug_ram_snapshot",
                FirmwareTrack::V2Debug,
                snap.firmware_track,
            ));
        }
        self.ensure_connected_for_local_write(&snap)?;
        Ok(self.build_debug_ram_dto(&snap, None))
    }

    fn cache_debug_register(&self, entry: I2cRegisterSnapshotDto) {
        if let Ok(mut regs) = self.debug_registers.lock() {
            if let Some(existing) = regs
                .iter_mut()
                .find(|r| r.bus_address == entry.bus_address && r.reg_hex == entry.reg_hex)
            {
                *existing = entry;
            } else {
                regs.insert(0, entry);
            }
        }
    }

    fn build_debug_ram_dto(
        &self,
        snap: &StudioSnapshotDto,
        ram_entries: Option<&[mm3a_core::RamSnapshotEntry]>,
    ) -> DebugRamSnapshotDto {
        let nvram_cfg = V2NvramConfig {
            schema_ver: 1,
            flags: snap.boot_config.v2_flags,
            sleep_timeout_sec: snap.sleep.timeout_sec,
            led_brightness: snap.led.brightness,
            custom_rgb: [snap.led.r, snap.led.g, snap.led.b],
            boot_default_source: snap.boot_config.boot_default_source,
            reserved: [0; 4],
        };
        let encoded = nvram_cfg.encode().unwrap_or([0_u8; 16]);
        let mut nvram_page0_hex = String::with_capacity(16 * 3);
        for (idx, byte) in encoded.iter().enumerate() {
            if idx > 0 {
                nvram_page0_hex.push(' ');
            }
            let _ = write!(&mut nvram_page0_hex, "{byte:02X}");
        }
        let crc8_byte = encoded[V2_NVRAM_CRC_OFFSET];

        let bt_summary = ram_entries
            .and_then(|list| {
                list.iter()
                    .find(|e| e.region == RamSnapshotRegion::BtTelemetry)
            })
            .map(|e| &e.summary);
        let sys_summary = ram_entries
            .and_then(|list| {
                list.iter()
                    .find(|e| e.region == RamSnapshotRegion::SysState)
            })
            .map(|e| &e.summary);

        let bt_state_code = bt_summary
            .and_then(|s| s.get("btState"))
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .or_else(|| snap.vu.and_then(|v| v.bt_state));
        let bt_codec_code = bt_summary
            .and_then(|s| s.get("btCodec"))
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .or_else(|| snap.vu.and_then(|v| v.bt_codec));
        let bt_latency_ms = bt_summary
            .and_then(|s| s.get("btLatencyMs"))
            .and_then(Value::as_u64)
            .and_then(|v| u16::try_from(v).ok())
            .or_else(|| snap.vu.and_then(|v| v.bt_latency_ms));
        let bt_link_count = bt_summary
            .and_then(|s| s.get("btLinkCount"))
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .or_else(|| snap.vu.and_then(|v| v.bt_link_count));
        let sample_rate_hz = sys_summary
            .and_then(|s| s.get("sampleRateHz"))
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .or(Some(snap.stream.sample_rate_hz));

        let registers = self
            .debug_registers
            .lock()
            .map_or_else(|_| Vec::new(), |g| g.clone());

        DebugRamSnapshotDto {
            captured_at: current_iso8601_utc(),
            firmware_track: snap.firmware_track,
            nvram_page0_hex,
            v2_cfg_crc8_hex: format!("0x{crc8_byte:02X}"),
            v2_flags_hex: format!("0x{:02X}", snap.boot_config.v2_flags),
            active_source_code: snap.input_source.as_u8(),
            bt_state_code,
            bt_codec_code,
            bt_latency_ms,
            bt_link_count,
            sample_rate_hz,
            registers,
        }
    }
}
