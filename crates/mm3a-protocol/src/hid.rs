//! USB HID Report `0x4B` 64-byte frame encoder and strict 4-tuple response decoder.

use crate::constants::{
    HID_OP_READ, HID_OP_WRITE, HID_REPORT_ID, HID_REPORT_LEN, MASTER_VOL_MAX, PEQ_BAND_COUNT,
    STOCK_OFF_TIMER_DISABLED_BUG,
};
use crate::error::ProtocolError;
use crate::pregain::{
    encode_pre_gain_q88_strict, q88_to_db, sixtieth_db_to_db, validate_pre_gain_q88,
};
use crate::types::{
    DeviceSnapshot, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig, PeqBand,
    SleepConfig, sample_rate_from_sys52,
};

/// Unified USB HID `0x4B` command IDs (Errata E-16 conflict-free namespace).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HidCommand {
    /// v2: commit PEQ + `EQ_ACTIVE` to SPI NOR Flash (no-op in stock 1.2.5).
    EqSaveFlash = 0x01,
    /// v2: commit `PRE_GAIN` + EQ to SPI NOR Flash (no-op in stock 1.2.5).
    OffsetSaveFlash = 0x04,
    /// Stock: clears Bluetooth link keys AND powers off (`MODE = 12`, Errata E-11).
    BtClearPowerOff = 0x05,
    /// Stock + v2: 8-band parametric EQ R/W (`band = 0..=7`).
    PeqBand = 0x09,
    /// Stock: firmware version string (e.g. `"1.2.5"`).
    FirmwareVersion = 0x0C,
    /// Stock + v2: active EQ preset (`0..=5`, `0x3F`).
    EqActive = 0x0F,
    /// Stock (flash-wear bug!) + v2 (RAM-only): `PRE_GAIN` Q8.8 `<= 0.0 dB`.
    PreGain = 0x23,
    /// v2-full: hardware master volume (`0..=16`) + mute.
    MasterVol = 0x24,
    /// v2-full: WS2812B brightness + custom 24-bit RGB LED control.
    LedCtrl = 0x25,
    /// v2-full: atomic 24-byte status snapshot (`page=0`) / VU telemetry (`page=1`).
    StatusSnapshot = 0x26,
    /// Stock: dummy battery stub (always replies `0x0A`).
    BatteryStub = 0x27,
    /// Stock: simple LED on/off (ON forces white in stock 1.2.5).
    Led = 0x28,
    /// v2-full: boot default source, `usb_keepalive_en`, boot prompt-tone mute.
    BootConfig = 0x29,
    /// v2-full: custom no-signal auto-sleep timeout in seconds.
    SleepTimeout = 0x2A,
    /// Stock: 2-byte RAM-only prompt tone (polarity inverted vs GAIA F14, Errata E-12).
    PromptTone = 0x2B,
    /// Stock: hardcoded placeholder SN/SKU (`"SN1234567890"` / `"SKU001"`, Errata E-09).
    SkuSn = 0x2C,
    /// `mm3a-switch` / v2: direct 5-way input source switch (`0..=4`).
    InputSource = 0x2D,
    /// Stock (disabled readback bug E-08) / v2 (fixed): countdown power-off timer.
    OffTimer = 0x2E,
    /// Stock: immediate power off (`0x1EE1`).
    PowerOff = 0x2F,
    /// Stock (broken GET `LEN=0` & missing reinit) / v2 (fixed `LEN=1` + reinit + NVRAM).
    LrReverse = 0x30,
    /// v2-full: dynamic auto-sleep enable (`LEN=1`, compatible with Hub `Gu()`).
    AutoSleep = 0x39,
    /// v2.1 reserved: real-time stereo VU & sample-rate telemetry.
    VuTelemetry = 0x3B,
    /// v2.1 reserved: Bluetooth low-latency game mode & pairing control.
    BtControl = 0x3C,
    /// v2.2 reserved: L/R balance, mono downmix, night MB-DRC, 18-band PEQ.
    AcousticCalib = 0x3D,
}

impl HidCommand {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Decoded generic USB HID `0x4B` response header + payload slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidResponse {
    pub op: u8,
    pub cmd: u8,
    pub len: u8,
    pub raw: [u8; HID_REPORT_LEN],
}

impl HidResponse {
    /// Returns the payload bytes starting at offset `4`.
    ///
    /// Note: several stock `1.2.5` responses leave `len == 0` while placing payload
    /// data at `raw[4..]`; use `raw_payload()` for those stock quirk decoders.
    pub fn payload(&self) -> &[u8] {
        let end = (4 + usize::from(self.len)).min(HID_REPORT_LEN);
        &self.raw[4..end]
    }

    pub fn raw_payload(&self) -> &[u8] {
        &self.raw[4..]
    }
}

/// Encodes a 64-byte USB HID `0x4B` frame.
pub fn encode_hid_frame(
    op: u8,
    cmd: u8,
    payload: &[u8],
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if payload.len() > HID_REPORT_LEN - 4 {
        return Err(ProtocolError::HidPayloadTooLarge { len: payload.len() });
    }
    let mut buf = [0_u8; HID_REPORT_LEN];
    buf[0] = HID_REPORT_ID;
    buf[1] = op;
    buf[2] = cmd;
    #[allow(clippy::cast_possible_truncation)]
    {
        buf[3] = payload.len() as u8;
    }
    buf[4..4 + payload.len()].copy_from_slice(payload);
    Ok(buf)
}

/// Encodes a standard read request (`OP = 0x80`).
pub fn encode_hid_read(
    cmd: HidCommand,
    payload: &[u8],
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_frame(HID_OP_READ, cmd.as_u8(), payload)
}

/// Encodes a standard write request (`OP = 0x01`).
pub fn encode_hid_write(
    cmd: HidCommand,
    payload: &[u8],
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_frame(HID_OP_WRITE, cmd.as_u8(), payload)
}

/// Decodes and validates a 64-byte HID `0x4B` response using strict 4-tuple verification:
/// `(report_id == 0x4B, op == expected_op, cmd == expected_cmd, len == expected_len)`.
pub fn decode_hid_response_strict(
    buf: &[u8],
    expected_op: u8,
    expected_cmd: HidCommand,
    expected_len: u8,
) -> Result<HidResponse, ProtocolError> {
    if buf.len() != HID_REPORT_LEN {
        return Err(ProtocolError::InvalidHidReportLength {
            expected: HID_REPORT_LEN,
            actual: buf.len(),
        });
    }
    if buf[0] != HID_REPORT_ID {
        return Err(ProtocolError::InvalidHidReportId {
            expected: HID_REPORT_ID,
            actual: buf[0],
        });
    }
    let actual_op = buf[1];
    let actual_cmd = buf[2];
    let actual_len = buf[3];
    if actual_op != expected_op || actual_cmd != expected_cmd.as_u8() || actual_len != expected_len
    {
        return Err(ProtocolError::HidResponseMismatch {
            expected_op,
            actual_op,
            expected_cmd: expected_cmd.as_u8(),
            actual_cmd,
            expected_len,
            actual_len,
        });
    }
    let mut raw = [0_u8; HID_REPORT_LEN];
    raw.copy_from_slice(buf);
    Ok(HidResponse {
        op: actual_op,
        cmd: actual_cmd,
        len: actual_len,
        raw,
    })
}

/// Encodes `PRE_GAIN` (`0x23`) write frame, strictly rejecting positive dB values (Errata E-07).
pub fn encode_pre_gain_write(db: f32) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    let raw = encode_pre_gain_q88_strict(db)?;
    encode_hid_write(HidCommand::PreGain, &raw.to_le_bytes())
}

/// Decodes `PRE_GAIN` (`0x23`) read response (`LEN = 2`, signed Q8.8 LE `<= 0`).
pub fn decode_pre_gain_response(buf: &[u8]) -> Result<i16, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::PreGain, 2)?;
    let raw = i16::from_le_bytes([rsp.raw[4], rsp.raw[5]]);
    validate_pre_gain_q88(raw)
}

/// Encodes `PEQ_BAND` (`0x09`) read request for `band_index` (`0..=7`).
pub fn encode_peq_band_read(band_index: u8) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if usize::from(band_index) >= PEQ_BAND_COUNT {
        return Err(ProtocolError::InvalidParameter {
            field: "band_index",
            reason: format!("expected 0..={}, got {band_index}", PEQ_BAND_COUNT - 1),
        });
    }
    encode_hid_read(HidCommand::PeqBand, &[0x00, band_index])
}

/// Encodes `PEQ_BAND` (`0x09`) write frame (`LEN = 11`).
#[allow(clippy::cast_possible_truncation)]
pub fn encode_peq_band_write(band: &PeqBand) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if usize::from(band.index) >= PEQ_BAND_COUNT {
        return Err(ProtocolError::InvalidParameter {
            field: "band.index",
            reason: format!("expected 0..={}, got {}", PEQ_BAND_COUNT - 1, band.index),
        });
    }
    if !(20..=20_000).contains(&band.freq_hz) {
        return Err(ProtocolError::InvalidParameter {
            field: "band.freq_hz",
            reason: format!("expected 20..=20000 Hz, got {}", band.freq_hz),
        });
    }
    if !band.q.is_finite() || !(0.1..=10.0).contains(&band.q) {
        return Err(ProtocolError::InvalidParameter {
            field: "band.q",
            reason: format!("expected 0.1..=10.0, got {}", band.q),
        });
    }
    if !band.gain_db.is_finite() || !(-18.0..=12.0).contains(&band.gain_db) {
        return Err(ProtocolError::InvalidParameter {
            field: "band.gain_db",
            reason: format!("expected -18.0..=12.0 dB, got {}", band.gain_db),
        });
    }
    let freq = band.freq_hz.to_le_bytes();
    let q_q8 = (f64::from(band.q) * 256.0).round() as i16;
    let gain_q8 = (f64::from(band.gain_db) * 256.0).round() as i16;
    let q_bytes = q_q8.to_le_bytes();
    let gain_bytes = gain_q8.to_le_bytes();
    let payload = [
        0x00,
        band.index,
        0x00,
        0x00,
        freq[0],
        freq[1],
        q_bytes[0],
        q_bytes[1],
        gain_bytes[0],
        gain_bytes[1],
        band.filter_type.as_u8(),
    ];
    encode_hid_write(HidCommand::PeqBand, &payload)
}

/// Decodes `PEQ_BAND` (`0x09`) read response (`LEN = 11`).
pub fn decode_peq_band_response(buf: &[u8]) -> Result<PeqBand, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::PeqBand, 11)?;
    let p = rsp.payload();
    let index = p[1];
    if usize::from(index) >= PEQ_BAND_COUNT {
        return Err(ProtocolError::InvalidParameter {
            field: "band.index",
            reason: format!("firmware returned out-of-range band index {index}"),
        });
    }
    let freq_hz = u16::from_le_bytes([p[4], p[5]]);
    let q_raw = i16::from_le_bytes([p[6], p[7]]);
    let gain_raw = i16::from_le_bytes([p[8], p[9]]);
    let filter_type = FilterType::try_from(p[10])?;
    Ok(PeqBand {
        index,
        freq_hz,
        q: q88_to_db(q_raw),
        gain_db: q88_to_db(gain_raw),
        filter_type,
    })
}

/// Decodes `FIRMWARE_VERSION` (`0x0C`) read response (stock sets `LEN = 0` and writes ASCII at `raw[4..]`).
pub fn decode_firmware_version_response(buf: &[u8]) -> Result<String, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::FirmwareVersion, 0)?;
    let bytes = rsp.raw_payload();
    let nul_pos = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    Ok(String::from_utf8_lossy(&bytes[..nul_pos]).trim().to_owned())
}

/// Encodes `EQ_ACTIVE` (`0x0F`) write frame.
pub fn encode_eq_active_write(preset: EqPreset) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::EqActive, &[preset.as_u8()])
}

/// Decodes `EQ_ACTIVE` (`0x0F`) read response (stock leaves `LEN = 0`, payload at `raw[4]`).
pub fn decode_eq_active_response(buf: &[u8]) -> Result<EqPreset, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::EqActive, 0)?;
    EqPreset::try_from(rsp.raw[4])
}

/// Encodes `MASTER_VOL` (`0x24`, v2-full) write frame.
pub fn encode_master_vol_write(
    volume: u8,
    mute: Option<bool>,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if volume > MASTER_VOL_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "volume",
            reason: format!("expected 0..={MASTER_VOL_MAX}, got {volume}"),
        });
    }
    match mute {
        Some(m) => encode_hid_write(HidCommand::MasterVol, &[volume, u8::from(m)]),
        None => encode_hid_write(HidCommand::MasterVol, &[volume, 0xFF]),
    }
}

/// Decodes `MASTER_VOL` (`0x24`, v2-full) read response (`LEN = 3`: `[vol, mute, max]`).
pub fn decode_master_vol_response(buf: &[u8]) -> Result<(u8, bool, u8), ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::MasterVol, 3)?;
    let p = rsp.payload();
    Ok((p[0], p[1] != 0, p[2]))
}

/// Encodes `LED_CTRL` (`0x25`, v2-full) write frame (`LEN = 6`).
pub fn encode_led_ctrl_write(cfg: &LedConfig) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::LedCtrl,
        &[
            u8::from(cfg.custom_rgb_enabled),
            cfg.brightness,
            cfg.r,
            cfg.g,
            cfg.b,
            u8::from(cfg.persist),
        ],
    )
}

/// Decodes `LED_CTRL` (`0x25`, v2-full) read response (`LEN = 5`).
pub fn decode_led_ctrl_response(buf: &[u8]) -> Result<LedConfig, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::LedCtrl, 5)?;
    let p = rsp.payload();
    Ok(LedConfig {
        custom_rgb_enabled: p[0] != 0,
        brightness: p[1],
        r: p[2],
        g: p[3],
        b: p[4],
        persist: true,
    })
}

/// Encodes `INPUT_SOURCE` (`0x2D`, v2) write frame.
pub fn encode_input_source_write(
    source: InputSource,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::InputSource, &[source.as_u8()])
}

/// Decodes `INPUT_SOURCE` (`0x2D`, v2 / `mm3a-switch`) read response (`LEN = 0`, payload at `raw[4]`).
pub fn decode_input_source_response(buf: &[u8]) -> Result<InputSource, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::InputSource, 0)?;
    InputSource::try_from(rsp.raw[4])
}

/// Encodes `LR_REVERSE` (`0x30`) write frame.
pub fn encode_lr_reverse_write(reversed: bool) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::LrReverse, &[u8::from(reversed)])
}

/// Decodes `LR_REVERSE` (`0x30`) read response under Hub `Gu()` contract (`LEN == 1`, value `0|1`).
///
/// Stock `1.2.5` returns `LEN == 0` here, which strictly fails this check and signals that
/// USB HID `0x30` is broken on stock firmware (use BLE GAIA F30 or upgrade to v2).
pub fn decode_lr_reverse_v2_response(buf: &[u8]) -> Result<bool, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::LrReverse, 1)?;
    let val = rsp.payload()[0];
    if val > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "LrReverse",
            value: val,
        });
    }
    Ok(val == 1)
}

/// Encodes `AUTO_SLEEP` (`0x39`, v2-full) write frame.
pub fn encode_auto_sleep_write(enabled: bool) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::AutoSleep, &[u8::from(enabled)])
}

/// Decodes `AUTO_SLEEP` (`0x39`, v2-full) read response (`LEN == 1`, Hub `Gu(e,t,57)` contract).
pub fn decode_auto_sleep_response(buf: &[u8]) -> Result<bool, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::AutoSleep, 1)?;
    let val = rsp.payload()[0];
    if val > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "AutoSleep",
            value: val,
        });
    }
    Ok(val == 1)
}

/// Encodes `SLEEP_TIMEOUT` (`0x2A`, v2-full) write frame (`0` = stock 1,139 s, or `60..=65534`).
pub fn encode_sleep_timeout_write(timeout_sec: u16) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if timeout_sec != 0 && !(60..=65_534).contains(&timeout_sec) {
        return Err(ProtocolError::InvalidParameter {
            field: "timeout_sec",
            reason: format!("expected 0 (stock 1139s) or 60..=65534, got {timeout_sec}"),
        });
    }
    encode_hid_write(HidCommand::SleepTimeout, &timeout_sec.to_le_bytes())
}

/// Decodes `SLEEP_TIMEOUT` (`0x2A`, v2-full) read response (`LEN = 3`: `[en, lo, hi]`).
pub fn decode_sleep_timeout_response(buf: &[u8]) -> Result<(bool, u16), ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::SleepTimeout, 3)?;
    let p = rsp.payload();
    Ok((p[0] != 0, u16::from_le_bytes([p[1], p[2]])))
}

/// Encodes `OFF_TIMER` (`0x2E`) write frame (`enabled = false` or `minutes in 1..=254`).
pub fn encode_off_timer_write(
    enabled: bool,
    minutes: u8,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if enabled && !(1..=254).contains(&minutes) {
        return Err(ProtocolError::InvalidParameter {
            field: "minutes",
            reason: format!("expected 1..=254 when enabled, got {minutes}"),
        });
    }
    encode_hid_write(HidCommand::OffTimer, &[u8::from(enabled), minutes])
}

/// Decodes `OFF_TIMER` (`0x2E`) read response, normalizing stock `1.2.5`'s `(1, 0x44)` bug (Errata E-08).
pub fn decode_off_timer_response(
    buf: &[u8],
    track: FirmwareTrack,
) -> Result<(bool, u8), ProtocolError> {
    match track {
        FirmwareTrack::V2Full => {
            let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::OffTimer, 2)?;
            let p = rsp.payload();
            Ok((p[0] != 0, p[1]))
        }
        FirmwareTrack::Stock125 | FirmwareTrack::V2Lite => {
            let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::OffTimer, 0)?;
            let raw_en = rsp.raw[4];
            let raw_mins = rsp.raw[5];
            // Errata E-08: stock divides 0xFFFFFFFF by 60 -> 0x04444444 -> (1, 0x44).
            if (raw_en, raw_mins) == STOCK_OFF_TIMER_DISABLED_BUG {
                return Ok((false, 0));
            }
            Ok((raw_en != 0, raw_mins))
        }
    }
}

/// Encodes stock `1.2.5` 2-byte RAM-only `PROMPT_TONE` (`0x2B`) write frame.
///
/// Errata E-12: `SYS+0x60` polarity is inverted (`1 = muted`, `0 = enabled`), unlike BLE GAIA F14.
pub fn encode_prompt_tone_write_stock_hid(
    muted: bool,
    volume: u8,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if volume > 100 {
        return Err(ProtocolError::InvalidParameter {
            field: "volume",
            reason: format!("expected 0..=100, got {volume}"),
        });
    }
    encode_hid_write(HidCommand::PromptTone, &[u8::from(muted), volume])
}

/// Decodes `HID 0x26` (`STATUS_SNAPSHOT`, `LEN = 24`) atomic snapshot into `DeviceSnapshot`.
pub fn decode_status_snapshot_response(
    buf: &[u8],
    firmware_version: impl Into<String>,
) -> Result<DeviceSnapshot, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::StatusSnapshot, 24)?;
    let p = rsp.payload();
    let v2_magic = p[0];
    if v2_magic != 0x20 {
        return Err(ProtocolError::InvalidParameter {
            field: "v2_magic_ver",
            reason: format!("expected 0x20, got 0x{v2_magic:02X}"),
        });
    }
    let track = match p[1] {
        1 => FirmwareTrack::V2Lite,
        2 | 3 => FirmwareTrack::V2Full,
        other => {
            return Err(ProtocolError::InvalidEnumValue {
                kind: "v2_profile_id",
                value: other,
            });
        }
    };
    let source = InputSource::try_from(p[2])?;
    let internal_mode = p[3];
    let master_volume = p[4];
    let muted = p[5] != 0;
    let eq_preset = EqPreset::try_from(p[6])?;
    let pre_gain_60th = i16::from_be_bytes([p[7], p[8]]);
    let lr_reverse = p[9] != 0;
    let v2_flags = p[10];
    let sleep_timeout_sec = u16::from_le_bytes([p[11], p[12]]);
    let led_brightness = p[13];
    let custom_r = p[14];
    let custom_g = p[15];
    let custom_b = p[16];
    let sample_rate_hz = sample_rate_from_sys52(p[17]);
    let ldac_hires = p[18] != 0;
    let prompt_tone_muted = p[19] != 0;
    let boot_default_source = if p[20] == 0xFF {
        None
    } else {
        Some(InputSource::try_from(p[20])?)
    };
    let awake = p[22] != 0;
    let active_boot_slot = Some(p[23]);

    Ok(DeviceSnapshot {
        track,
        firmware_version: firmware_version.into(),
        source,
        internal_mode,
        master_volume,
        muted,
        eq_preset,
        pre_gain_db: sixtieth_db_to_db(pre_gain_60th),
        lr_reverse,
        led: LedConfig {
            custom_rgb_enabled: (v2_flags & 0x04) != 0,
            brightness: led_brightness,
            r: custom_r,
            g: custom_g,
            b: custom_b,
            persist: true,
        },
        sleep: SleepConfig {
            auto_sleep_enabled: (v2_flags & 0x02) != 0,
            timeout_sec: sleep_timeout_sec,
            off_timer_enabled: false,
            off_timer_minutes: 0,
        },
        sample_rate_hz,
        ldac_hires,
        prompt_tone_muted,
        boot_default_source,
        usb_keepalive_enabled: (v2_flags & 0x20) != 0,
        awake,
        active_boot_slot,
        vu: None,
    })
}
