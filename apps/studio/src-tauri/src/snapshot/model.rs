//! 强类型 IPC 状态快照 DTO 与纯内存映射函数（零 I/O，直接复用 `mm3a-protocol` / `mm3a-core` / `mm3a-fot` 真相源）。

use std::sync::Arc;

use mm3a_core::{
    AmbientEffectIntensity, AmbientVisualEffect, AppUpdatePreferences, AppearanceMode,
    CustomThemeDefinition, GlassIntensity, GlassSurfaceMode, NotificationPreferences, StudioLocale,
    StudioPreferences, StudioTheme,
};
use mm3a_fot::{FOT_BLOCKS, FOT_SIZE, ROM_PRODUCT_ID};
#[cfg(test)]
use mm3a_protocol::constants::MASTER_VOL_MAX_FINE;
use mm3a_protocol::constants::{
    HID_REPORT_ID, HID_REPORT_LEN, MASTER_VOL_MAX, OTA_MIN_POST_COMMIT_HOLD_MS, PEQ_BAND_COUNT,
    PEQ_BAND_COUNT_MAX, USB_PID, USB_VID,
};
use mm3a_protocol::{
    BootConfig, DeviceCapabilities, DeviceSnapshot, EqPreset, FilterType, FirmwareTrack,
    InputSource, LedConfig, LedMode, PeqBand, SleepConfig, StereoVuTelemetry, V2_FLAG_AUTO_SLEEP,
    V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LED_VU_RHYTHM,
    V2_FLAG_LR_REVERSE, V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE, master_volume_step_to_db,
};
use serde::{Deserialize, Serialize};

pub use crate::dto::PlatformCapabilities;

#[cfg(test)]
const DEFAULT_MASTER_VOLUME_LEGACY: u8 = 12;
#[cfg(test)]
const DEFAULT_MASTER_VOLUME_FINE: u8 = 75;
const DEFAULT_LED_BRIGHTNESS: u8 = 168;
const DEFAULT_LED_RGB: [u8; 3] = [248, 250, 252];
const DEFAULT_SLEEP_TIMEOUT_SEC: u16 = 1_200;
const DEFAULT_PEQ_FREQS_HZ: [u16; PEQ_BAND_COUNT] =
    [62, 125, 250, 500, 1_000, 2_500, 6_000, 12_000];
const AUDIO_BIT_DEPTH_24: u8 = 24;
pub(crate) const SAMPLE_RATE_48K_HZ: u32 = 48_000;
const SAMPLE_RATE_96K_HZ: u32 = 96_000;
const BT_CODEC_IDLE_SEID: u8 = 0;
const BT_CODEC_SBC_SEID: u8 = 1;
const BT_CODEC_AAC_SEID: u8 = 2;
const BT_CODEC_LDAC_SEID: u8 = 5;

/// 判断 OTA 状态阶段是否处于禁止中断/退出的高危活动期（握手、传输或 ≥5 秒保连期）。
pub fn is_ota_phase_active(phase: &str) -> bool {
    matches!(phase, "handshaking" | "streaming" | "post_commit_hold")
}

/// 快照异步变更广播回调（生产路径由 Tauri `AppHandle::emit("studio://snapshot-updated", ...)` 注入）。
pub type SnapshotNotifier = Arc<dyn Fn(&StudioSnapshotDto) + Send + Sync>;

/// 面向前端的只读 OTA 刷机进度投影。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VisualPreferencesDto {
    pub theme: StudioTheme,
    #[serde(default)]
    pub appearance_mode: AppearanceMode,
    #[serde(default)]
    pub locale: StudioLocale,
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
    #[serde(default)]
    pub app_update: AppUpdatePreferences,
    #[serde(default)]
    pub preferences_revision: u64,
}

impl VisualPreferencesDto {
    pub fn from_studio_preferences(prefs: &StudioPreferences) -> Self {
        Self {
            theme: prefs.theme,
            appearance_mode: prefs.appearance_mode,
            locale: prefs.locale,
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
            app_update: prefs.app_update.clone(),
            preferences_revision: 0,
        }
    }

    pub fn to_studio_preferences(&self) -> StudioPreferences {
        StudioPreferences {
            theme: self.theme,
            appearance_mode: self.appearance_mode,
            locale: self.locale,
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
            app_update: self.app_update.clone(),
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
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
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

/// 将旧版 `0..=16` 硬件主音量档位映射为 `-45.0..=0.0 dB`（委托 `mm3a_protocol` SSOT）。
pub fn volume_step_to_db(volume: u8) -> f32 {
    volume_step_to_db_for_max(volume, MASTER_VOL_MAX)
}

/// 按真实硬件主音量上限映射有限显示衰减值（dB，SSOT：`100` 档 `-50.0..=0.0 dB`，`16` 档 `-45.0..=0.0 dB`）。
pub fn volume_step_to_db_for_max(volume: u8, max_vol: u8) -> f32 {
    master_volume_step_to_db(volume, max_vol)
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

/// 将硬件回读或写入后的 PEQ 频段数组规范化为 UI 展示投影：
/// 按索引升序排列并裁掉索引 `>= 8` 的连续尾部 `FilterType::Off` 占位段（保留 `max(8, last_non_off_index + 1)`），
/// 使 8 段调音在 18 段硬件上干净保持 8 段，而启用了 9..=18 段时完整保留至对应段数。
pub fn normalize_display_peq_bands(mut bands: Vec<PeqBand>) -> Vec<PeqBand> {
    bands.sort_by_key(|b| b.index);
    if bands.len() > PEQ_BAND_COUNT_MAX {
        bands.truncate(PEQ_BAND_COUNT_MAX);
    }
    while bands.len() > PEQ_BAND_COUNT
        && bands
            .last()
            .is_some_and(|band| band.filter_type == FilterType::Off)
    {
        bands.pop();
    }
    bands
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
            volume_db: crate::snapshot::volume_step_to_db(0),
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
            InputSource::Bluetooth => {
                let live_codec = self.vu.and_then(|v| v.bt_codec);
                let live_rate = self.vu.and_then(|v| v.sample_rate_hz).filter(|&r| r > 0);
                // 优先采信硬件实时协商的 A2DP SEID（SBC=1 / AAC=2 / LDAC=5）与真实采样率；
                // 在 macOS 等仅协商 AAC/SBC 的宿主上，即使音箱静态开启 ldac_enabled=true，
                // 也绝不虚标 96 kHz 或 Sony LDAC。
                let (codec_label, fallback_rate_hz) = match live_codec {
                    Some(BT_CODEC_SBC_SEID) => ("SBC".to_owned(), SAMPLE_RATE_48K_HZ),
                    Some(BT_CODEC_AAC_SEID) => ("AAC 256 kbps".to_owned(), SAMPLE_RATE_48K_HZ),
                    Some(BT_CODEC_LDAC_SEID) => {
                        ("Sony LDAC 990 kbps".to_owned(), SAMPLE_RATE_96K_HZ)
                    }
                    Some(BT_CODEC_IDLE_SEID) => {
                        let label = if self.ldac_enabled {
                            "Sony LDAC (Standby)".to_owned()
                        } else {
                            "AAC (Standby)".to_owned()
                        };
                        (label, SAMPLE_RATE_48K_HZ)
                    }
                    Some(other) => (format!("A2DP SEID#{other}"), SAMPLE_RATE_48K_HZ),
                    None => {
                        if live_rate.is_some_and(|r| r < SAMPLE_RATE_96K_HZ) {
                            ("AAC / SBC".to_owned(), SAMPLE_RATE_48K_HZ)
                        } else if self.ldac_enabled {
                            ("Sony LDAC 990 kbps".to_owned(), SAMPLE_RATE_96K_HZ)
                        } else {
                            ("AAC 256 kbps".to_owned(), SAMPLE_RATE_48K_HZ)
                        }
                    }
                };
                let sample_rate_hz = match live_codec {
                    Some(BT_CODEC_SBC_SEID | BT_CODEC_AAC_SEID) => {
                        live_rate.map_or(SAMPLE_RATE_48K_HZ, |r| r.min(SAMPLE_RATE_48K_HZ))
                    }
                    _ => live_rate.unwrap_or(fallback_rate_hz),
                };
                AudioStreamInfoDto {
                    transport: "BT".to_owned(),
                    bit_depth: AUDIO_BIT_DEPTH_24,
                    sample_rate_hz,
                    codec_label,
                    link_label: "BLE GATT".to_owned(),
                }
            }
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
        if (self.boot_config.v2_flags & V2_FLAG_USB_KEEPALIVE) != 0 {
            flags |= V2_FLAG_USB_KEEPALIVE;
        }
        self.boot_config.v2_flags = flags;
        self.boot_config.prompt_tone_muted = self.prompt_tone_muted;
    }

    /// 将硬件回读的真实 PEQ 频段归一化并投影到快照 DTO（裁掉 18 段尾部的 `Off` 占位段）。
    pub fn apply_hardware_peq_bands(&mut self, bands: Vec<PeqBand>) {
        if !bands.is_empty() {
            self.peq_bands = normalize_display_peq_bands(bands);
        }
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
        let live_vu = vu.or(hw.vu);
        let mut caps = DeviceCapabilities::for_track(hw.track);
        if let Some(max_bands) = hw
            .max_peq_bands
            .or_else(|| live_vu.and_then(|t| t.max_peq_bands))
            .filter(|&b| b > 0)
        {
            caps.max_peq_bands = max_bands;
        }
        let resolved_max = if hw.master_volume_max > 0 {
            hw.master_volume_max
        } else if let Some(vu_max) = live_vu.and_then(|t| t.reported_master_vol_max()) {
            vu_max
        } else {
            caps.master_vol_max
        };
        let effective_max = if resolved_max == 0 {
            MASTER_VOL_MAX
        } else {
            resolved_max
        };
        caps.master_vol_max = effective_max;
        self.firmware_track = hw.track;
        self.capabilities = caps;
        if hw.firmware_version.trim().is_empty() {
            firmware_version_for_track(hw.track).clone_into(&mut self.firmware_version);
        } else {
            self.firmware_version.clone_from(&hw.firmware_version);
        }
        self.input_source = hw.source;
        self.master_volume_max = effective_max;
        self.master_volume = hw.master_volume.min(self.master_volume_max);
        self.volume_db = volume_step_to_db_for_max(self.master_volume, self.master_volume_max);
        self.muted = hw.muted;
        self.eq_preset = hw.eq_preset;
        self.pre_gain_db = hw.pre_gain_db;
        self.lr_reverse = hw.lr_reverse;
        self.led = hw.led;
        self.sleep = hw.sleep;
        self.ldac_enabled = hw.ldac_hires;
        self.prompt_tone_muted = hw.prompt_tone_muted;
        self.boot_config.boot_default_source = hw.boot_default_source;
        if hw.usb_keepalive_enabled {
            self.boot_config.v2_flags |= V2_FLAG_USB_KEEPALIVE;
        } else {
            self.boot_config.v2_flags &= !V2_FLAG_USB_KEEPALIVE;
        }
        self.sync_boot_flags();
        if let Some(telemetry) = live_vu {
            if let Some(game_mode) = telemetry.bt_game_mode {
                self.bt_game_mode = game_mode;
            }
            self.vu = Some(telemetry);
        }
        self.refresh_stream();
        if let Some(rate) = hw
            .sample_rate_hz
            .or_else(|| self.vu.and_then(|v| v.sample_rate_hz))
            .filter(|&r| r > 0)
        {
            let clamped_rate = if self.input_source == InputSource::Bluetooth
                && matches!(
                    self.vu.and_then(|v| v.bt_codec),
                    Some(BT_CODEC_SBC_SEID | BT_CODEC_AAC_SEID)
                ) {
                rate.min(SAMPLE_RATE_48K_HZ)
            } else {
                rate
            };
            self.stream.sample_rate_hz = clamped_rate;
            if self.input_source == InputSource::Bluetooth
                && self.vu.and_then(|v| v.bt_codec).is_none()
                && clamped_rate < SAMPLE_RATE_96K_HZ
                && self.stream.codec_label == "Sony LDAC 990 kbps"
            {
                "AAC / SBC".clone_into(&mut self.stream.codec_label);
            }
        }
    }

    #[cfg(test)]
    pub fn for_track(track: FirmwareTrack, platform: PlatformCapabilities) -> Self {
        let mut capabilities = DeviceCapabilities::for_track(track);
        let (default_vol, max_vol) = match track {
            FirmwareTrack::Stock125 => (DEFAULT_MASTER_VOLUME_LEGACY, MASTER_VOL_MAX),
            FirmwareTrack::V2Lite | FirmwareTrack::V2Full | FirmwareTrack::V2Debug => {
                capabilities.master_vol_max = MASTER_VOL_MAX_FINE;
                (DEFAULT_MASTER_VOLUME_FINE, MASTER_VOL_MAX_FINE)
            }
        };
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
            capabilities,
            platform,
            input_source: InputSource::Usb,
            master_volume: default_vol,
            master_volume_max: max_vol,
            volume_db: volume_step_to_db_for_max(default_vol, max_vol),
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
                v2_flags: V2_FLAG_USB_KEEPALIVE,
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
        // 契约样本必须独立于当前 crate 是否为 `-rc.N` 预览版，显式固定稳定通道默认值。
        snap.preferences.app_update = AppUpdatePreferences {
            auto_check_on_startup: true,
            include_prereleases: false,
            skipped_version: None,
        };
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

/// 进程内 OTA 原子预占守卫（RAII）：
/// - 创建时已将 `ota_in_progress` 原子置为 `true`；
/// - 提前返回、取消或异常退出时释放标志，若 `snap.ota.phase` 仍为活动态则回滚至进入前快照。
pub struct StudioOtaGuard {
    pub(crate) flag: Arc<std::sync::atomic::AtomicBool>,
    pub(crate) inner: Arc<std::sync::Mutex<StudioSnapshotDto>>,
    pub(crate) previous_ota: OtaStatusDto,
    pub(crate) notifier: Option<SnapshotNotifier>,
    pub(crate) rollback_on_drop: bool,
}

impl StudioOtaGuard {
    pub(crate) fn set_notifier(&mut self, notifier: Option<SnapshotNotifier>) {
        self.notifier = notifier;
    }

    pub(crate) fn mark_handshaking(&self) {
        let updated = {
            let Ok(mut guard) = self.inner.lock() else {
                return;
            };
            guard.ota = OtaStatusDto {
                phase: "handshaking".to_owned(),
                blocks_sent: 0,
                total_blocks: FOT_BLOCKS,
                min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                hold_remaining_ms: 0,
                last_error: None,
            };
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        if let Some(cb) = &self.notifier {
            cb(&updated);
        }
    }

    pub(crate) fn disarm(&mut self) {
        self.rollback_on_drop = false;
    }
}

impl Drop for StudioOtaGuard {
    fn drop(&mut self) {
        let mut rolled_back = None;
        if self.rollback_on_drop
            && let Ok(mut guard) = self.inner.lock()
            && is_ota_phase_active(&guard.ota.phase)
        {
            guard.ota = self.previous_ota.clone();
            guard.revision = guard.revision.saturating_add(1);
            rolled_back = Some(guard.clone());
        }
        self.flag.store(false, std::sync::atomic::Ordering::Release);
        if let (Some(updated), Some(cb)) = (rolled_back, &self.notifier) {
            cb(&updated);
        }
    }
}
