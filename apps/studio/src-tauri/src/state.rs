//! Tauri 应用状态与强类型 IPC DTO（直接复用 `mm3a-protocol` / `mm3a-core` / `mm3a-fot` / `mm3a-daemon` / `mm3a-community` 真相源）。
//!
//! 生产默认初始化严格采用 **Fail-Closed 未连接态**（`connected: false`、`Stock125`、`transport_mode: "disconnected"`），
//! 真实挂载可选的 `Mm3aController` / `DaemonRpcBackend`、`CredentialStore` 与 `FilePreferenceStore`；
//! 开发预览模式（`set_firmware_track_preview`）通过 `allow_preview` 显式开关严格隔离，生产构建下绝不伪造硬件连接或写成功。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mm3a_community::{CredentialStore, InMemoryCredentialStore};
use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, AmbientEffectIntensity, AmbientVisualEffect,
    ClearBtPairConfirmation, CoreError, CustomThemeDefinition, GlassIntensity, GlassSurfaceMode,
    InMemoryPreferenceStore, Mm3aController, NotificationPreferences, OtaConfig,
    OtaPreFlightContext, OtaProgress, OtaState, PreGainWritePurpose, PreferenceStore,
    RamSnapshotRegion, StudioLocale, StudioPreferences, StudioTheme,
};
#[cfg(desktop)]
use mm3a_daemon::{
    DaemonRpcBackend, EventTopic, NativeDiscoverySource, OtaSessionStatus, RpcMethod,
    refresh_native_transports,
};
use mm3a_fot::{FOT_BLOCKS, FOT_SIZE, ROM_PRODUCT_ID, detect_fot_profile_from_bytes, inspect_fot};
use mm3a_protocol::constants::{
    HID_REPORT_ID, HID_REPORT_LEN, LED_BRIGHTNESS_MAX, LR_BALANCE_MAX_DB, LR_BALANCE_MIN_DB,
    LR_BALANCE_STEP_DB, MASTER_VOL_MAX, MASTER_VOL_RANGE_DB, OTA_MIN_POST_COMMIT_HOLD_MS,
    PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX, PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PEQ_GAIN_MAX_DB,
    PEQ_GAIN_MIN_DB, PEQ_Q_MAX, PEQ_Q_MIN, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB, SLEEP_TIMEOUT_MAX_SEC,
    SLEEP_TIMEOUT_MIN_SEC, USB_PID, USB_VID,
};
use mm3a_protocol::{
    BootConfig, DebugRingLog, DeviceCapabilities, DeviceSnapshot, EqPreset, FilterType,
    FirmwareTrack, InputSource, LedConfig, LedMode, MuteAction, PeqBand, PersistenceMode,
    SleepConfig, StereoVuTelemetry, V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE,
    V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LED_VU_RHYTHM, V2_FLAG_LR_REVERSE, V2_FLAG_PROMPT_TONE_MUTED,
    V2_FLAG_USB_KEEPALIVE, V2_NVRAM_CRC_OFFSET, V2NvramConfig, VolumeCommand,
    recommended_pre_gain_db,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[cfg(desktop)]
use crate::bridge::build_offline_patch_fot_command;
use crate::bridge::{
    CommunityBridge, current_iso8601_utc, default_offline_builds_dir, export_apo_text_command,
    format_acm_register_snapshot, import_apo_text_command, inspect_fot_file_command,
    solve_autoeq_command, validate_acm_single_read, validate_acm_single_write,
};
pub use crate::dto::PlatformCapabilities;
use crate::dto::{
    ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult, BuildPatchFotRequest,
    CommunityCommentDto, CommunityFavoriteResultDto, CommunityLikeResultDto, CommunityLoginRequest,
    CommunityPresetRemoteDto, CommunityRegionDto, CommunityRegisterRequest,
    CommunityRegisterResultDto, CommunitySessionDto, CommunityTagDto, DebugRamSnapshotDto,
    DebugRingEventDto, FrPointDto, I2cRegisterSnapshotDto, OfficialFrCatalogDto,
    OtaPreflightCheckItemDto, OtaPreflightDto, PatchFotInspectDto, PublishPresetRequest,
    StartBleOtaRequest, SwitchActionPayload, SwitchPersistenceRequest,
};
use crate::error::CommandError;
use crate::switch_policy::{SwitchPersistenceMode, resolve_switch_persistence_for_track};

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
#[cfg(desktop)]
const OTA_TRACKER_POLL_INTERVAL_MS: u64 = 120;
#[cfg(desktop)]
const OTA_TRACKER_MAX_CONSECUTIVE_ERRORS: u8 = 5;
#[cfg(all(desktop, test))]
const DAEMON_RECONNECT_INITIAL_MS: u64 = 1_000;
#[cfg(all(desktop, test))]
const DAEMON_RECONNECT_MAX_MS: u64 = 10_000;
#[cfg(desktop)]
const DIRECT_DISCOVERY_POLL_INTERVAL_MS: u64 = 3_000;
#[cfg(desktop)]
const DIRECT_DISCOVERY_BLE_SCAN_EVERY_TICKS: u64 = 3;
/// 首帧快照遇到后台在途快速 USB 探测时的最大有界等待窗口（慢速 BLE 扫描期直接 0 ms 跳过）。
const INITIAL_USB_DISCOVERY_WAIT_MS: u64 = 250;
const ENV_DISABLE_NATIVE_DISCOVERY: &str = "MM3A_DISABLE_NATIVE_DISCOVERY";
#[cfg(any(debug_assertions, feature = "dev-debug"))]
const ENV_COMMUNITY_API_BASE: &str = "MM3A_COMMUNITY_API_BASE";
const PRE_GAIN_OVERRIDE_EPSILON_DB: f32 = 0.01;
const BT_CODEC_AAC_SEID: u8 = 2;

#[cfg(any(debug_assertions, feature = "dev-debug"))]
pub(crate) fn normalize_non_empty_env(raw: Option<String>) -> Option<String> {
    raw.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}

fn resolve_dev_community_api_base() -> Option<String> {
    #[cfg(any(debug_assertions, feature = "dev-debug"))]
    {
        normalize_non_empty_env(std::env::var(ENV_COMMUNITY_API_BASE).ok())
    }
    #[cfg(not(any(debug_assertions, feature = "dev-debug")))]
    {
        None
    }
}

fn is_native_discovery_disabled_by_env() -> bool {
    std::env::var(ENV_DISABLE_NATIVE_DISCOVERY).is_ok_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

struct BleScanFlagGuard<'a>(&'a AtomicBool);

impl Drop for BleScanFlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

enum ActiveBackend {
    #[cfg(desktop)]
    Daemon(DaemonRpcBackend),
    Controller(Arc<Mm3aController>),
    Preview,
    None,
}

/// 判断 OTA 状态阶段是否处于禁止中断/退出的高危活动期（握手、传输或 ≥5 秒保连期）。
pub fn is_ota_phase_active(phase: &str) -> bool {
    matches!(phase, "handshaking" | "streaming" | "post_commit_hold")
}

/// 快照异步变更广播回调（生产路径由 Tauri `AppHandle::emit("studio://snapshot-updated", ...)` 注入）。
pub type SnapshotNotifier = Arc<dyn Fn(&StudioSnapshotDto) + Send + Sync>;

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

const fn default_true() -> bool {
    true
}

/// 跨双窗口同步的视觉、语言与桌面行为偏好（直接复用 `mm3a_core::StudioTheme` 与 `StudioLocale`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualPreferencesDto {
    pub theme: StudioTheme,
    #[serde(default)]
    pub locale: StudioLocale,
    #[serde(default = "default_true")]
    pub follow_system: bool,
    #[serde(default)]
    pub active_theme_id: Option<String>,
    #[serde(default)]
    pub custom_themes: Vec<CustomThemeDefinition>,
    pub overdrive_unlocked: bool,
    pub pure_monitor_mode: bool,
    pub minimize_to_tray: bool,
    pub launch_at_login: bool,
    pub auto_reconnect_on_wake: bool,
    #[serde(default = "default_true")]
    pub popover_pinned: bool,
    #[serde(default)]
    pub popover_auto_hide_on_blur: bool,
    #[serde(default)]
    pub notifications: NotificationPreferences,
    #[serde(default)]
    pub ambient_effect: AmbientVisualEffect,
    #[serde(default)]
    pub ambient_effect_intensity: AmbientEffectIntensity,
    #[serde(default = "default_true")]
    pub festive_easter_eggs_enabled: bool,
    #[serde(default)]
    pub glass_mode: GlassSurfaceMode,
    #[serde(default)]
    pub glass_intensity: GlassIntensity,
}

impl VisualPreferencesDto {
    pub fn from_studio_preferences(prefs: &StudioPreferences) -> Self {
        Self {
            theme: prefs.theme,
            locale: prefs.locale,
            follow_system: prefs.follow_system,
            active_theme_id: prefs.active_theme_id.clone(),
            custom_themes: prefs.custom_themes.clone(),
            overdrive_unlocked: prefs.theme == StudioTheme::VdsfOverdrive,
            pure_monitor_mode: prefs.pure_monitor_mode,
            minimize_to_tray: prefs.minimize_to_tray,
            launch_at_login: prefs.launch_at_login,
            auto_reconnect_on_wake: prefs.auto_reconnect_on_wake,
            popover_pinned: prefs.popover_pinned,
            popover_auto_hide_on_blur: prefs.popover_auto_hide_on_blur,
            notifications: prefs.notifications.clone(),
            ambient_effect: prefs.ambient_effect,
            ambient_effect_intensity: prefs.ambient_effect_intensity,
            festive_easter_eggs_enabled: prefs.festive_easter_eggs_enabled,
            glass_mode: prefs.glass_mode,
            glass_intensity: prefs.glass_intensity,
        }
    }

    pub fn to_studio_preferences(&self) -> StudioPreferences {
        StudioPreferences {
            theme: self.theme,
            locale: self.locale,
            follow_system: self.follow_system,
            active_theme_id: self.active_theme_id.clone(),
            custom_themes: self.custom_themes.clone(),
            pure_monitor_mode: self.pure_monitor_mode,
            minimize_to_tray: self.minimize_to_tray,
            launch_at_login: self.launch_at_login,
            auto_reconnect_on_wake: self.auto_reconnect_on_wake,
            popover_pinned: self.popover_pinned,
            popover_auto_hide_on_blur: self.popover_auto_hide_on_blur,
            notifications: self.notifications.clone(),
            ambient_effect: self.ambient_effect,
            ambient_effect_intensity: self.ambient_effect_intensity,
            festive_easter_eggs_enabled: self.festive_easter_eggs_enabled,
            glass_mode: self.glass_mode,
            glass_intensity: self.glass_intensity,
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
    /// `OffTimer`（`HID 0x2E`）仅在 USB HID 通道连接时可用，纯 BLE 下确定性禁用。
    pub can_control_off_timer: bool,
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
            can_control_off_timer: false,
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
            led: LedConfig::from_mode(
                LedMode::Stock,
                DEFAULT_LED_BRIGHTNESS,
                DEFAULT_LED_RGB,
                true,
            ),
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
        match self.led.effective_mode() {
            LedMode::Stock => {}
            LedMode::CustomRgb => flags |= V2_FLAG_LED_CUSTOM_RGB,
            LedMode::VuRhythm => flags |= V2_FLAG_LED_VU_RHYTHM,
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
        has_hid: bool,
    ) {
        self.connected = true;
        transport_mode.clone_into(&mut self.transport_mode);
        self.can_control_off_timer = has_hid;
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
            can_control_off_timer: platform.supports_usb_hid,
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
            led: LedConfig::from_mode(
                LedMode::Stock,
                DEFAULT_LED_BRIGHTNESS,
                DEFAULT_LED_RGB,
                true,
            ),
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
        let platform = PlatformCapabilities::for_os("linux");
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
            max_peq_bands: None,
            ext_cap_bits: None,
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

fn validate_peq_band_with_limit(band: &PeqBand, max_bands: usize) -> Result<(), CommandError> {
    let limit = max_bands.clamp(1, PEQ_BAND_COUNT_MAX);
    if usize::from(band.index) >= limit {
        return Err(CommandError::invalid_args(
            format!("PEQ 频段索引越界：期望 0..{limit}，实际 {}", band.index),
            Some(json!({
                "reason": "peq_band_index_out_of_range",
                "index": band.index,
                "bandCount": limit,
            })),
        ));
    }
    if !band.q.is_finite() {
        return Err(CommandError::invalid_args(
            format!("PEQ Q 值无效：{}", band.q),
            Some(json!({
                "reason": "peq_q_out_of_range",
                "q": band.q,
                "minQ": PEQ_Q_MIN,
                "maxQ": PEQ_Q_MAX,
            })),
        ));
    }
    if !band.gain_db.is_finite() {
        return Err(CommandError::invalid_args(
            format!("PEQ 增益无效：{} dB", band.gain_db),
            Some(json!({
                "reason": "peq_gain_out_of_range",
                "gainDb": band.gain_db,
                "minDb": PEQ_GAIN_MIN_DB,
                "maxDb": PEQ_GAIN_MAX_DB,
            })),
        ));
    }
    if band.filter_type == FilterType::Off {
        return Ok(());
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
    if !(PEQ_Q_MIN..=PEQ_Q_MAX).contains(&band.q) {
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
    if !(PEQ_GAIN_MIN_DB..=PEQ_GAIN_MAX_DB).contains(&band.gain_db) {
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

fn validate_and_sort_peq_bands_with_limit(
    bands: Vec<PeqBand>,
    max_bands: usize,
) -> Result<Vec<PeqBand>, CommandError> {
    let limit = max_bands.clamp(1, PEQ_BAND_COUNT_MAX);
    if bands.is_empty() || bands.len() > limit {
        return Err(CommandError::invalid_args(
            format!(
                "原子批量 PEQ 写入仅允许 1..={limit} 个频段，实际为 {}",
                bands.len()
            ),
            Some(json!({
                "reason": "peq_band_count_invalid",
                "actualCount": bands.len(),
                "expectedCount": limit,
            })),
        ));
    }
    let mut seen = [false; PEQ_BAND_COUNT_MAX];
    for band in &bands {
        validate_peq_band_with_limit(band, limit)?;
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
    inner: Arc<Mutex<StudioSnapshotDto>>,
    pref_store: Arc<dyn PreferenceStore>,
    community: CommunityBridge,
    controller: Option<Arc<Mm3aController>>,
    #[cfg(desktop)]
    daemon_backend: Option<DaemonRpcBackend>,
    offline_builds_dir: PathBuf,
    allow_preview: bool,
    enable_native_discovery: bool,
    discovery_lock: tokio::sync::Mutex<()>,
    ble_scan_in_progress: AtomicBool,
    preview_active: Mutex<bool>,
    debug_registers: Mutex<Vec<I2cRegisterSnapshotDto>>,
    #[cfg(feature = "dev-debug")]
    dev_debug: crate::dev_debug::DevDebugState,
}

impl Default for StudioState {
    fn default() -> Self {
        Self::with_preference_store(Arc::new(InMemoryPreferenceStore::default()))
    }
}

impl StudioState {
    /// 保守 Fail-Closed 初始化（默认未连接设备、`Stock125`、`disconnected`）。
    pub fn with_preference_store(pref_store: Arc<dyn PreferenceStore>) -> Self {
        #[cfg(desktop)]
        {
            Self::new_with_backends(
                pref_store,
                Arc::new(InMemoryCredentialStore::new()),
                None,
                None,
                default_offline_builds_dir(None),
                cfg!(debug_assertions),
                false,
            )
        }
        #[cfg(not(desktop))]
        {
            Self::new_mobile_with_backends(
                pref_store,
                Arc::new(InMemoryCredentialStore::new()),
                None,
                default_offline_builds_dir(None),
                cfg!(debug_assertions),
                false,
            )
        }
    }

    /// 桌面端完整宿主装配入口（可显式控制是否启用进程内原生 USB HID/BLE 自动发现与热插拔挂载）。
    #[cfg(desktop)]
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_backends(
        pref_store: Arc<dyn PreferenceStore>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        daemon_backend: Option<DaemonRpcBackend>,
        offline_builds_dir: PathBuf,
        allow_preview: bool,
        enable_native_discovery: bool,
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
        let community = match resolve_dev_community_api_base() {
            Some(api_base) => CommunityBridge::with_api_base(credential_store, Some(api_base)),
            None => CommunityBridge::new(credential_store),
        };
        Self {
            inner: Arc::new(Mutex::new(snap)),
            pref_store,
            community,
            controller,
            daemon_backend,
            offline_builds_dir,
            allow_preview,
            enable_native_discovery,
            discovery_lock: tokio::sync::Mutex::new(()),
            ble_scan_in_progress: AtomicBool::new(false),
            preview_active: Mutex::new(false),
            debug_registers: Mutex::new(Vec::new()),
            #[cfg(feature = "dev-debug")]
            dev_debug: crate::dev_debug::DevDebugState::new(),
        }
    }

    /// 移动端宿主装配入口（物理不包含 `mm3a-daemon` 客户端）。
    #[cfg(not(desktop))]
    #[allow(clippy::too_many_arguments)]
    pub fn new_mobile_with_backends(
        pref_store: Arc<dyn PreferenceStore>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        offline_builds_dir: PathBuf,
        allow_preview: bool,
        enable_native_discovery: bool,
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
        let community = match resolve_dev_community_api_base() {
            Some(api_base) => CommunityBridge::with_api_base(credential_store, Some(api_base)),
            None => CommunityBridge::new(credential_store),
        };
        Self {
            inner: Arc::new(Mutex::new(snap)),
            pref_store,
            community,
            controller,
            offline_builds_dir,
            allow_preview,
            enable_native_discovery,
            discovery_lock: tokio::sync::Mutex::new(()),
            ble_scan_in_progress: AtomicBool::new(false),
            preview_active: Mutex::new(false),
            debug_registers: Mutex::new(Vec::new()),
            #[cfg(feature = "dev-debug")]
            dev_debug: crate::dev_debug::DevDebugState::new(),
        }
    }

    /// 显式生产模式构造器（永久关闭开发预览开关，默认关闭宿主机物理 USB 扫描以便测试隔离）。
    #[cfg(all(desktop, test))]
    pub fn production(
        pref_store: Arc<dyn PreferenceStore>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        daemon_backend: Option<DaemonRpcBackend>,
        offline_builds_dir: PathBuf,
    ) -> Self {
        Self::new_with_backends(
            pref_store,
            credential_store,
            controller,
            daemon_backend,
            offline_builds_dir,
            false,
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
            inner: Arc::new(Mutex::new(snap)),
            pref_store,
            community: CommunityBridge::new(Arc::new(InMemoryCredentialStore::new())),
            controller: None,
            #[cfg(desktop)]
            daemon_backend: None,
            offline_builds_dir: default_offline_builds_dir(None),
            allow_preview: true,
            enable_native_discovery: false,
            discovery_lock: tokio::sync::Mutex::new(()),
            ble_scan_in_progress: AtomicBool::new(false),
            preview_active: Mutex::new(true),
            debug_registers: Mutex::new(Vec::new()),
            #[cfg(feature = "dev-debug")]
            dev_debug: crate::dev_debug::DevDebugState::new(),
        }
    }

    #[cfg(test)]
    pub fn with_community_api_base(
        credential_store: Arc<dyn CredentialStore>,
        api_base: String,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(StudioSnapshotDto::disconnected(
                PlatformCapabilities::current(),
            ))),
            pref_store: Arc::new(InMemoryPreferenceStore::default()),
            community: CommunityBridge::with_api_base(credential_store, Some(api_base)),
            controller: None,
            #[cfg(desktop)]
            daemon_backend: None,
            offline_builds_dir: default_offline_builds_dir(None),
            allow_preview: false,
            enable_native_discovery: false,
            discovery_lock: tokio::sync::Mutex::new(()),
            ble_scan_in_progress: AtomicBool::new(false),
            preview_active: Mutex::new(false),
            debug_registers: Mutex::new(Vec::new()),
            #[cfg(feature = "dev-debug")]
            dev_debug: crate::dev_debug::DevDebugState::new(),
        }
    }

    #[allow(clippy::unused_self)]
    const fn has_daemon_backend(&self) -> bool {
        #[cfg(desktop)]
        {
            self.daemon_backend.is_some()
        }
        #[cfg(not(desktop))]
        {
            false
        }
    }

    #[cfg(test)]
    pub const fn allow_preview(&self) -> bool {
        self.allow_preview
    }

    #[allow(clippy::unused_self)]
    fn has_dev_mock_controller(&self) -> bool {
        #[cfg(feature = "dev-debug")]
        {
            self.dev_debug.is_mock_active()
        }
        #[cfg(not(feature = "dev-debug"))]
        {
            false
        }
    }

    pub(crate) fn native_discovery_enabled(&self) -> bool {
        self.enable_native_discovery
            && !is_native_discovery_disabled_by_env()
            && !self.has_dev_mock_controller()
    }

    pub(crate) fn is_preview_active(&self) -> bool {
        self.allow_preview && self.preview_active.lock().is_ok_and(|guard| *guard)
    }

    async fn release_controller_transports(&self) {
        if let Some(ctrl) = &self.controller {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if has_hid {
                ctrl.detach_hid().await;
            }
            if has_ble {
                ctrl.detach_ble().await;
            }
        }
    }

    /// 统一后端路由优先级：
    /// 1. 手动开发预览激活时保持预览隔离；
    /// 2. `daemon_backend` 存在且可达时优先走守护进程（并释放进程内控制器句柄避免争抢 HID）；
    /// 3. `daemon_backend` 不可达时自动回退至已挂载真实传输的进程内单拥有者 `Mm3aController`；
    /// 4. 仅配置 `daemon_backend` 且无进程内控制器时保留返回 `DAEMON_UNAVAILABLE`；
    /// 5. 进程内控制器存在但当前未挂载任何真实传输时返回 `None`，统一交由 Fail-Closed 离线门控报 `DEVICE_NOT_FOUND`。
    async fn resolve_active_backend(&self) -> ActiveBackend {
        if self.is_preview_active() {
            return ActiveBackend::Preview;
        }
        #[cfg(feature = "dev-debug")]
        if let Some(mock_ctrl) = self.dev_debug.mock_controller() {
            let (has_hid, has_ble) = mock_ctrl.transport_status().await;
            if has_hid || has_ble {
                return ActiveBackend::Controller(mock_ctrl);
            }
            return ActiveBackend::None;
        }
        #[cfg(desktop)]
        if let Some(daemon) = &self.daemon_backend {
            if daemon.ping().await.is_ok() {
                self.release_controller_transports().await;
                return ActiveBackend::Daemon(daemon.clone());
            }
            if let Some(ctrl) = &self.controller {
                let (has_hid, has_ble) = ctrl.transport_status().await;
                if has_hid || has_ble {
                    return ActiveBackend::Controller(Arc::clone(ctrl));
                }
                return ActiveBackend::None;
            }
            return ActiveBackend::Daemon(daemon.clone());
        }
        if let Some(ctrl) = &self.controller {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if has_hid || has_ble {
                return ActiveBackend::Controller(Arc::clone(ctrl));
            }
            return ActiveBackend::None;
        }
        ActiveBackend::None
    }

    async fn refresh_in_process_controller_if_enabled(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_ble_scan: bool,
    ) {
        if self.native_discovery_enabled() && !self.is_ota_active() {
            let _guard = self.discovery_lock.lock().await;
            #[cfg(desktop)]
            {
                let source = NativeDiscoverySource::default();
                let _ = refresh_native_transports(ctrl, &source, allow_ble_scan).await;
            }
            #[cfg(not(desktop))]
            {
                let _ = (ctrl, allow_ble_scan);
            }
        }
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

    /// 仅当快照字段相对当前缓存存在实质变化时才递增 `revision`，防止后台 3 秒轮询产生冗余广播。
    fn apply_or_keep_snapshot<F>(&self, updater: F) -> Result<StudioSnapshotDto, CommandError>
    where
        F: FnOnce(&mut StudioSnapshotDto),
    {
        let mut guard = self.lock()?;
        let mut next = guard.clone();
        updater(&mut next);
        if next != *guard {
            next.revision = guard.revision.saturating_add(1);
            *guard = next;
        }
        Ok(guard.clone())
    }

    fn transition_disconnected_if_needed(&self) -> Result<StudioSnapshotDto, CommandError> {
        let mut guard = self.lock()?;
        if guard.connected || guard.transport_mode != "disconnected" {
            let prefs = guard.preferences.clone();
            let ota = guard.ota.clone();
            let next_rev = guard.revision.saturating_add(1);
            let mut disconnected = StudioSnapshotDto::disconnected(guard.platform.clone());
            disconnected.preferences = prefs;
            disconnected.ota = ota;
            disconnected.revision = next_rev;
            *guard = disconnected;
        }
        Ok(guard.clone())
    }

    fn ensure_connected_for_local_write(
        &self,
        snap: &StudioSnapshotDto,
    ) -> Result<(), CommandError> {
        if snap.connected || self.is_preview_active() {
            return Ok(());
        }
        if self.has_daemon_backend() && self.controller.is_none() {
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

    /// 异步刷新真实后端状态（优先运行中的 `mm3a-daemon`，不可达时自动回退进程内 `Mm3aController`；失败保持 Fail-Closed 离线态）。
    #[cfg(test)]
    pub async fn refresh_snapshot_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_ble_scan(false).await
    }

    async fn refresh_from_controller(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_native_discovery: bool,
        allow_ble_scan: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if allow_native_discovery && !self.is_ota_active() {
            // 仅在慢速 BLE 扫描占用发现锁时立即跳过；若仅是启动瞬间的快速 USB 探测在途，
            // 短时有界等待其完成可避免首帧快照抢跑返回假离线并在数十毫秒后触发整页重排。
            let acquired_guard =
                if !allow_ble_scan && !self.ble_scan_in_progress.load(Ordering::Acquire) {
                    tokio::time::timeout(
                        std::time::Duration::from_millis(INITIAL_USB_DISCOVERY_WAIT_MS),
                        self.discovery_lock.lock(),
                    )
                    .await
                    .ok()
                } else {
                    self.discovery_lock.try_lock().ok()
                };

            if let Some(_guard) = acquired_guard {
                let _ble_guard = if allow_ble_scan {
                    self.ble_scan_in_progress.store(true, Ordering::Release);
                    Some(BleScanFlagGuard(&self.ble_scan_in_progress))
                } else {
                    None
                };
                #[cfg(desktop)]
                {
                    let source = NativeDiscoverySource::default();
                    let _ = refresh_native_transports(ctrl, &source, allow_ble_scan).await;
                }
                #[cfg(not(desktop))]
                {
                    let _ = allow_ble_scan;
                }
            }
        }
        let (has_hid, has_ble) = ctrl.transport_status().await;
        if has_hid || has_ble {
            let transport_mode = match (has_hid, has_ble) {
                (true, true) => "usb_hid+ble_gaia",
                (true, false) => "usb_hid",
                (false, true) => "ble_gaia",
                (false, false) => "disconnected",
            };
            let caps = match ctrl.probe_capabilities().await {
                Ok(caps) => caps,
                Err(
                    CoreError::NoTransportConnected
                    | CoreError::HidNotConnected
                    | CoreError::BleNotConnected,
                ) => {
                    return self.transition_disconnected_if_needed();
                }
                Err(err)
                    if matches!(err, CoreError::Transport(_))
                        && !err.is_identity_rejected()
                        && allow_native_discovery =>
                {
                    self.release_controller_transports().await;
                    return self.transition_disconnected_if_needed();
                }
                Err(err) => return Err(err.into()),
            };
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
            return self.apply_or_keep_snapshot(|snap| {
                if let Some(hw) = &hw_snap {
                    snap.apply_hardware_snapshot(hw, vu, transport_mode, has_hid);
                } else {
                    snap.connected = true;
                    transport_mode.clone_into(&mut snap.transport_mode);
                    snap.can_control_off_timer = has_hid;
                    snap.firmware_track = caps.track;
                    firmware_version_for_track(caps.track).clone_into(&mut snap.firmware_version);
                    snap.capabilities = caps.clone();
                    if let Some(t) = vu {
                        if let Some(gm) = t.bt_game_mode {
                            snap.bt_game_mode = gm;
                        }
                        snap.vu = Some(t);
                    } else {
                        snap.vu = None;
                    }
                    snap.refresh_stream();
                }
            });
        }
        self.transition_disconnected_if_needed()
    }

    #[allow(clippy::too_many_lines)]
    pub async fn refresh_snapshot_with_ble_scan(
        &self,
        allow_ble_scan: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if self.is_preview_active() {
            return self.snapshot();
        }

        #[cfg(feature = "dev-debug")]
        if let Some(mock_ctrl) = self.dev_debug.mock_controller() {
            return self
                .refresh_from_controller(&mock_ctrl, false, allow_ble_scan)
                .await;
        }

        // 1. 桌面端优先尝试运行中的本地 mm3a-daemon（与 mm3a-cli 共享单拥有者）。
        #[cfg(desktop)]
        if let Some(daemon) = &self.daemon_backend {
            if daemon.ping().await.is_ok() {
                self.release_controller_transports().await;
                if let Ok((_rev, track, caps)) = daemon.probe().await {
                    let (has_hid, _has_ble) = query_daemon_transport_status(daemon).await?;
                    let hw_snap = daemon.snapshot().await.ok().map(|(_, s)| s);
                    let vu = daemon.read_vu_telemetry().await.ok().map(|(_, v)| v);
                    return self.apply_or_keep_snapshot(|snap| {
                        if let Some(hw) = &hw_snap {
                            snap.apply_hardware_snapshot(hw, vu, "daemon_rpc", has_hid);
                        } else {
                            snap.connected = true;
                            "daemon_rpc".clone_into(&mut snap.transport_mode);
                            snap.can_control_off_timer = has_hid;
                            snap.firmware_track = track;
                            firmware_version_for_track(track)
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
                    });
                }
                return self.transition_disconnected_if_needed();
            }
            if self.controller.is_none() {
                return self.transition_disconnected_if_needed();
            }
        }

        // 2. daemon 不可达或未配置时，自动切换至进程内单拥有者 Mm3aController。
        if let Some(ctrl) = &self.controller {
            return self
                .refresh_from_controller(ctrl, self.native_discovery_enabled(), allow_ble_scan)
                .await;
        }

        self.snapshot()
    }

    /// 异步刷新并在 `revision` 发生变化时触发快照广播回调（供后台事件订阅与测试共用）。
    #[cfg(test)]
    pub async fn refresh_snapshot_with_notifier(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_notifier_and_ble(on_snapshot_updated, false)
            .await
    }

    pub async fn refresh_snapshot_with_notifier_and_ble(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
        allow_ble_scan: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let prev_revision = self.lock()?.revision;
        let updated = self.refresh_snapshot_with_ble_scan(allow_ble_scan).await?;
        if updated.revision != prev_revision
            && let Some(cb) = on_snapshot_updated
        {
            cb(&updated);
        }
        Ok(updated)
    }

    /// 面向前端主动拉取或点击「立即重试连接 / 刷新设备」：
    /// 若存在真实后端，先清除手动预览覆写；仅执行快速非阻塞的 daemon/USB HID 探测并立即返回权威快照
    /// （含 `platform` 与 `preferences`），耗时的 BLE 发现交由后台异步监控任务完成后推送，绝不阻塞首屏。
    pub async fn refresh_snapshot_for_user_request(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if (self.has_daemon_backend()
            || self.controller.is_some()
            || self.has_dev_mock_controller())
            && self.is_preview_active()
            && let Ok(mut flag) = self.preview_active.lock()
        {
            *flag = false;
        }
        let prev_revision = self.lock()?.revision;
        let updated = self.refresh_snapshot_with_ble_scan(false).await?;
        if updated.revision != prev_revision
            && let Some(cb) = on_snapshot_updated
        {
            cb(&updated);
        }
        Ok(updated)
    }

    /// 当前是否处于 BLE `FF15` OTA 活动阶段（握手/流式传输/≥5 s 蓝灯防死机保连期）。
    pub fn is_ota_active(&self) -> bool {
        self.inner
            .lock()
            .is_ok_and(|g| is_ota_phase_active(&g.ota.phase))
    }

    #[cfg(desktop)]
    pub fn ota_status(&self) -> OtaStatusDto {
        self.inner.lock().map_or_default(|g| g.ota.clone())
    }

    #[cfg(target_os = "linux")]
    pub fn launch_at_login(&self) -> bool {
        self.inner
            .lock()
            .is_ok_and(|g| g.preferences.launch_at_login)
    }

    #[cfg(test)]
    pub fn set_ota_phase_for_test(&self, phase: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            phase.clone_into(&mut guard.ota.phase);
            guard.revision = guard.revision.saturating_add(1);
        }
    }

    pub fn minimize_to_tray(&self) -> bool {
        self.inner
            .lock()
            .map_or(true, |g| g.preferences.minimize_to_tray)
    }

    pub fn auto_reconnect_on_wake(&self) -> bool {
        self.inner
            .lock()
            .map_or(true, |g| g.preferences.auto_reconnect_on_wake)
    }

    pub fn locale(&self) -> StudioLocale {
        self.inner
            .lock()
            .map_or_else(|_| StudioLocale::default(), |g| g.preferences.locale)
    }

    pub fn popover_pinned(&self) -> bool {
        self.inner
            .lock()
            .map_or(true, |g| g.preferences.popover_pinned)
    }

    pub fn popover_auto_hide_on_blur(&self) -> bool {
        self.inner
            .lock()
            .is_ok_and(|g| g.preferences.popover_auto_hide_on_blur)
    }

    pub fn notification_preferences(&self) -> NotificationPreferences {
        self.inner.lock().map_or_else(
            |_| NotificationPreferences::default(),
            |g| g.preferences.notifications.clone(),
        )
    }

    #[cfg(any(desktop, test))]
    pub fn mark_tray_minimize_hint_shown(
        &self,
    ) -> Result<Option<(StudioSnapshotDto, VisualPreferencesDto)>, CommandError> {
        let mut guard = self.lock()?;
        if guard.preferences.notifications.tray_minimize_hint_shown {
            return Ok(None);
        }
        let mut next_prefs = guard.preferences.clone();
        next_prefs.notifications.tray_minimize_hint_shown = true;
        self.pref_store
            .save(&next_prefs.to_studio_preferences())
            .map_err(|err| CommandError::internal(err.to_string()))?;
        guard.preferences = next_prefs.clone();
        guard.revision = guard.revision.saturating_add(1);
        Ok(Some((guard.clone(), next_prefs)))
    }

    pub fn record_greeting_notice_key(
        &self,
        key: &str,
    ) -> Result<Option<(StudioSnapshotDto, VisualPreferencesDto)>, CommandError> {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let mut guard = self.lock()?;
        if guard
            .preferences
            .notifications
            .last_greeting_notice_key
            .as_deref()
            == Some(trimmed)
        {
            return Ok(None);
        }
        let mut next_prefs = guard.preferences.clone();
        next_prefs.notifications.last_greeting_notice_key = Some(trimmed.to_owned());
        self.pref_store
            .save(&next_prefs.to_studio_preferences())
            .map_err(|err| CommandError::internal(err.to_string()))?;
        guard.preferences = next_prefs.clone();
        guard.revision = guard.revision.saturating_add(1);
        Ok(Some((guard.clone(), next_prefs)))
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

    #[cfg(test)]
    pub fn set_master_volume(&self, volume: u8) -> Result<StudioSnapshotDto, CommandError> {
        self.set_master_volume_preview(volume, false)
    }

    fn set_master_volume_preview(
        &self,
        volume: u8,
        persist: bool,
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
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                return Err(CommandError::flash_protection_blocked(
                    "set_master_volume",
                    "原厂 1.2.5 下高频音量写入会擦写不可更换的内部 SPI NOR Flash（ADR-002）；已硬锁止，请升级至 v2-lite/v2-full",
                ));
            }
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "master_volume",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.master_volume = volume;
            snap.volume_db = volume_step_to_db(volume);
            if !persist && volume > 0 && snap.muted {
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
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "master_volume",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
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
            if !snap.capabilities.supports_hid_auto_sleep
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "auto_sleep",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
            snap.sleep.timeout_sec = sleep.timeout_sec;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_off_timer(
        &self,
        enabled: bool,
        minutes: u8,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if enabled && minutes == 0 {
            return Err(CommandError::invalid_args(
                "开启倒计时关机时分钟数必须在 1..=255 之间",
                Some(json!({
                    "reason": "off_timer_minutes_invalid",
                    "minutes": minutes,
                })),
            ));
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            // 倒计时关机（HID 0x2E）属于全轨道支持的 USB HID 纯 RAM 原语，不依赖 v2-full 自动休眠，
            // 仅要求当前具备有效 USB HID 链路（can_control_off_timer == true）。
            if !snap.can_control_off_timer {
                return Err(CommandError::device_not_found(
                    "倒计时关机仅支持通过 USB-C 连接设置，纯蓝牙模式下不可用",
                    Some(json!({ "reason": "hid_not_connected" })),
                ));
            }
            snap.sleep.off_timer_enabled = enabled;
            snap.sleep.off_timer_minutes = if enabled { minutes } else { 0 };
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
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        validate_peq_band_with_limit(&band, max_bands)?;
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.eq_preset = EqPreset::CustomPeq;
            if let Some(target) = snap.peq_bands.iter_mut().find(|b| b.index == band.index) {
                *target = band;
            } else {
                let target_len = usize::from(band.index) + 1;
                while snap.peq_bands.len() < target_len {
                    #[allow(clippy::cast_possible_truncation)]
                    let next_idx = snap.peq_bands.len() as u8;
                    snap.peq_bands.push(PeqBand::off(next_idx));
                }
                snap.peq_bands[usize::from(band.index)] = band;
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
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        let sorted = validate_and_sort_peq_bands_with_limit(bands, max_bands)?;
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
        let led = led.normalized();
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            let needs_v2_rgb = led.effective_mode() != LedMode::Stock
                || (led.brightness != 0 && led.brightness != LED_BRIGHTNESS_MAX);
            if needs_v2_rgb
                && !snap.capabilities.supports_hid_led_rgb
                && !snap.capabilities.supports_ble_gaia_f31
            {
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
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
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
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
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
            if !snap.capabilities.supports_hid_boot_config
                && !snap.capabilities.supports_ble_gaia_f31
            {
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
        for custom in &preferences.custom_themes {
            custom.validate().map_err(|detail| {
                CommandError::invalid_args(
                    detail.clone(),
                    Some(json!({
                        "reason": "invalid_custom_theme",
                        "detail": detail,
                    })),
                )
            })?;
        }
        let mut active_is_custom = false;
        if let Some(active_id) = preferences.active_theme_id.as_deref() {
            let trimmed = active_id.trim();
            active_is_custom = preferences.custom_themes.iter().any(|t| t.id == trimmed);
            let exists = matches!(
                trimmed,
                "starlight-monitor" | "sakura-sky" | "vdsf-overdrive"
            ) || active_is_custom;
            if !exists {
                preferences.active_theme_id = None;
            }
        }
        if preferences.theme == StudioTheme::VdsfOverdrive && !preferences.overdrive_unlocked {
            preferences.overdrive_unlocked = true;
        }
        if active_is_custom || preferences.theme == StudioTheme::VdsfOverdrive {
            preferences.follow_system = false;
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
            snap.can_control_off_timer = snap.platform.supports_usb_hid;
            snap.firmware_track = track;
            firmware_version_for_track(track).clone_into(&mut snap.firmware_version);
            snap.capabilities = DeviceCapabilities::for_track(track);
            snap.refresh_stream();
            Ok(())
        })
    }

    // ========================================================================
    // 异步真实后端硬件路由（Daemon 优先 -> 进程内 Mm3aController 自动回退 -> 显式 Preview -> Fail-Closed）
    // ========================================================================

    pub async fn set_input_source_async(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon.set_input_source(input_source, None).await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.input_source = input_source;
                    snap.refresh_stream();
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_input_source(input_source).await?;
                self.mutate(|snap| {
                    snap.input_source = input_source;
                    snap.refresh_stream();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_input_source(input_source),
        }
    }

    pub async fn set_master_volume_async(
        &self,
        volume: u8,
        persist: bool,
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
        let mute_override = if volume > 0 { Some(false) } else { None };
        let persistent_cmd =
            VolumeCommand::absolute(volume, MuteAction::Unchanged, PersistenceMode::Persistent);
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                if persist {
                    let (_, res) = daemon.apply_volume_command(persistent_cmd, None).await?;
                    let applied_vol =
                        require_daemon_rpc_u8(&res, "device.apply_volume_command", "volume")?;
                    let applied_muted =
                        require_daemon_rpc_bool(&res, "device.apply_volume_command", "muted")?;
                    self.mutate(|snap| {
                        snap.connected = true;
                        snap.master_volume = applied_vol.min(MASTER_VOL_MAX);
                        snap.volume_db = volume_step_to_db(snap.master_volume);
                        snap.muted = applied_muted;
                        Ok(())
                    })
                } else {
                    daemon
                        .set_master_volume(volume, mute_override, None)
                        .await?;
                    self.mutate(|snap| {
                        snap.connected = true;
                        snap.master_volume = volume;
                        snap.volume_db = volume_step_to_db(volume);
                        if volume > 0 {
                            snap.muted = false;
                        }
                        Ok(())
                    })
                }
            }
            ActiveBackend::Controller(ctrl) => {
                if persist {
                    let (level, muted) = ctrl.apply_volume_command(persistent_cmd).await?;
                    self.mutate(|snap| {
                        snap.master_volume = level.min(MASTER_VOL_MAX);
                        snap.volume_db = volume_step_to_db(snap.master_volume);
                        snap.muted = muted;
                        Ok(())
                    })
                } else {
                    ctrl.set_master_volume(volume, mute_override).await?;
                    self.mutate(|snap| {
                        snap.master_volume = volume;
                        snap.volume_db = volume_step_to_db(volume);
                        if volume > 0 {
                            snap.muted = false;
                        }
                        Ok(())
                    })
                }
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.set_master_volume_preview(volume, persist)
            }
        }
    }

    pub async fn set_mute_async(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        let cmd = VolumeCommand::MuteOnly(MuteAction::from_opt_bool(Some(muted)));
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let (_, res) = daemon.apply_volume_command(cmd, None).await?;
                let applied_vol =
                    require_daemon_rpc_u8(&res, "device.apply_volume_command", "volume")?;
                let applied_muted =
                    require_daemon_rpc_bool(&res, "device.apply_volume_command", "muted")?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.master_volume = applied_vol.min(MASTER_VOL_MAX);
                    snap.volume_db = volume_step_to_db(snap.master_volume);
                    snap.muted = applied_muted;
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                let (level, applied_muted) = ctrl.apply_volume_command(cmd).await?;
                self.mutate(|snap| {
                    snap.master_volume = level;
                    snap.volume_db = volume_step_to_db(level);
                    snap.muted = applied_muted;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_mute(muted),
        }
    }

    /// 硬件原子相对音量步进（`HID 0x24 [0xFE, delta, unmute_on_up]` / `GAIA F31 op 0x04`），
    /// 严格遵守固件规则：仅在 `delta > 0 && unmute_on_up` 时自动取消静音，`delta < 0` 绝不误解静音。
    pub async fn step_master_volume_async(
        &self,
        delta: i8,
        unmute_on_up: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let max_delta = i8::try_from(MASTER_VOL_MAX).unwrap_or(16);
        if delta == 0 || delta < -max_delta || delta > max_delta {
            return Err(CommandError::invalid_args(
                format!(
                    "相对音量步进增量必须在 -{max_delta}..=+{max_delta} 且不能为 0，实际为 {delta}"
                ),
                Some(json!({
                    "reason": "volume_step_delta_invalid",
                    "delta": delta,
                    "maxDelta": MASTER_VOL_MAX,
                })),
            ));
        }
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let cmd = VolumeCommand::relative_step(delta, unmute_on_up);
                let (_, res) = daemon.apply_volume_command(cmd, None).await?;
                let applied_vol =
                    require_daemon_rpc_u8(&res, "device.apply_volume_command", "volume")?;
                let applied_muted =
                    require_daemon_rpc_bool(&res, "device.apply_volume_command", "muted")?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.master_volume = applied_vol.min(MASTER_VOL_MAX);
                    snap.volume_db = volume_step_to_db(snap.master_volume);
                    snap.muted = applied_muted;
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                let (level, muted) = ctrl.step_master_volume(delta, unmute_on_up).await?;
                self.mutate(|snap| {
                    snap.master_volume = level;
                    snap.volume_db = volume_step_to_db(level);
                    snap.muted = muted;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                    return Err(CommandError::flash_protection_blocked(
                        "step_master_volume",
                        "原厂 1.2.5 下高频音量步进会擦写不可更换的内置 SPI NOR Flash（ADR-002）；已硬锁止，请升级至 v2-lite/v2-full",
                    ));
                }
                if !snap.capabilities.supports_hid_master_vol
                    && !snap.capabilities.supports_ble_gaia_f31
                {
                    return Err(CommandError::unsupported_capability(
                        "master_volume",
                        FirmwareTrack::V2Full,
                        snap.firmware_track,
                    ));
                }
                let next_vol = snap
                    .master_volume
                    .saturating_add_signed(delta)
                    .min(MASTER_VOL_MAX);
                snap.master_volume = next_vol;
                snap.volume_db = volume_step_to_db(next_vol);
                if delta > 0 && unmute_on_up && snap.muted {
                    snap.muted = false;
                }
                Ok(())
            }),
        }
    }

    /// 硬件原子静音翻转（`HID 0x24 [0xFF, 2]` / `GAIA F31 op 0x04`，绝不携带宿主缓存音量覆写硬件档位）。
    pub async fn toggle_mute_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let (_, res) = daemon
                    .apply_volume_command(VolumeCommand::MuteOnly(MuteAction::Toggle), None)
                    .await?;
                let applied_vol =
                    require_daemon_rpc_u8(&res, "device.apply_volume_command", "volume")?;
                let applied_muted =
                    require_daemon_rpc_bool(&res, "device.apply_volume_command", "muted")?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.master_volume = applied_vol.min(MASTER_VOL_MAX);
                    snap.volume_db = volume_step_to_db(snap.master_volume);
                    snap.muted = applied_muted;
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                let (level, muted) = ctrl.toggle_mute().await?;
                self.mutate(|snap| {
                    snap.master_volume = level;
                    snap.volume_db = volume_step_to_db(level);
                    snap.muted = muted;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                let next_muted = {
                    let guard = self.lock()?;
                    self.ensure_connected_for_local_write(&guard)?;
                    if guard.capabilities.has_stock_pre_gain_flash_wear_bug {
                        return Err(CommandError::flash_protection_blocked(
                            "toggle_mute",
                            "原厂 1.2.5 下反复静音会磨损内置 SPI NOR Flash（ADR-002）；请升级至 v2-lite/v2-full",
                        ));
                    }
                    !guard.muted
                };
                self.set_mute(next_muted)
            }
        }
    }

    /// 带持久化策略校验的左右声道平衡写入（`persist` 直接透传至底层 `set_lr_balance`）。
    pub async fn set_lr_balance_with_persistence_async(
        &self,
        balance_db: f32,
        persistence: SwitchPersistenceMode,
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
        let persist = persistence.as_persist_bool();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .set_lr_balance(left_att, right_att, persist, None)
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.lr_balance_db = stepped;
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_lr_balance(left_att, right_att, persist).await?;
                self.mutate(|snap| {
                    snap.lr_balance_db = stepped;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_lr_balance(stepped),
        }
    }

    /// 独立纯 RAM 定时关机写入（`HID 0x2E`），绝不借道 `set_auto_sleep` 触发无谓 NVRAM 擦写。
    pub async fn set_off_timer_async(
        &self,
        enabled: bool,
        minutes: u8,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if enabled && minutes == 0 {
            return Err(CommandError::invalid_args(
                "开启倒计时关机时分钟数必须在 1..=255 之间",
                Some(json!({
                    "reason": "off_timer_minutes_invalid",
                    "minutes": minutes,
                })),
            ));
        }
        let effective_minutes = if enabled { minutes } else { 0 };
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .set_off_timer(enabled, effective_minutes, None)
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.sleep.off_timer_enabled = enabled;
                    snap.sleep.off_timer_minutes = effective_minutes;
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_off_timer(enabled, effective_minutes).await?;
                self.mutate(|snap| {
                    snap.sleep.off_timer_enabled = enabled;
                    snap.sleep.off_timer_minutes = effective_minutes;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.set_off_timer(enabled, effective_minutes)
            }
        }
    }

    /// 策略驱动的统一开关写入入口：按当前固件轨道真实能力（`mm3a_protocol::switch_persistence_policy_for_track`）
    /// 校验临时/持久合法性，并全量透传 `PersistenceMode` 至 `Mm3aController` / `DaemonRpcBackend`。
    pub async fn set_switch_with_persistence_async(
        &self,
        req: &SwitchPersistenceRequest,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let current_track = self.lock()?.firmware_track;
        let resolved_mode = resolve_switch_persistence_for_track(
            req.action.switch_id(),
            current_track,
            req.persistence,
        )?;
        let persist = resolved_mode.as_persist_bool();

        match &req.action {
            SwitchActionPayload::LrReverse { reversed } => {
                self.set_lr_reverse_with_persistence_async(*reversed, resolved_mode)
                    .await
            }
            SwitchActionPayload::AutoSleep { sleep } => {
                self.set_auto_sleep_with_persistence_async(*sleep, resolved_mode)
                    .await
            }
            SwitchActionPayload::LedState { led } => {
                let mut next_led = *led;
                next_led.persist = persist;
                self.set_led_state_async(next_led).await
            }
            SwitchActionPayload::LrBalance { balance_db } => {
                self.set_lr_balance_with_persistence_async(*balance_db, resolved_mode)
                    .await
            }
            SwitchActionPayload::PromptToneMuted { muted } => {
                self.set_prompt_tone_muted_with_persistence_async(*muted, resolved_mode)
                    .await
            }
            SwitchActionPayload::BtGameMode { enabled } => {
                self.set_bt_game_mode_with_persistence_async(*enabled, resolved_mode)
                    .await
            }
            SwitchActionPayload::MonoDownmix { enabled } => {
                self.set_mono_downmix_async(*enabled).await
            }
            SwitchActionPayload::OffTimer { enabled, minutes } => {
                self.set_off_timer_async(*enabled, *minutes).await
            }
            SwitchActionPayload::BootDefaultInput {
                boot_default_source,
            } => {
                self.set_boot_default_input_with_persistence_async(
                    *boot_default_source,
                    resolved_mode,
                )
                .await
            }
            SwitchActionPayload::MultipointLabs {
                enabled,
                acknowledge_labs_risk,
                disable_ldac_automatically,
            } => {
                self.set_multipoint_labs_with_persistence_async(
                    *enabled,
                    *acknowledge_labs_risk,
                    *disable_ldac_automatically,
                    resolved_mode,
                )
                .await
            }
        }
    }

    pub async fn set_lr_reverse_async(
        &self,
        reversed: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_lr_reverse_with_persistence_async(reversed, SwitchPersistenceMode::Persistent)
            .await
    }

    pub async fn set_lr_reverse_with_persistence_async(
        &self,
        reversed: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .set_lr_reverse_with_persistence(reversed, proto_mode, None)
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.lr_reverse = reversed;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_lr_reverse_with_persistence(reversed, proto_mode)
                    .await?;
                self.mutate(|snap| {
                    snap.lr_reverse = reversed;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_lr_reverse(reversed),
        }
    }

    pub async fn set_auto_sleep_async(
        &self,
        sleep: SleepConfig,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_auto_sleep_with_persistence_async(sleep, SwitchPersistenceMode::Persistent)
            .await
    }

    pub async fn set_auto_sleep_with_persistence_async(
        &self,
        sleep: SleepConfig,
        persistence: SwitchPersistenceMode,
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
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .set_auto_sleep_with_persistence(
                        sleep.auto_sleep_enabled,
                        Some(sleep.timeout_sec),
                        proto_mode,
                        None,
                    )
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
                    snap.sleep.timeout_sec = sleep.timeout_sec;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_auto_sleep_with_persistence(sleep.auto_sleep_enabled, proto_mode)
                    .await?;
                // USB HID 与纯 BLE v2.1 统一走强类型 `set_sleep_timeout_with_persistence`（绝不在纯 BLE 下静默跳过）。
                ctrl.set_sleep_timeout_with_persistence(sleep.timeout_sec, proto_mode)
                    .await?;
                self.mutate(|snap| {
                    snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
                    snap.sleep.timeout_sec = sleep.timeout_sec;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_auto_sleep(sleep),
        }
    }

    pub async fn set_eq_preset_async(
        &self,
        preset: EqPreset,
    ) -> Result<StudioSnapshotDto, CommandError> {
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon.set_eq_preset(preset, None).await?;
                self.mutate(|snap| {
                    snap.connected = true;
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
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_eq_preset(preset).await?;
                self.mutate(|snap| {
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
            ActiveBackend::Preview | ActiveBackend::None => self.set_eq_preset(preset),
        }
    }

    pub async fn set_peq_band_async(
        &self,
        band: PeqBand,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        validate_peq_band_with_limit(&band, max_bands)?;
        if !self.is_preview_active()
            && (self.controller.is_some()
                || self.has_daemon_backend()
                || self.has_dev_mock_controller())
        {
            let mut next_bands = self.lock()?.peq_bands.clone();
            if let Some(target) = next_bands.iter_mut().find(|b| b.index == band.index) {
                *target = band;
            } else {
                let target_len = usize::from(band.index) + 1;
                while next_bands.len() < target_len {
                    #[allow(clippy::cast_possible_truncation)]
                    let next_idx = next_bands.len() as u8;
                    next_bands.push(PeqBand::off(next_idx));
                }
                next_bands[usize::from(band.index)] = band;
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
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        let sorted = validate_and_sort_peq_bands_with_limit(bands, max_bands)?;
        let valid_pre_gain = validate_pre_gain_db(pre_gain_db)?;
        let sample_rate_hz = f64::from(self.lock()?.stream.sample_rate_hz.max(1));

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let (_, result_val) = daemon
                    .call_value(
                        RpcMethod::PeqApplyBands,
                        json!({
                            "bands": &sorted,
                            "sampleRateHz": sample_rate_hz,
                            "preGainDb": valid_pre_gain,
                            "persist": persist,
                        }),
                        None,
                    )
                    .await?;
                let applied_headroom =
                    require_daemon_rpc_f32(&result_val, "peq.apply_bands", "headroomDb")?;
                let has_stock_wear_bug =
                    self.lock()?.capabilities.has_stock_pre_gain_flash_wear_bug;
                let final_pg = if valid_pre_gain < applied_headroom - PRE_GAIN_OVERRIDE_EPSILON_DB
                    && !has_stock_wear_bug
                {
                    daemon
                        .set_pre_gain(valid_pre_gain, PreGainWritePurpose::PeqHeadroom, None)
                        .await?;
                    valid_pre_gain
                } else {
                    applied_headroom
                };
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.eq_preset = EqPreset::CustomPeq;
                    snap.peq_bands = sorted;
                    snap.pre_gain_db = final_pg;
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                let applied_headroom = ctrl
                    .apply_peq_bands(&sorted, sample_rate_hz, persist)
                    .await?;
                // 非原厂磨损固件上，若调用方要求更保守的负余量则显式下发；否则严格对齐硬件实际生效值。
                let final_pg = if valid_pre_gain < applied_headroom - PRE_GAIN_OVERRIDE_EPSILON_DB
                    && !ctrl.capabilities().has_stock_pre_gain_flash_wear_bug
                {
                    ctrl.set_pre_gain_db(valid_pre_gain, PreGainWritePurpose::PeqHeadroom)
                        .await?;
                    valid_pre_gain
                } else {
                    applied_headroom
                };
                self.mutate(|snap| {
                    snap.eq_preset = EqPreset::CustomPeq;
                    snap.peq_bands = sorted;
                    snap.pre_gain_db = final_pg;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.apply_peq_bands(sorted, valid_pre_gain, persist)
            }
        }
    }

    pub async fn set_pre_gain_db_async(
        &self,
        pre_gain_db: f32,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let valid = validate_pre_gain_db(pre_gain_db)?;
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .set_pre_gain(valid, PreGainWritePurpose::PeqHeadroom, None)
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.pre_gain_db = valid;
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_pre_gain_db(valid, PreGainWritePurpose::PeqHeadroom)
                    .await?;
                self.mutate(|snap| {
                    snap.pre_gain_db = valid;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_pre_gain_db(valid),
        }
    }

    pub async fn set_led_state_async(
        &self,
        led: LedConfig,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let led = led.normalized();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon.set_led_config(&led, None).await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.led = led;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_led_config(&led).await?;
                self.mutate(|snap| {
                    snap.led = led;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_led_state(led),
        }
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
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .set_lr_balance(left_att, right_att, true, None)
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.lr_balance_db = stepped;
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_lr_balance(left_att, right_att, true).await?;
                self.mutate(|snap| {
                    snap.lr_balance_db = stepped;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_lr_balance(stepped),
        }
    }

    pub async fn set_mono_downmix_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon.set_mono_downmix(enabled, None).await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.mono_downmix = enabled;
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                let applied = ctrl.set_mono_downmix(enabled).await?;
                self.mutate(|snap| {
                    snap.mono_downmix = applied;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_mono_downmix(enabled),
        }
    }

    pub async fn set_bt_game_mode_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_bt_game_mode_with_persistence_async(enabled, SwitchPersistenceMode::Temporary)
            .await
    }

    pub async fn set_bt_game_mode_with_persistence_async(
        &self,
        enabled: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let (_, res) = daemon
                    .set_bt_game_mode_with_persistence(enabled, proto_mode, None)
                    .await?;
                let applied = require_daemon_rpc_bool(&res, "device.set_bt_game_mode", "enabled")?;
                let latency_ms =
                    require_daemon_rpc_u16(&res, "device.set_bt_game_mode", "latencyMs")?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.bt_game_mode = applied;
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_game_mode = Some(applied);
                        vu.bt_latency_ms = Some(latency_ms);
                    }
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                let (applied, latency_ms) = ctrl
                    .set_bt_game_mode_with_persistence(enabled, proto_mode)
                    .await?;
                self.mutate(|snap| {
                    snap.bt_game_mode = applied;
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_game_mode = Some(applied);
                        vu.bt_latency_ms = Some(latency_ms);
                    }
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_bt_game_mode(enabled),
        }
    }

    pub async fn set_prompt_tone_muted_async(
        &self,
        muted: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_prompt_tone_muted_with_persistence_async(muted, SwitchPersistenceMode::Persistent)
            .await
    }

    pub async fn set_prompt_tone_muted_with_persistence_async(
        &self,
        muted: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .set_prompt_tone_with_persistence(muted, 0, proto_mode, None)
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.prompt_tone_muted = muted;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_prompt_tone_with_persistence(muted, 0, proto_mode)
                    .await?;
                self.mutate(|snap| {
                    snap.prompt_tone_muted = muted;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_prompt_tone_muted(muted),
        }
    }

    pub async fn set_boot_default_input_async(
        &self,
        boot_default_source: Option<InputSource>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_boot_default_input_with_persistence_async(
            boot_default_source,
            SwitchPersistenceMode::Persistent,
        )
        .await
    }

    pub async fn set_boot_default_input_with_persistence_async(
        &self,
        boot_default_source: Option<InputSource>,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let proto_mode = persistence.into_protocol();
        let flags_val = if boot_default_source.is_some() {
            V2_FLAG_BOOT_SOURCE_OVERRIDE
        } else {
            0
        };
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .call_value(
                        RpcMethod::DeviceSetBootConfig,
                        json!({
                            "bootDefaultSource": boot_default_source,
                            "flagsMask": V2_FLAG_BOOT_SOURCE_OVERRIDE,
                            "flagsVal": flags_val,
                            "persistence": proto_mode,
                        }),
                        None,
                    )
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.boot_config.boot_default_source = boot_default_source;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                let cfg = ctrl
                    .set_boot_config_with_persistence(
                        boot_default_source,
                        V2_FLAG_BOOT_SOURCE_OVERRIDE,
                        flags_val,
                        proto_mode,
                    )
                    .await?;
                self.mutate(|snap| {
                    snap.boot_config = cfg;
                    snap.prompt_tone_muted = cfg.prompt_tone_muted;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.set_boot_default_input(boot_default_source)
            }
        }
    }

    pub async fn set_ldac_enabled_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .call_value(
                        RpcMethod::DeviceSetLdac,
                        json!({ "enabled": enabled }),
                        None,
                    )
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.ldac_enabled = enabled;
                    snap.refresh_stream();
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_ldac(enabled).await?;
                self.mutate(|snap| {
                    snap.ldac_enabled = enabled;
                    snap.refresh_stream();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_ldac_enabled(enabled),
        }
    }

    // ========================================================================
    // 扩展声学、社区与离线固件业务实现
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

    #[cfg(test)]
    pub fn import_apo_text(&self, text: &str) -> Result<ApoImportResult, CommandError> {
        let max_bands = self.lock().map_or(PEQ_BAND_COUNT, |g| {
            usize::from(g.capabilities.max_peq_bands)
        });
        import_apo_text_command(text, max_bands)
    }

    pub fn import_apo_text_with_limit(
        &self,
        text: &str,
        max_bands: Option<usize>,
    ) -> Result<ApoImportResult, CommandError> {
        let limit = match max_bands {
            Some(n) => n,
            None => self.lock().map_or(PEQ_BAND_COUNT, |g| {
                usize::from(g.capabilities.max_peq_bands)
            }),
        };
        import_apo_text_command(text, limit)
    }

    pub fn export_apo_text(
        &self,
        bands: &[PeqBand],
        pre_gain_db: f32,
    ) -> Result<String, CommandError> {
        let _ = self;
        export_apo_text_command(bands, pre_gain_db)
    }

    pub async fn get_community_session(&self) -> Result<CommunitySessionDto, CommandError> {
        self.community.get_session().await
    }

    pub async fn login_community(
        &self,
        req: CommunityLoginRequest,
    ) -> Result<CommunitySessionDto, CommandError> {
        self.community.login(req).await
    }

    pub async fn community_send_email_code(
        &self,
        region: CommunityRegionDto,
        email: &str,
    ) -> Result<(), CommandError> {
        self.community.send_email_code(region, email).await
    }

    pub async fn community_register(
        &self,
        request: CommunityRegisterRequest,
    ) -> Result<CommunityRegisterResultDto, CommandError> {
        self.community.register(request).await
    }

    pub async fn logout_community(&self) -> Result<CommunitySessionDto, CommandError> {
        self.community.logout().await
    }

    pub async fn list_community_presets(
        &self,
        query: Option<String>,
        tag_id: Option<String>,
        page: Option<u32>,
        page_size: Option<u32>,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        self.community
            .list_presets(query, tag_id, page, page_size)
            .await
    }

    pub async fn toggle_community_like(
        &self,
        preset_id: &str,
    ) -> Result<CommunityLikeResultDto, CommandError> {
        self.community.toggle_like(preset_id).await
    }

    pub async fn toggle_community_favorite(
        &self,
        preset_id: &str,
    ) -> Result<CommunityFavoriteResultDto, CommandError> {
        self.community.toggle_favorite(preset_id).await
    }

    pub async fn list_community_favorites(
        &self,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        self.community.list_favorites().await
    }

    pub async fn list_my_community_presets(
        &self,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        self.community.list_my_presets().await
    }

    pub async fn delete_community_preset(&self, preset_id: &str) -> Result<(), CommandError> {
        self.community.delete_preset(preset_id).await
    }

    pub async fn list_community_tags(&self) -> Result<Vec<CommunityTagDto>, CommandError> {
        self.community.list_tags().await
    }

    pub async fn list_community_comments(
        &self,
        preset_id: &str,
    ) -> Result<Vec<CommunityCommentDto>, CommandError> {
        self.community.list_comments(preset_id).await
    }

    pub async fn post_community_comment(
        &self,
        preset_id: &str,
        content: &str,
    ) -> Result<CommunityCommentDto, CommandError> {
        self.community.post_comment(preset_id, content).await
    }

    #[cfg(test)]
    pub(crate) fn cached_preset_comments_count(&self, preset_id: &str) -> Option<u32> {
        self.community.cached_preset_comments_count(preset_id)
    }

    pub async fn fetch_community_avatar(&self, path_or_url: &str) -> Result<String, CommandError> {
        self.community.fetch_avatar_data_url(path_or_url).await
    }

    pub async fn fetch_official_fr_catalog(&self) -> Result<OfficialFrCatalogDto, CommandError> {
        self.community.fetch_official_fr_catalog().await
    }

    pub async fn fetch_reference_curve_points(
        &self,
        file_path: &str,
    ) -> Result<Vec<FrPointDto>, CommandError> {
        self.community.fetch_reference_curve_points(file_path).await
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
        #[cfg(desktop)]
        {
            build_offline_patch_fot_command(req, &self.offline_builds_dir)
        }
        #[cfg(not(desktop))]
        {
            let _ = (self, req);
            Err(CommandError::unsupported_platform_capability(
                "offline_firmware_build",
                "unsupported_platform",
                "当前移动平台不支持离线 .fot 补丁构建，请导入已校验的固件镜像进行 BLE OTA 升级",
            ))
        }
    }

    #[allow(clippy::too_many_lines)]
    pub async fn run_ota_preflight(&self, fot_path: &str) -> Result<OtaPreflightDto, CommandError> {
        let fot_result = inspect_fot_file_command(fot_path);
        let (fot_verified, fot_detail) = match &fot_result {
            Ok(info) => (
                info.valid,
                format!("{} B · {}", info.size_bytes, info.detected_profile.as_str()),
            ),
            Err(err) => {
                let reason = err
                    .details
                    .as_ref()
                    .and_then(|d| d.get("reason"))
                    .and_then(Value::as_str)
                    .unwrap_or("fot_validation_failed");
                (false, format!("Firmware image check failed ({reason})"))
            }
        };

        let (ble_connected, usb_disconnected, gaia_core_verified, daemon_unreachable) =
            if self.is_preview_active() {
                let snap = self.lock()?;
                let usb_off = !snap.transport_mode.contains("usb");
                let ble = snap.connected && usb_off;
                (ble, usb_off, ble, false)
            } else {
                #[cfg(feature = "dev-debug")]
                let dev_mock_ctrl = self.dev_debug.mock_controller();
                #[cfg(not(feature = "dev-debug"))]
                let dev_mock_ctrl: Option<Arc<Mm3aController>> = None;

                if let Some(mock_ctrl) = dev_mock_ctrl {
                    let (has_hid, has_ble) = mock_ctrl.transport_status().await;
                    (has_ble, !has_hid, has_ble, false)
                } else {
                    #[cfg(desktop)]
                    let daemon_result = if let Some(daemon) = &self.daemon_backend
                        && (daemon.ping().await.is_ok() || self.controller.is_none())
                    {
                        self.release_controller_transports().await;
                        Some(match query_daemon_transport_status(daemon).await {
                            Ok((hid_connected, ble_connected)) => {
                                (ble_connected, !hid_connected, ble_connected, false)
                            }
                            Err(_) => (false, false, false, true),
                        })
                    } else {
                        None
                    };
                    #[cfg(not(desktop))]
                    let daemon_result: Option<(bool, bool, bool, bool)> = None;

                    if let Some(res) = daemon_result {
                        res
                    } else if let Some(ctrl) = &self.controller {
                        self.refresh_in_process_controller_if_enabled(ctrl, false)
                            .await;
                        let (_, has_ble_after_usb) = ctrl.transport_status().await;
                        if !has_ble_after_usb {
                            self.refresh_in_process_controller_if_enabled(ctrl, true)
                                .await;
                        }
                        let (has_hid, has_ble) = ctrl.transport_status().await;
                        (has_ble, !has_hid, has_ble, false)
                    } else {
                        (false, true, false, false)
                    }
                }
            };

        let battery_or_ac_stable = ble_connected && !daemon_unreachable;
        let ready = !daemon_unreachable
            && ble_connected
            && usb_disconnected
            && gaia_core_verified
            && battery_or_ac_stable
            && fot_verified;

        let blocking_reason = if !fot_verified {
            Some("fot_not_verified".to_owned())
        } else if daemon_unreachable {
            Some("daemon_unavailable".to_owned())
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
                detail: if daemon_unreachable {
                    "Local device service is unreachable; cannot verify Bluetooth upgrade link"
                        .to_owned()
                } else if ble_connected {
                    "Wireless Bluetooth upgrade link ready".to_owned()
                } else {
                    "Bluetooth upgrade link not connected".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "usb_unplugged".to_owned(),
                passed: usb_disconnected,
                detail: if daemon_unreachable {
                    "Local device service is unreachable; cannot verify USB-C cable status"
                        .to_owned()
                } else if usb_disconnected {
                    "USB-C data cable physically disconnected".to_owned()
                } else {
                    "USB-C cable still connected; unplug USB-C before wireless upgrade".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "gaia_core".to_owned(),
                passed: gaia_core_verified,
                detail: if daemon_unreachable {
                    "Local device service is unreachable; cannot verify speaker identity".to_owned()
                } else if gaia_core_verified {
                    "Speaker identity verified over Bluetooth (MOONDROP MM3A)".to_owned()
                } else {
                    "Speaker identity not yet verified over Bluetooth".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "ac_power".to_owned(),
                passed: battery_or_ac_stable,
                detail: if battery_or_ac_stable {
                    "AC mains supply ready (manual confirmation still required in checklist)"
                        .to_owned()
                } else {
                    "Connect MM3A over Bluetooth and confirm stable AC mains supply".to_owned()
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

    #[cfg(test)]
    pub async fn start_ble_ff15_ota(
        &self,
        req: &StartBleOtaRequest,
    ) -> Result<(Option<StudioSnapshotDto>, OtaStatusDto), CommandError> {
        self.start_ble_ff15_ota_with_notifier(req, None).await
    }

    #[allow(clippy::too_many_lines)]
    pub async fn start_ble_ff15_ota_with_notifier(
        &self,
        req: &StartBleOtaRequest,
        on_snapshot_updated: Option<SnapshotNotifier>,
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
        // 交叉核验实测 .fot 档位与请求 targetProfile，防止选错固件（如误将 debug 刷作原厂回滚）。
        let (detected_profile, _) = detect_fot_profile_from_bytes(&fot_bytes)?;
        let expected_profile = req.target_profile.as_str();
        if let Some(detected) = detected_profile
            && detected != expected_profile
        {
            return Err(CommandError::fot_validation_failed(
                format!(
                    "目标刷机档位（{expected_profile}）与实测 .fot 镜像档位（{detected}）冲突，已拦截以防误刷"
                ),
                Some(json!({
                    "reason": "ota_target_profile_mismatch",
                    "targetProfile": expected_profile,
                    "detectedProfile": detected,
                })),
            ));
        }

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let preflight = self.run_ota_preflight(trimmed_path).await?;
                if preflight.blocking_reason.as_deref() == Some("daemon_unavailable") {
                    return Err(CommandError::daemon_unavailable(
                        "本地 mm3a-daemon 守护进程不可达，无法启动 BLE FF15 OTA 刷机",
                        Some(json!({ "reason": "daemon_unavailable" })),
                    ));
                }
                if !preflight.ble_connected {
                    return Err(CommandError::ota_preflight_failed(
                        "未建立 BLE 连接，无法启动 BLE FF15 OTA 刷机",
                        Some(json!({ "reason": "ble_not_connected" })),
                    ));
                }
                if !preflight.usb_disconnected {
                    return Err(CommandError::ota_preflight_failed(
                        "检测到 USB-C HID 线缆仍处于连接状态，请先拔掉 USB-C 线缆后再进行 BLE FF15 OTA 刷机（ADR-005）",
                        Some(json!({ "reason": "usb_still_connected" })),
                    ));
                }
                if !preflight.ready {
                    return Err(CommandError::ota_preflight_failed(
                        "BLE FF15 OTA 刷前安全预检未通过",
                        Some(json!({
                            "reason": preflight
                                .blocking_reason
                                .as_deref()
                                .unwrap_or("ota_preflight_failed"),
                        })),
                    ));
                }

                let receipt_path = self
                    .offline_builds_dir
                    .join(format!("ota-receipt-{}.json", std::process::id()));
                daemon
                    .call_value(
                        RpcMethod::OtaStart,
                        json!({
                            "fotPath": trimmed_path,
                            "usbCableDisconnected": preflight.usb_disconnected,
                            "acPowerStable": true,
                            "receiptPath": receipt_path.display().to_string(),
                            "postCommitHoldMs": OTA_MIN_POST_COMMIT_HOLD_MS,
                        }),
                        None,
                    )
                    .await?;
                let status = OtaStatusDto {
                    phase: "handshaking".to_owned(),
                    blocks_sent: 0,
                    total_blocks: FOT_BLOCKS,
                    min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                    hold_remaining_ms: 0,
                    last_error: None,
                };
                let updated = self.mutate(|snap| {
                    snap.ota = status.clone();
                    Ok(())
                })?;
                spawn_daemon_ota_progress_tracker(
                    daemon.clone(),
                    Arc::clone(&self.inner),
                    on_snapshot_updated,
                );
                Ok((Some(updated), status))
            }
            ActiveBackend::Controller(ctrl) => {
                if self.native_discovery_enabled() && !self.is_ota_active() {
                    let _guard = self.discovery_lock.lock().await;
                    #[cfg(desktop)]
                    {
                        let source = NativeDiscoverySource::default();
                        let _ = refresh_native_transports(&ctrl, &source, false).await;
                    }
                }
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
                let (progress_tx, mut progress_rx) =
                    tokio::sync::watch::channel(OtaProgress::default());
                let inner_for_watch = Arc::clone(&self.inner);
                let notifier_for_watch = on_snapshot_updated.clone();
                let watch_task = tokio::spawn(async move {
                    while progress_rx.changed().await.is_ok() {
                        let latest = progress_rx.borrow().clone();
                        let dto = map_ota_progress_to_dto(&latest);
                        apply_ota_status_and_notify(
                            &inner_for_watch,
                            notifier_for_watch.as_ref(),
                            dto,
                        );
                    }
                });
                let flash_res = ctrl
                    .flash_fot_ble(&fot_bytes, ctx, &cfg, Some(progress_tx))
                    .await;
                let _ = watch_task.await;
                let report = match flash_res {
                    Ok(report) => report,
                    Err(err) => {
                        // 刷写中途任意失败必须显式推进至 failed 终态，避免 snap.ota 滞留
                        // handshaking/streaming 导致主窗退出拦截与 UI 控件永久锁死。
                        let prev = self.inner.lock().map_or_default(|g| g.ota.clone());
                        let failed = OtaStatusDto {
                            phase: "failed".to_owned(),
                            blocks_sent: prev.blocks_sent,
                            total_blocks: prev.total_blocks.max(1),
                            min_post_commit_hold_ms: prev
                                .min_post_commit_hold_ms
                                .max(OTA_MIN_POST_COMMIT_HOLD_MS),
                            hold_remaining_ms: 0,
                            last_error: Some(err.to_string()),
                        };
                        apply_ota_status_and_notify(
                            &self.inner,
                            on_snapshot_updated.as_ref(),
                            failed,
                        );
                        return Err(err.into());
                    }
                };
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
                let updated = self.mutate(|snap| {
                    snap.ota = status.clone();
                    Ok(())
                })?;
                Ok((Some(updated), status))
            }
            ActiveBackend::Preview => {
                // 仅开发预览模式边界：绝不伪造真实硬件已完成 1674/1674 刷写或提前切换固件轨道。
                let status = OtaStatusDto {
                    phase: "preview_simulated".to_owned(),
                    blocks_sent: 0,
                    total_blocks: FOT_BLOCKS,
                    min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                    hold_remaining_ms: 0,
                    last_error: Some(
                        "开发预览模式仅用于界面流程校验，未向真实 MM3A 硬件写入任何固件数据"
                            .to_owned(),
                    ),
                };
                let updated = self.mutate(|snap| {
                    snap.ota = status.clone();
                    Ok(())
                })?;
                Ok((Some(updated), status))
            }
            ActiveBackend::None => Err(CommandError::device_not_found(
                "未检测到已连接的 MM3A BLE 设备，生产模式拒绝伪造 OTA 刷机",
                Some(json!({ "reason": "ble_not_connected" })),
            )),
        }
    }

    pub async fn bt_enter_pairing_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .call_value(RpcMethod::DeviceBtEnterPairing, json!({}), None)
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_state = Some(0x01);
                    }
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.bt_enter_pairing().await?;
                self.mutate(|snap| {
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_state = Some(0x01);
                    }
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                if !snap.capabilities.supports_hid_snapshot
                    && !snap.capabilities.supports_ble_gaia_f31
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
            }),
        }
    }

    pub async fn bt_clear_pdl_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .call_value(RpcMethod::DeviceBtClearPdl, json!({}), None)
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_state = Some(0x01);
                        vu.bt_link_count = Some(0);
                    }
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.bt_clear_pdl().await?;
                self.mutate(|snap| {
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_state = Some(0x01);
                        vu.bt_link_count = Some(0);
                    }
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                if !snap.capabilities.supports_hid_snapshot
                    && !snap.capabilities.supports_ble_gaia_f31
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
            }),
        }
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

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon.clear_bt_pair_and_power_off(true, None).await?;
                self.mutate(|snap| {
                    snap.connected = false;
                    snap.can_control_off_timer = false;
                    "powered_off".clone_into(&mut snap.transport_mode);
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_state = Some(0);
                        vu.bt_link_count = Some(0);
                    }
                    snap.refresh_stream();
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
                    .await?;
                self.mutate(|snap| {
                    snap.connected = false;
                    snap.can_control_off_timer = false;
                    "powered_off".clone_into(&mut snap.transport_mode);
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_state = Some(0);
                        vu.bt_link_count = Some(0);
                    }
                    snap.refresh_stream();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                snap.connected = false;
                snap.can_control_off_timer = false;
                "powered_off".clone_into(&mut snap.transport_mode);
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0);
                    vu.bt_link_count = Some(0);
                }
                snap.refresh_stream();
                Ok(())
            }),
        }
    }

    pub async fn set_multipoint_labs_async(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_multipoint_labs_with_persistence_async(
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
            SwitchPersistenceMode::Persistent,
        )
        .await
    }

    pub async fn set_multipoint_labs_with_persistence_async(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if enabled && (!acknowledge_labs_risk || !disable_ldac_automatically) {
            return Err(CommandError::invalid_args(
                "启用蓝牙一拖二 Labs 前必须确认实验风险并自动关闭 Sony LDAC 以防 A2DP 内存缓冲冲突",
                Some(json!({ "reason": "multipoint_ldac_mutex" })),
            ));
        }

        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                daemon
                    .set_multipoint_labs_with_persistence(
                        enabled,
                        acknowledge_labs_risk,
                        disable_ldac_automatically,
                        proto_mode,
                        None,
                    )
                    .await?;
                self.mutate(|snap| {
                    snap.connected = true;
                    snap.multipoint_enabled = enabled;
                    if enabled {
                        snap.ldac_enabled = false;
                    }
                    snap.refresh_stream();
                    Ok(())
                })
            }
            ActiveBackend::Controller(ctrl) => {
                let (applied, ldac_forced_off) = ctrl
                    .set_multipoint_labs_with_persistence(
                        enabled,
                        acknowledge_labs_risk,
                        disable_ldac_automatically,
                        proto_mode,
                    )
                    .await?;
                self.mutate(|snap| {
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
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                if !snap.capabilities.supports_hid_snapshot
                    && !snap.capabilities.supports_ble_gaia_f31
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
            }),
        }
    }

    pub async fn read_acm_i2c_register_async(
        &self,
        bus_address: &str,
        page: u8,
        reg: u8,
    ) -> Result<I2cRegisterSnapshotDto, CommandError> {
        let addr = validate_acm_single_read(bus_address, page, reg)?;

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let res = daemon
                    .debug_acm_i2c_read(AcmI2cReadRequest {
                        chip_addr: addr,
                        page,
                        reg,
                        len: 1,
                    })
                    .await?;
                let val = res.data.first().copied().ok_or_else(|| {
                    CommandError::transport_io(
                        format!(
                            "读取 ACM8625S 寄存器 (chip=0x{addr:02X}, page=0x{page:02X}, reg=0x{reg:02X}) 返回空数据"
                        ),
                        Some(json!({
                            "reason": "transport_io",
                            "chipAddr": format!("0x{addr:02X}"),
                            "page": format!("0x{page:02X}"),
                            "reg": format!("0x{reg:02X}"),
                        })),
                    )
                })?;
                let entry = format_acm_register_snapshot(addr, page, reg, val, false);
                self.cache_debug_register(entry.clone());
                return Ok(entry);
            }
            ActiveBackend::Controller(ctrl) => {
                let res = ctrl
                    .debug_acm_i2c_read(AcmI2cReadRequest {
                        chip_addr: addr,
                        page,
                        reg,
                        len: 1,
                    })
                    .await?;
                let val = res.data.first().copied().ok_or_else(|| {
                    CommandError::transport_io(
                        format!(
                            "读取 ACM8625S 寄存器 (chip=0x{addr:02X}, page=0x{page:02X}, reg=0x{reg:02X}) 返回空数据"
                        ),
                        Some(json!({
                            "reason": "transport_io",
                            "chipAddr": format!("0x{addr:02X}"),
                            "page": format!("0x{page:02X}"),
                            "reg": format!("0x{reg:02X}"),
                        })),
                    )
                })?;
                let entry = format_acm_register_snapshot(addr, page, reg, val, false);
                self.cache_debug_register(entry.clone());
                return Ok(entry);
            }
            ActiveBackend::Preview | ActiveBackend::None => {}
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

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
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
            ActiveBackend::Controller(ctrl) => {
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
            ActiveBackend::Preview | ActiveBackend::None => {}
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
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let snap = self.lock()?.clone();
                if snap.connected && snap.firmware_track != FirmwareTrack::V2Debug {
                    return Err(CommandError::unsupported_capability(
                        "debug_ram_snapshot",
                        FirmwareTrack::V2Debug,
                        snap.firmware_track,
                    ));
                }
                let ram = daemon.debug_ram_snapshot(&RamSnapshotRegion::ALL).await?;
                return self.build_debug_ram_dto(&snap, Some(&ram.regions));
            }
            ActiveBackend::Controller(ctrl) => {
                let (has_hid, has_ble) = ctrl.transport_status().await;
                if !has_hid && !has_ble {
                    return Err(CommandError::device_not_found(
                        "未检测到已连接的 MOONDROP MM3A 设备（请连接 USB-C 或 BLE 后重试）",
                        Some(json!({ "reason": "no_transport" })),
                    ));
                }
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
                return self.build_debug_ram_dto(&snap, Some(&ram.regions));
            }
            ActiveBackend::Preview | ActiveBackend::None => {}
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
        self.build_debug_ram_dto(&snap, None)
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

    #[allow(clippy::too_many_lines)]
    pub(crate) fn build_debug_ram_dto(
        &self,
        snap: &StudioSnapshotDto,
        ram_entries: Option<&[mm3a_core::RamSnapshotEntry]>,
    ) -> Result<DebugRamSnapshotDto, CommandError> {
        // 当存在真机硬件实读（`ram_entries.is_some()`）时，必须严检 `V2CfgRam.raw_hex`
        // 合法且 >= 16 B，绝不允许回退到本地缓存伪造；仅在无硬件实读（预览模式 `None`）时由快照投影。
        let (nvram_page0_hex, crc8_byte, v2_flags_byte) = if let Some(list) = ram_entries {
            let bytes = list
                .iter()
                .find(|e| e.region == RamSnapshotRegion::V2CfgRam)
                .and_then(|e| e.raw_hex.as_deref())
                .and_then(parse_compact_hex_bytes)
                .filter(|b| b.len() >= 16)
                .ok_or_else(|| {
                    CommandError::protocol_error(
                        "固件调试 RAM 快照缺少合法的 16 字节 V2CfgRam.raw_hex，已拒绝以本地缓存替代",
                        Some(json!({
                            "reason": "protocol_error",
                            "field": "V2CfgRam.raw_hex",
                        })),
                    )
                })?;
            let slice16 = &bytes[..16];
            (
                format_spaced_upper_hex(slice16),
                slice16[V2_NVRAM_CRC_OFFSET],
                slice16[3],
            )
        } else {
            let nvram_cfg = V2NvramConfig {
                schema_ver: 1,
                flags: snap.boot_config.v2_flags,
                sleep_timeout_sec: snap.sleep.timeout_sec,
                led_brightness: snap.led.brightness,
                custom_rgb: [snap.led.r, snap.led.g, snap.led.b],
                boot_default_source: snap.boot_config.boot_default_source,
                reserved: [0; 4],
            };
            let encoded = nvram_cfg.encode()?;
            (
                format_spaced_upper_hex(&encoded),
                encoded[V2_NVRAM_CRC_OFFSET],
                snap.boot_config.v2_flags,
            )
        };

        let ring_entry = ram_entries
            .and_then(|list| list.iter().find(|e| e.region == RamSnapshotRegion::RingLog));
        let ring_raw_bytes = ring_entry
            .and_then(|e| e.raw_hex.as_deref())
            .and_then(parse_compact_hex_bytes);
        let ring_log_head = ring_entry.and_then(|e| {
            e.summary
                .get("ringHead")
                .and_then(Value::as_u64)
                .and_then(|v| u8::try_from(v).ok())
                .or_else(|| ring_raw_bytes.as_deref().and_then(|b| b.first().copied()))
        });
        let ring_log_hex = ring_raw_bytes.as_deref().map(format_spaced_upper_hex);
        let ring_log_events = ring_raw_bytes.as_deref().filter(|b| b.len() >= 6).map(|b| {
            let mut entries = [0_u8; 5];
            entries.copy_from_slice(&b[1..6]);
            let ring = DebugRingLog {
                head: ring_log_head.unwrap_or(b[0]),
                entries,
            };
            ring.chronological_entries()
                .into_iter()
                .map(|(slot, raw_byte, evt)| DebugRingEventDto {
                    slot: u8::try_from(slot).unwrap_or(0),
                    raw_byte,
                    raw_hex: format!("0x{raw_byte:02X}"),
                    category: evt.category().to_owned(),
                    name: evt.code_name().to_owned(),
                })
                .collect::<Vec<_>>()
        });

        let regions_raw_hex = ram_entries.and_then(|list| {
            let mut map = BTreeMap::new();
            for entry in list {
                if let Some(raw_hex) = entry.raw_hex.as_deref()
                    && let Some(bytes) = parse_compact_hex_bytes(raw_hex)
                {
                    let key = match entry.region {
                        RamSnapshotRegion::V2CfgRam => "v2_cfg_ram",
                        RamSnapshotRegion::VuMeters => "vu_meters",
                        RamSnapshotRegion::BtTelemetry => "bt_telemetry",
                        RamSnapshotRegion::SysState => "sys_state",
                        RamSnapshotRegion::RingLog => "ring_log",
                    };
                    map.insert(key.to_owned(), format_spaced_upper_hex(&bytes));
                }
            }
            if map.is_empty() { None } else { Some(map) }
        });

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

        Ok(DebugRamSnapshotDto {
            captured_at: current_iso8601_utc(),
            firmware_track: snap.firmware_track,
            nvram_page0_hex,
            v2_cfg_crc8_hex: format!("0x{crc8_byte:02X}"),
            v2_flags_hex: format!("0x{v2_flags_byte:02X}"),
            active_source_code: snap.input_source.as_u8(),
            bt_state_code,
            bt_codec_code,
            bt_latency_ms,
            bt_link_count,
            sample_rate_hz,
            registers,
            ring_log_head,
            ring_log_hex,
            ring_log_events,
            regions_raw_hex,
        })
    }
}

#[cfg(feature = "dev-debug")]
impl StudioState {
    pub fn dev_debug(&self) -> &crate::dev_debug::DevDebugState {
        &self.dev_debug
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_dev_trace(
        &self,
        kind: impl Into<String>,
        name: impl Into<String>,
        ok: bool,
        duration_ms: Option<u64>,
        revision: Option<u64>,
        error_code: Option<String>,
        detail: Value,
    ) {
        self.dev_debug
            .record_trace(kind, name, ok, duration_ms, revision, error_code, detail);
    }

    /// 同步安装初始进程内 Mock 轨道（供 `lib.rs` `setup` 读取 `MM3A_MOCK_TRACK` 时使用）。
    pub fn install_dev_mock_track_sync(&self, track: FirmwareTrack) {
        let _ = self.dev_debug.install_mock_track(track);
        let mut preview_guard = self
            .preview_active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *preview_guard = false;
        self.record_dev_trace(
            "dev",
            "install_dev_mock_track",
            true,
            None,
            None,
            None,
            json!({ "track": track }),
        );
    }

    /// 在进程内动态切换/启用 `InMemoryMockTransport` 到目标固件轨道，刷新真实 `Mm3aController` 并返回最新快照。
    pub async fn dev_switch_mock_track_async(
        &self,
        track: FirmwareTrack,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let started = std::time::Instant::now();
        let _ = self.dev_debug.install_mock_track(track);
        {
            let mut preview_guard = self
                .preview_active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *preview_guard = false;
        }
        {
            let mut snap_guard = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            snap_guard.vu = None;
        }
        let refreshed = self.refresh_snapshot_with_ble_scan(false).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match &refreshed {
            Ok(snap) => {
                self.record_dev_trace(
                    "dev",
                    "dev_switch_mock_track",
                    true,
                    Some(duration_ms),
                    Some(snap.revision),
                    None,
                    json!({
                        "track": track,
                        "detectedTrack": snap.firmware_track,
                        "transportMode": snap.transport_mode,
                    }),
                );
            }
            Err(err) => {
                self.record_dev_trace(
                    "dev",
                    "dev_switch_mock_track",
                    false,
                    Some(duration_ms),
                    None,
                    Some(format!("{:?}", err.code)),
                    json!({
                        "track": track,
                        "details": err.details,
                    }),
                );
            }
        }
        refreshed
    }

    /// 一次性应用复合开发测试场景（固件轨道 + 传输模式 + 在线态），返回最新脱敏快照。
    pub async fn dev_apply_scenario_async(
        &self,
        request: crate::dev_debug::DevApplyScenarioRequest,
    ) -> Result<crate::dev_debug::DevApplyScenarioResultDto, CommandError> {
        let started = std::time::Instant::now();
        let _ = self.dev_debug.install_mock_scenario(
            request.track,
            request.transport_mode,
            request.online,
        );
        {
            let mut preview_guard = self
                .preview_active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *preview_guard = false;
        }
        {
            let mut snap_guard = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            snap_guard.vu = None;
        }
        let refreshed = self.refresh_snapshot_with_ble_scan(false).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match &refreshed {
            Ok(snap) => {
                self.record_dev_trace(
                    "dev",
                    "dev_apply_scenario",
                    true,
                    Some(duration_ms),
                    Some(snap.revision),
                    None,
                    json!({
                        "track": request.track,
                        "transportMode": request.transport_mode,
                        "online": request.online,
                        "connected": snap.connected,
                        "resolvedTransportMode": snap.transport_mode,
                    }),
                );
            }
            Err(err) => {
                self.record_dev_trace(
                    "dev",
                    "dev_apply_scenario",
                    false,
                    Some(duration_ms),
                    None,
                    Some(format!("{:?}", err.code)),
                    json!({
                        "track": request.track,
                        "transportMode": request.transport_mode,
                        "online": request.online,
                        "details": err.details,
                    }),
                );
            }
        }
        let snapshot = refreshed?;
        Ok(crate::dev_debug::DevApplyScenarioResultDto {
            track: request.track,
            transport_mode: request.transport_mode,
            online: request.online,
            snapshot,
        })
    }

    /// 返回单次全量开发诊断快照（聚合后端路由、Mock 轨道、状态快照、窗口列表、TX 计数与 trace 总数）。
    pub async fn dev_dump_diagnostics_async(
        &self,
        windows: Vec<crate::dev_debug::DevWindowStateDto>,
    ) -> Result<crate::dev_debug::DevDiagnosticsDumpDto, CommandError> {
        let active_backend = match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(_) => "daemon",
            ActiveBackend::Controller(_) => "controller",
            ActiveBackend::Preview => "preview",
            ActiveBackend::None => "none",
        }
        .to_owned();
        let snapshot = self.snapshot()?;
        let preview_active = self.is_preview_active();
        let is_ota_active = is_ota_phase_active(&snapshot.ota.phase);
        #[cfg(desktop)]
        let daemon_endpoint = self
            .daemon_backend
            .as_ref()
            .map(|d| d.endpoint().display().to_string());
        #[cfg(not(desktop))]
        let daemon_endpoint: Option<String> = None;
        let controller_session_generation = self
            .dev_debug
            .mock_controller()
            .or_else(|| self.controller.clone())
            .map(|ctrl| ctrl.session_generation().0);
        let mock_track = self.dev_debug.mock_track();
        let mock_tx_counts = self.dev_debug.mock_tx_counts();
        let trace_count = self.dev_debug.trace_count();

        Ok(crate::dev_debug::DevDiagnosticsDumpDto {
            active_backend,
            mock_track,
            snapshot,
            preview_active,
            allow_preview: self.allow_preview,
            enable_native_discovery: self.native_discovery_enabled(),
            is_ota_active,
            daemon_endpoint,
            controller_session_generation,
            windows,
            mock_tx_counts,
            trace_count,
        })
    }

    /// 在 `offline_builds_dir` 中生成合法合成 `.fot` 容器（严格防路径穿越）。
    pub fn dev_build_synthetic_fot(
        &self,
        file_name: Option<&str>,
    ) -> Result<crate::dev_debug::DevSyntheticFotDto, CommandError> {
        let res = crate::dev_debug::build_synthetic_fot_in_dir(&self.offline_builds_dir, file_name);
        match &res {
            Ok(dto) => {
                self.record_dev_trace(
                    "dev",
                    "dev_build_synthetic_fot",
                    true,
                    None,
                    None,
                    None,
                    json!({
                        "sizeBytes": dto.size_bytes,
                        "sha256Prefix": &dto.sha256[..dto.sha256.len().min(12)],
                    }),
                );
            }
            Err(err) => {
                self.record_dev_trace(
                    "dev",
                    "dev_build_synthetic_fot",
                    false,
                    None,
                    None,
                    Some(format!("{:?}", err.code)),
                    json!({ "details": err.details }),
                );
            }
        }
        res
    }

    /// 在进程内状态快照上设置模拟 OTA 阶段，供验证 OTA 防误退守卫与 UI 展示。
    pub fn set_dev_mock_ota_phase(&self, phase: &str, hold_remaining_ms: u64) -> StudioSnapshotDto {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        phase.clone_into(&mut guard.ota.phase);
        guard.ota.hold_remaining_ms = hold_remaining_ms;
        guard.revision = guard.revision.saturating_add(1);
        guard.clone()
    }
}

fn parse_compact_hex_bytes(hex: &str) -> Option<Vec<u8>> {
    let cleaned: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for idx in (0..cleaned.len()).step_by(2) {
        let byte = u8::from_str_radix(&cleaned[idx..idx + 2], 16).ok()?;
        out.push(byte);
    }
    Some(out)
}

fn format_spaced_upper_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for (idx, byte) in bytes.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let _ = write!(&mut out, "{byte:02X}");
    }
    out
}

/// 严格提取守护进程 RPC 响应中的必填 `u8` 字段；缺失或类型错误时 Fail-Closed 返回 `ProtocolError`。
#[cfg(desktop)]
pub(crate) fn require_daemon_rpc_u8(
    res: &Value,
    method: &'static str,
    field: &'static str,
) -> Result<u8, CommandError> {
    res.get(field)
        .and_then(Value::as_u64)
        .and_then(|v| u8::try_from(v).ok())
        .ok_or_else(|| {
            CommandError::protocol_error(
                format!("守护进程 `{method}` 响应缺少合法 u8 字段 `{field}`"),
                Some(json!({
                    "reason": "daemon_rpc_protocol_error",
                    "method": method,
                    "field": field,
                })),
            )
        })
}

/// 严格提取守护进程 RPC 响应中的必填 `u16` 字段；缺失或类型错误时 Fail-Closed 返回 `ProtocolError`。
#[cfg(desktop)]
pub(crate) fn require_daemon_rpc_u16(
    res: &Value,
    method: &'static str,
    field: &'static str,
) -> Result<u16, CommandError> {
    res.get(field)
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok())
        .ok_or_else(|| {
            CommandError::protocol_error(
                format!("守护进程 `{method}` 响应缺少合法 u16 字段 `{field}`"),
                Some(json!({
                    "reason": "daemon_rpc_protocol_error",
                    "method": method,
                    "field": field,
                })),
            )
        })
}

/// 严格提取守护进程 RPC 响应中的必填有限 `f32` 字段；缺失、非数字或非有限数时 Fail-Closed 返回 `ProtocolError`。
#[cfg(desktop)]
pub(crate) fn require_daemon_rpc_f32(
    res: &Value,
    method: &'static str,
    field: &'static str,
) -> Result<f32, CommandError> {
    #[allow(clippy::cast_possible_truncation)]
    res.get(field)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .ok_or_else(|| {
            CommandError::protocol_error(
                format!("守护进程 `{method}` 响应缺少合法 f32 字段 `{field}`"),
                Some(json!({
                    "reason": "daemon_rpc_protocol_error",
                    "method": method,
                    "field": field,
                })),
            )
        })
}

/// 严格提取守护进程 RPC 响应中的必填 `bool` 字段；缺失或类型错误时 Fail-Closed 返回 `ProtocolError`。
#[cfg(desktop)]
pub(crate) fn require_daemon_rpc_bool(
    res: &Value,
    method: &'static str,
    field: &'static str,
) -> Result<bool, CommandError> {
    res.get(field).and_then(Value::as_bool).ok_or_else(|| {
        CommandError::protocol_error(
            format!("守护进程 `{method}` 响应缺少合法 bool 字段 `{field}`"),
            Some(json!({
                "reason": "daemon_rpc_protocol_error",
                "method": method,
                "field": field,
            })),
        )
    })
}

/// 经 `device.list` RPC 查询守护进程真实传输链路连接态，返回 `(hid_connected, ble_connected)`。
#[cfg(desktop)]
async fn query_daemon_transport_status(
    daemon: &DaemonRpcBackend,
) -> Result<(bool, bool), CommandError> {
    let (_, val) = daemon
        .call_value(RpcMethod::DeviceList, json!({}), None)
        .await?;
    let devices = val.get("devices").and_then(Value::as_array);
    let hid_connected = devices.is_some_and(|list| {
        list.iter()
            .any(|dev| dev.get("hidConnected").and_then(Value::as_bool) == Some(true))
    });
    let ble_connected = devices.is_some_and(|list| {
        list.iter()
            .any(|dev| dev.get("bleConnected").and_then(Value::as_bool) == Some(true))
    });
    Ok((hid_connected, ble_connected))
}

fn map_ota_progress_to_dto(progress: &OtaProgress) -> OtaStatusDto {
    let total_blocks = progress.total_blocks.max(1);
    match progress.state {
        OtaState::PreFlightValidated
        | OtaState::VerifyingGaiaCore
        | OtaState::ReceiptSynced
        | OtaState::Authenticating
        | OtaState::Handshaking => OtaStatusDto {
            phase: "handshaking".to_owned(),
            blocks_sent: progress.blocks_sent,
            total_blocks,
            min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            hold_remaining_ms: 0,
            last_error: None,
        },
        OtaState::StreamingBlocks { sent, total } => OtaStatusDto {
            phase: "streaming".to_owned(),
            blocks_sent: sent.max(progress.blocks_sent),
            total_blocks: total.max(total_blocks),
            min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            hold_remaining_ms: 0,
            last_error: None,
        },
        OtaState::HoldingPostCommit { hold_ms } => OtaStatusDto {
            phase: "post_commit_hold".to_owned(),
            blocks_sent: progress.blocks_sent,
            total_blocks,
            min_post_commit_hold_ms: hold_ms.max(OTA_MIN_POST_COMMIT_HOLD_MS),
            hold_remaining_ms: progress.hold_remaining_ms,
            last_error: None,
        },
        OtaState::Completed { blocks_written } => OtaStatusDto {
            phase: "completed".to_owned(),
            blocks_sent: blocks_written.max(progress.blocks_sent),
            total_blocks,
            min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            hold_remaining_ms: 0,
            last_error: None,
        },
    }
}

#[cfg(desktop)]
fn map_daemon_ota_session_to_dto(session: &OtaSessionStatus) -> (OtaStatusDto, bool) {
    if session.in_progress {
        if let Some(progress) = &session.progress {
            return (map_ota_progress_to_dto(progress), false);
        }
        return (
            OtaStatusDto {
                phase: "handshaking".to_owned(),
                blocks_sent: 0,
                total_blocks: FOT_BLOCKS,
                min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                hold_remaining_ms: 0,
                last_error: None,
            },
            false,
        );
    }

    if let Some(err) = &session.last_error {
        let (blocks_sent, total_blocks) = session
            .progress
            .as_ref()
            .map_or((0, FOT_BLOCKS), |p| (p.blocks_sent, p.total_blocks.max(1)));
        return (
            OtaStatusDto {
                phase: "failed".to_owned(),
                blocks_sent,
                total_blocks,
                min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                hold_remaining_ms: 0,
                last_error: Some(err.message.clone()),
            },
            true,
        );
    }

    if let Some(report) = &session.last_report {
        return (
            OtaStatusDto {
                phase: "completed".to_owned(),
                blocks_sent: report.blocks_written,
                total_blocks: FOT_BLOCKS,
                min_post_commit_hold_ms: report
                    .post_commit_hold_ms
                    .max(OTA_MIN_POST_COMMIT_HOLD_MS),
                hold_remaining_ms: 0,
                last_error: None,
            },
            true,
        );
    }

    if let Some(progress) = &session.progress
        && matches!(progress.state, OtaState::Completed { .. })
    {
        return (map_ota_progress_to_dto(progress), true);
    }

    (OtaStatusDto::default(), true)
}

fn apply_ota_status_and_notify(
    inner: &Arc<Mutex<StudioSnapshotDto>>,
    notifier: Option<&SnapshotNotifier>,
    next_status: OtaStatusDto,
) {
    let updated = {
        let Ok(mut guard) = inner.lock() else {
            return;
        };
        if guard.ota == next_status {
            return;
        }
        guard.ota = next_status;
        guard.revision = guard.revision.saturating_add(1);
        guard.clone()
    };
    if let Some(cb) = notifier {
        cb(&updated);
    }
}

/// 后台追踪守护进程真实 OTA 进度：独立子任务转发 `ota.progress` 事件（避免 `select!` 取消半帧读取），
/// 并以低开销定时轮询 `ota.status` 兜底捕获终态（`completed` / `failed` / `idle`）。
#[cfg(desktop)]
fn spawn_daemon_ota_progress_tracker(
    daemon: DaemonRpcBackend,
    inner: Arc<Mutex<StudioSnapshotDto>>,
    notifier: Option<SnapshotNotifier>,
) {
    tokio::spawn(async move {
        let (evt_tx, mut evt_rx) = tokio::sync::mpsc::channel(32);
        let daemon_for_events = daemon.clone();
        let event_reader = tokio::spawn(async move {
            let Ok(mut client) = daemon_for_events.connect_client().await else {
                return;
            };
            if client
                .subscribe(&[EventTopic::OtaProgress, EventTopic::DaemonWarning])
                .await
                .is_err()
            {
                return;
            }
            while let Ok(Some(evt)) = client.next_event().await {
                if evt_tx.send(evt).await.is_err() {
                    break;
                }
            }
        });

        let mut poll_ticker = tokio::time::interval(std::time::Duration::from_millis(
            OTA_TRACKER_POLL_INTERVAL_MS,
        ));
        poll_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut events_open = true;
        let mut consecutive_poll_errors: u8 = 0;

        loop {
            let mut should_poll_status = false;

            if events_open {
                tokio::select! {
                    maybe_evt = evt_rx.recv() => {
                        match maybe_evt {
                            Some(evt) if evt.topic == EventTopic::OtaProgress => {
                                if let Ok(progress) = serde_json::from_value::<OtaProgress>(evt.payload) {
                                    let dto = map_ota_progress_to_dto(&progress);
                                    let is_completed = dto.phase == "completed";
                                    apply_ota_status_and_notify(&inner, notifier.as_ref(), dto);
                                    if is_completed {
                                        break;
                                    }
                                }
                            }
                            Some(evt) if evt.topic == EventTopic::DaemonWarning => {
                                should_poll_status = true;
                            }
                            Some(_) => {}
                            None => {
                                events_open = false;
                                should_poll_status = true;
                            }
                        }
                    }
                    _ = poll_ticker.tick() => {
                        should_poll_status = true;
                    }
                }
            } else {
                poll_ticker.tick().await;
                should_poll_status = true;
            }

            if should_poll_status {
                match daemon.ota_status().await {
                    Ok(session) => {
                        consecutive_poll_errors = 0;
                        let (dto, is_terminal) = map_daemon_ota_session_to_dto(&session);
                        apply_ota_status_and_notify(&inner, notifier.as_ref(), dto);
                        if is_terminal {
                            break;
                        }
                    }
                    Err(err) => {
                        consecutive_poll_errors = consecutive_poll_errors.saturating_add(1);
                        if consecutive_poll_errors >= OTA_TRACKER_MAX_CONSECUTIVE_ERRORS {
                            let failed = {
                                let prev = inner.lock().map_or_default(|g| g.ota.clone());
                                OtaStatusDto {
                                    phase: "failed".to_owned(),
                                    blocks_sent: prev.blocks_sent,
                                    total_blocks: prev.total_blocks,
                                    min_post_commit_hold_ms: prev.min_post_commit_hold_ms,
                                    hold_remaining_ms: 0,
                                    last_error: Some(format!(
                                        "与本地 mm3a-daemon 失去连接，无法继续追踪 OTA 进度：{err}"
                                    )),
                                }
                            };
                            apply_ota_status_and_notify(&inner, notifier.as_ref(), failed);
                            break;
                        }
                    }
                }
            }
        }

        event_reader.abort();
    });
}

/// 后台持久订阅 `mm3a-daemon` 热插拔与快照变更事件（失败指数退避重连，绝不阻塞宿主启动）。
#[cfg(all(desktop, test))]
pub async fn run_daemon_event_loop<F, Fut>(
    daemon: DaemonRpcBackend,
    mut on_refresh: F,
    mut shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let mut backoff_ms = DAEMON_RECONNECT_INITIAL_MS;
    loop {
        if shutdown_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
            break;
        }
        match daemon.connect_client().await {
            Ok(mut client) => {
                backoff_ms = DAEMON_RECONNECT_INITIAL_MS;
                if client
                    .subscribe(&[
                        EventTopic::DeviceSnapshotUpdated,
                        EventTopic::DeviceConnectionChanged,
                    ])
                    .await
                    .is_ok()
                {
                    on_refresh().await;
                    loop {
                        let next_res = if let Some(rx) = shutdown_rx.as_mut() {
                            tokio::select! {
                                changed = rx.changed() => {
                                    if changed.is_err() || *rx.borrow() {
                                        return;
                                    }
                                    continue;
                                }
                                evt = client.next_event() => evt,
                            }
                        } else {
                            client.next_event().await
                        };
                        match next_res {
                            Ok(Some(evt))
                                if matches!(
                                    evt.topic,
                                    EventTopic::DeviceSnapshotUpdated
                                        | EventTopic::DeviceConnectionChanged
                                ) =>
                            {
                                on_refresh().await;
                            }
                            Ok(Some(_)) => {}
                            Ok(None) | Err(_) => break,
                        }
                    }
                    // 守护进程断开或重启时立刻刷新，促使已连接状态自动回退为 Fail-Closed 离线态。
                    on_refresh().await;
                }
            }
            Err(_) => {
                on_refresh().await;
            }
        }

        let wait = std::time::Duration::from_millis(backoff_ms);
        backoff_ms = backoff_ms.saturating_mul(2).min(DAEMON_RECONNECT_MAX_MS);
        if let Some(rx) = shutdown_rx.as_mut() {
            tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() || *rx.borrow() {
                        break;
                    }
                }
                () = tokio::time::sleep(wait) => {}
            }
        } else {
            tokio::time::sleep(wait).await;
        }
    }
}

/// 宿主后台连接管理循环（`mm3a-daemon` 优先订阅 + 进程内原生 USB HID/BLE 自动发现与 3 秒热插拔轮询）。
///
/// - 首次探测优先连接运行中的 `mm3a-daemon`；不可达时立刻执行一次无 BLE 阻塞的快速 USB HID 探测（< 1 s 内点亮真机），
///   若仍未连接再补做一次 BLE 扫描；
/// - 守护进程离线期间每 3 秒（跳过 OTA 活动期）轮询 USB HID 与周期性 BLE 热插拔，状态变化时由回调广播快照。
#[cfg(desktop)]
pub async fn run_host_connection_loop<F, Fut, G>(
    daemon: DaemonRpcBackend,
    is_ota_active: G,
    mut on_refresh: F,
    mut shutdown_rx: Option<tokio::sync::watch::Receiver<bool>>,
) where
    G: Fn() -> bool,
    F: FnMut(bool) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let poll_interval = std::time::Duration::from_millis(DIRECT_DISCOVERY_POLL_INTERVAL_MS);
    let mut first_offline_probe = true;
    let mut offline_tick: u64 = 0;

    loop {
        if shutdown_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
            break;
        }
        match daemon.connect_client().await {
            Ok(mut client) => {
                first_offline_probe = false;
                offline_tick = 0;
                if client
                    .subscribe(&[
                        EventTopic::DeviceSnapshotUpdated,
                        EventTopic::DeviceConnectionChanged,
                    ])
                    .await
                    .is_ok()
                {
                    if !is_ota_active() {
                        let _ = on_refresh(false).await;
                    }
                    loop {
                        let next_res = if let Some(rx) = shutdown_rx.as_mut() {
                            tokio::select! {
                                changed = rx.changed() => {
                                    if changed.is_err() || *rx.borrow() {
                                        return;
                                    }
                                    continue;
                                }
                                evt = client.next_event() => evt,
                            }
                        } else {
                            client.next_event().await
                        };
                        match next_res {
                            Ok(Some(evt))
                                if matches!(
                                    evt.topic,
                                    EventTopic::DeviceSnapshotUpdated
                                        | EventTopic::DeviceConnectionChanged
                                ) =>
                            {
                                if !is_ota_active() {
                                    let _ = on_refresh(false).await;
                                }
                            }
                            Ok(Some(_)) => {}
                            Ok(None) | Err(_) => break,
                        }
                    }
                    if !is_ota_active() {
                        let _ = on_refresh(false).await;
                    }
                }
            }
            Err(_) => {
                if !is_ota_active() {
                    if first_offline_probe {
                        first_offline_probe = false;
                        let connected = on_refresh(false).await;
                        if !connected && !is_ota_active() {
                            let _ = on_refresh(true).await;
                        }
                    } else {
                        offline_tick = offline_tick.wrapping_add(1);
                        let allow_ble_scan =
                            offline_tick.is_multiple_of(DIRECT_DISCOVERY_BLE_SCAN_EVERY_TICKS);
                        let _ = on_refresh(allow_ble_scan).await;
                    }
                }
            }
        }

        if let Some(rx) = shutdown_rx.as_mut() {
            tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() || *rx.borrow() {
                        break;
                    }
                }
                () = tokio::time::sleep(poll_interval) => {}
            }
        } else {
            tokio::time::sleep(poll_interval).await;
        }
    }
}

/// 最近一次存储启动/手动维护报告的状态容器（物理隔离 L4 密钥库，不持有任何凭据引用）。
#[derive(Debug)]
pub struct StorageMaintenanceState {
    last_report: Mutex<mm3a_storage::MaintenanceReport>,
}

impl StorageMaintenanceState {
    pub fn new(initial: mm3a_storage::MaintenanceReport) -> Self {
        Self {
            last_report: Mutex::new(initial),
        }
    }

    pub fn snapshot(&self) -> Result<mm3a_storage::MaintenanceReport, CommandError> {
        self.last_report
            .lock()
            .map(|guard| guard.clone())
            .map_err(|_| CommandError::internal("存储维护状态锁异常中断"))
    }

    pub fn update(&self, report: mm3a_storage::MaintenanceReport) -> Result<(), CommandError> {
        let mut guard = self
            .last_report
            .lock()
            .map_err(|_| CommandError::internal("存储维护状态锁异常中断"))?;
        *guard = report;
        Ok(())
    }
}
