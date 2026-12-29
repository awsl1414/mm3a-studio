use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputSource {
    Bt,
    Usb,
    Aux,
    Optical,
    Coax,
}

impl InputSource {
    pub fn led_color_hex(self) -> &'static str {
        match self {
            Self::Bt => "#3b82f6",
            Self::Usb => "#f8fafc",
            Self::Aux => "#22c55e",
            Self::Optical => "#ef4444",
            Self::Coax => "#eab308",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EqPresetId {
    MonitorFlat,
    VocalStudio,
    DeskBoundary,
    CinemaWide,
    CustomPeq,
}

impl EqPresetId {
    pub fn gains(self) -> Option<[f32; 8]> {
        match self {
            Self::MonitorFlat => Some([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            Self::VocalStudio => Some([-1.0, 0.0, 0.8, 1.8, 2.2, 1.2, -0.8, 0.5]),
            Self::DeskBoundary => Some([1.5, -2.8, -3.4, -1.2, 0.4, 0.6, 0.8, 1.0]),
            Self::CinemaWide => Some([3.2, 2.0, -0.6, -0.4, 0.6, 1.4, 2.2, 2.8]),
            Self::CustomPeq => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirmwareTrack {
    #[serde(rename = "stock_1_2_5")]
    Stock125,
    #[serde(rename = "custom_v2_full")]
    CustomV2Full,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeqBand {
    pub index: usize,
    pub freq_hz: u32,
    pub gain_db: f32,
    pub q: f32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedConfig {
    pub enabled: bool,
    pub blackout: bool,
    pub brightness: u8,
    pub color_hex: String,
    pub follow_input_color: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoSleepConfig {
    pub enabled: bool,
    pub timeout_minutes: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStreamInfo {
    pub transport: String,
    pub bit_depth: u8,
    pub sample_rate_khz: u16,
    pub codec_label: String,
    pub usb_vid_pid: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareInfo {
    pub track: FirmwareTrack,
    pub version: String,
    pub display_label: String,
    pub flash_protection_enabled: bool,
    pub custom_unlock_level: String,
    pub bt_chip: String,
    pub amp_chip: String,
}

impl FirmwareInfo {
    pub fn for_track(track: FirmwareTrack) -> Self {
        match track {
            FirmwareTrack::Stock125 => Self {
                track,
                version: "1.2.5".to_string(),
                display_label: "原厂 1.2.5 · Flash 保护开启".to_string(),
                flash_protection_enabled: true,
                custom_unlock_level: "stock".to_string(),
                bt_chip: "Bluetrum AB5632B".to_string(),
                amp_chip: "Dual ACM8625S (0x58 / 0x5C)".to_string(),
            },
            FirmwareTrack::CustomV2Full => Self {
                track,
                version: "2.0.0-full".to_string(),
                display_label: "自制固件 v2-full · 全功能解锁".to_string(),
                flash_protection_enabled: false,
                custom_unlock_level: "v2-full".to_string(),
                bt_chip: "Bluetrum AB5632B".to_string(),
                amp_chip: "Dual ACM8625S (0x58 / 0x5C)".to_string(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioSnapshot {
    pub connected: bool,
    pub transport_mode: String,
    pub device_name: String,
    pub firmware: FirmwareInfo,
    pub input_source: InputSource,
    pub master_volume: u8,
    pub volume_db: f32,
    pub muted: bool,
    pub lr_balance_db: f32,
    pub mono_downmix: bool,
    pub lr_reverse: bool,
    pub bt_game_mode: bool,
    pub eq_preset: EqPresetId,
    pub peq_bands: Vec<PeqBand>,
    pub led: LedConfig,
    pub auto_sleep: AutoSleepConfig,
    pub prompt_tone_muted: bool,
    pub boot_default_input: InputSource,
    pub ldac_enabled: bool,
    pub multipoint_enabled: bool,
    pub stream: AudioStreamInfo,
}

impl StudioSnapshot {
    pub fn refresh_stream(&mut self) {
        self.stream = match self.input_source {
            InputSource::Usb => AudioStreamInfo {
                transport: "USB".to_string(),
                bit_depth: 24,
                sample_rate_khz: 96,
                codec_label: "UAC 2.0 PCM".to_string(),
                usb_vid_pid: "3353:3713".to_string(),
            },
            InputSource::Bt => AudioStreamInfo {
                transport: "BT".to_string(),
                bit_depth: 24,
                sample_rate_khz: 96,
                codec_label: if self.ldac_enabled {
                    "LDAC 990 kbps".to_string()
                } else {
                    "AAC 256 kbps".to_string()
                },
                usb_vid_pid: "BLE GATT".to_string(),
            },
            InputSource::Aux => AudioStreamInfo {
                transport: "AUX".to_string(),
                bit_depth: 24,
                sample_rate_khz: 48,
                codec_label: "ADC Line-In".to_string(),
                usb_vid_pid: "Analog TRS".to_string(),
            },
            InputSource::Optical => AudioStreamInfo {
                transport: "OPT".to_string(),
                bit_depth: 24,
                sample_rate_khz: 192,
                codec_label: "S/PDIF TOSLINK".to_string(),
                usb_vid_pid: "Optical RX".to_string(),
            },
            InputSource::Coax => AudioStreamInfo {
                transport: "COAX".to_string(),
                bit_depth: 24,
                sample_rate_khz: 192,
                codec_label: "S/PDIF Coaxial".to_string(),
                usb_vid_pid: "Coax RX".to_string(),
            },
        };

        if self.led.follow_input_color {
            self.led.color_hex = self.input_source.led_color_hex().to_string();
        }
    }
}

impl Default for StudioSnapshot {
    fn default() -> Self {
        let mut snapshot = Self {
            connected: true,
            transport_mode: "usb_hid".to_string(),
            device_name: "MOONDROP MM3A".to_string(),
            firmware: FirmwareInfo::for_track(FirmwareTrack::CustomV2Full),
            input_source: InputSource::Usb,
            master_volume: 72,
            volume_db: volume_to_db(72),
            muted: false,
            lr_balance_db: 0.0,
            mono_downmix: false,
            lr_reverse: false,
            bt_game_mode: false,
            eq_preset: EqPresetId::DeskBoundary,
            peq_bands: vec![
                PeqBand {
                    index: 0,
                    freq_hz: 62,
                    gain_db: 1.2,
                    q: 1.1,
                    enabled: true,
                },
                PeqBand {
                    index: 1,
                    freq_hz: 125,
                    gain_db: -1.8,
                    q: 2.2,
                    enabled: true,
                },
                PeqBand {
                    index: 2,
                    freq_hz: 250,
                    gain_db: -2.2,
                    q: 1.8,
                    enabled: true,
                },
                PeqBand {
                    index: 3,
                    freq_hz: 500,
                    gain_db: 0.5,
                    q: 1.4,
                    enabled: true,
                },
                PeqBand {
                    index: 4,
                    freq_hz: 1000,
                    gain_db: 1.1,
                    q: 1.2,
                    enabled: true,
                },
                PeqBand {
                    index: 5,
                    freq_hz: 2500,
                    gain_db: 0.8,
                    q: 1.5,
                    enabled: true,
                },
                PeqBand {
                    index: 6,
                    freq_hz: 6000,
                    gain_db: -0.4,
                    q: 1.9,
                    enabled: true,
                },
                PeqBand {
                    index: 7,
                    freq_hz: 12000,
                    gain_db: 1.6,
                    q: 0.9,
                    enabled: true,
                },
            ],
            led: LedConfig {
                enabled: true,
                blackout: false,
                brightness: 168,
                color_hex: InputSource::Usb.led_color_hex().to_string(),
                follow_input_color: true,
            },
            auto_sleep: AutoSleepConfig {
                enabled: true,
                timeout_minutes: 20,
            },
            prompt_tone_muted: true,
            boot_default_input: InputSource::Usb,
            ldac_enabled: true,
            multipoint_enabled: true,
            stream: AudioStreamInfo {
                transport: "USB".to_string(),
                bit_depth: 24,
                sample_rate_khz: 96,
                codec_label: "UAC 2.0 PCM".to_string(),
                usb_vid_pid: "3353:3713".to_string(),
            },
        };
        snapshot.refresh_stream();
        snapshot
    }
}

pub fn volume_to_db(volume: u8) -> f32 {
    if volume == 0 {
        return -60.0;
    }
    let clamped = f32::from(volume.min(100));
    (((clamped - 100.0) / 100.0) * 60.0 * 10.0).round() / 10.0
}

pub struct StudioState(pub Mutex<StudioSnapshot>);

impl Default for StudioState {
    fn default() -> Self {
        Self(Mutex::new(StudioSnapshot::default()))
    }
}
