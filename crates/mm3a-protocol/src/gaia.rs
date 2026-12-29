//! BLE GAIA (`00001100-...`) and Classic RFCOMM PDU encoder/decoder
//! covering F0, F5, F14, F16, F23, F24, F30, and F31 (strictly enforcing `<= 20 B` BLE RX cap).

use crate::constants::{BLE_GAIA_MAX_RX_LEN, GAIA_VENDOR_ID, MASTER_VOL_MAX, PEQ_BAND_COUNT};
use crate::error::ProtocolError;
use crate::types::{EqPreset, InputSource, LedConfig, PeqBand};

/// GAIA feature command-byte base (even = request, odd = response).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GaiaFeature {
    /// Feature 0 (`0x00`/`0x01`): Core identity & firmware info.
    Core = 0x00,
    /// Feature 5 (`0x0A`/`0x0B`): EQ preset & 8-band PEQ (stock `1.2.5` + v2).
    Eq = 0x0A,
    /// Feature 14 (`0x1C`/`0x1D`): Persistent prompt tone mute & volume (stock `1.2.5`, NVRAM `0xEB..0xEF`).
    PromptTone = 0x1C,
    /// Feature 16 (`0x20`/`0x21`): Sony LDAC 96 kHz toggle (stock `1.2.5`, NVRAM `0xF7`).
    Ldac = 0x20,
    /// Feature 23 (`0x2E`/`0x2F`): Direct 5-way input source switch (`mm3a-switch` / v2).
    AudioResource = 0x2E,
    /// Feature 24 (`0x30`/`0x31`): Remote power off (stock `1.2.5`, stable BT only).
    PowerOff = 0x30,
    /// Feature 30 (`0x3C`/`0x3D`): Hardware-safe L/R channel reverse (stock `1.2.5` + v2 NVRAM).
    LrReverse = 0x3C,
    /// Feature 31 (`0x3E`/`0x3F`): Unified v2-full wireless control (<= 20 B).
    UnifiedV2 = 0x3E,
}

impl GaiaFeature {
    pub const fn request_byte(self) -> u8 {
        self as u8
    }

    pub const fn response_byte(self) -> u8 {
        (self as u8) | 0x01
    }
}

/// Parsed BLE GAIA Protocol Data Unit (`[vendor_hi, vendor_lo, feature_byte, op, payload...]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GaiaPdu {
    pub vendor_id: u16,
    pub feature_byte: u8,
    pub op: u8,
    pub payload: Vec<u8>,
}

impl GaiaPdu {
    pub fn new(feature_byte: u8, op: u8, payload: impl Into<Vec<u8>>) -> Self {
        Self {
            vendor_id: GAIA_VENDOR_ID,
            feature_byte,
            op,
            payload: payload.into(),
        }
    }

    pub fn request(feature: GaiaFeature, op: u8, payload: impl Into<Vec<u8>>) -> Self {
        Self::new(feature.request_byte(), op, payload)
    }

    /// Encodes this PDU for BLE GATT `1101`, strictly enforcing the firmware's 20-byte RX limit.
    pub fn encode_ble(&self) -> Result<Vec<u8>, ProtocolError> {
        let total = 4 + self.payload.len();
        if total > BLE_GAIA_MAX_RX_LEN {
            return Err(ProtocolError::BleGaiaPduTooLarge { len: total });
        }
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&self.vendor_id.to_be_bytes());
        out.push(self.feature_byte);
        out.push(self.op);
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Wraps this PDU inside a Classic Bluetooth RFCOMM GAIA frame (`FF <ver 3|4> 00 <len> <pdu>`).
    pub fn encode_rfcomm(&self, version: u8) -> Result<Vec<u8>, ProtocolError> {
        if version != 3 && version != 4 {
            return Err(ProtocolError::InvalidParameter {
                field: "rfcomm_version",
                reason: format!("expected 3 or 4, got {version}"),
            });
        }
        let pdu = self.encode_ble()?;
        let mut out = Vec::with_capacity(4 + pdu.len());
        out.push(0xFF);
        out.push(version);
        out.push(0x00); // flags == 0 required by spp_guard
        #[allow(clippy::cast_possible_truncation)]
        out.push(pdu.len() as u8);
        out.extend_from_slice(&pdu);
        Ok(out)
    }

    /// Decodes a BLE GAIA notification/command PDU.
    pub fn decode_ble(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() < 4 {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: format!("PDU too short ({} bytes, need >= 4)", bytes.len()),
            });
        }
        if bytes.len() > BLE_GAIA_MAX_RX_LEN {
            return Err(ProtocolError::BleGaiaPduTooLarge { len: bytes.len() });
        }
        let vendor_id = u16::from_be_bytes([bytes[0], bytes[1]]);
        if vendor_id != GAIA_VENDOR_ID {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: format!(
                    "unexpected vendor ID 0x{vendor_id:04X}, expected 0x{GAIA_VENDOR_ID:04X}"
                ),
            });
        }
        Ok(Self {
            vendor_id,
            feature_byte: bytes[2],
            op: bytes[3],
            payload: bytes[4..].to_vec(),
        })
    }
}

// --- F0 CORE (0x00) ---

pub fn f0_get_device_name() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::Core, 0x04, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

pub fn f0_get_firmware_version() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::Core, 0x05, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

// --- F5 EQ / PEQ (0x0A) ---

pub fn f5_get_eq_preset() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::Eq, 0x02, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

pub fn f5_set_eq_preset(preset: EqPreset) -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::Eq, 0x03, [preset.as_u8()])
        .encode_ble()
        .expect("5-byte PDU fits in 20B")
}

/// Encodes a single-band BLE GAIA F5 `0x0A06` PEQ write (`15` bytes, respecting the 20-byte BLE RX limit).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn f5_set_peq_band(band: &PeqBand) -> Result<Vec<u8>, ProtocolError> {
    if usize::from(band.index) >= PEQ_BAND_COUNT {
        return Err(ProtocolError::InvalidParameter {
            field: "band.index",
            reason: format!("expected 0..={}, got {}", PEQ_BAND_COUNT - 1, band.index),
        });
    }
    let freq = band.freq_hz.to_be_bytes();
    let q_q12 = (f64::from(band.q) * 4096.0).round().clamp(0.0, 65_535.0) as u16;
    let gain_60th = (f64::from(band.gain_db) * 60.0)
        .round()
        .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16;
    // [start_band, end_band, filter_type, freq_hi, freq_lo, q_hi, q_lo, gain_hi, gain_lo, reserved, commit]
    let payload = [
        band.index,
        band.index,
        band.filter_type.as_u8(),
        freq[0],
        freq[1],
        q_q12.to_be_bytes()[0],
        q_q12.to_be_bytes()[1],
        gain_60th.to_be_bytes()[0],
        gain_60th.to_be_bytes()[1],
        0x00,
        u8::from(band.index == 7),
    ];
    GaiaPdu::request(GaiaFeature::Eq, 0x06, payload).encode_ble()
}

pub fn decode_f5_eq_preset_response(bytes: &[u8]) -> Result<EqPreset, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::Eq.response_byte()
        || pdu.op != 0x02
        || pdu.payload.is_empty()
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "unexpected F5 GET EQ preset response".to_owned(),
        });
    }
    EqPreset::try_from(pdu.payload[0])
}

// --- F14 PROMPT TONE (0x1C, NVRAM persistent!) ---

pub fn f14_get_prompt_tone() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::PromptTone, 0x01, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

/// Encodes persistent BLE GAIA F14 prompt tone configuration (`enabled=false, volume=0, conf=0` = permanent mute).
pub fn f14_set_prompt_tone(enabled: bool, volume: u8, conf: u8) -> Result<Vec<u8>, ProtocolError> {
    if volume > 100 {
        return Err(ProtocolError::InvalidParameter {
            field: "volume",
            reason: format!("expected 0..=100, got {volume}"),
        });
    }
    GaiaPdu::request(
        GaiaFeature::PromptTone,
        0x02,
        [u8::from(enabled), volume, conf],
    )
    .encode_ble()
}

// --- F16 LDAC 96 kHz (0x20, NVRAM persistent) ---

pub fn f16_get_ldac() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::Ldac, 0x02, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

pub fn f16_set_ldac(enabled: bool) -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::Ldac, 0x04, [u8::from(enabled)])
        .encode_ble()
        .expect("5-byte PDU fits in 20B")
}

// --- F23 AUDIO RESOURCE / INPUT SOURCE (0x2E, v2 / mm3a-switch) ---

pub fn f23_get_input_source() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::AudioResource, 0x01, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

pub fn f23_set_input_source(source: InputSource) -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::AudioResource, 0x02, [source.as_u8()])
        .encode_ble()
        .expect("5-byte PDU fits in 20B")
}

pub fn decode_f23_input_source_response(bytes: &[u8]) -> Result<InputSource, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::AudioResource.response_byte()
        || pdu.op != 0x01
        || pdu.payload.is_empty()
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "unexpected F23 GET input source response".to_owned(),
        });
    }
    InputSource::try_from(pdu.payload[0])
}

// --- F24 POWER OFF (0x30, stock stable BT only) ---

pub fn f24_power_off() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::PowerOff, 0x01, [0x01])
        .encode_ble()
        .expect("5-byte PDU fits in 20B")
}

// --- F30 L/R REVERSE (0x3C, stock RAM / v2 NVRAM) ---

pub fn f30_get_lr_reverse() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::LrReverse, 0x01, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

pub fn f30_set_lr_reverse(reversed: bool) -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::LrReverse, 0x02, [u8::from(reversed)])
        .encode_ble()
        .expect("5-byte PDU fits in 20B")
}

/// Decodes F30 GET/SET response (`00 1D 3D <01|02> FF <0|1>`, verified in Unicorn Check 4).
pub fn decode_f30_lr_reverse_response(bytes: &[u8]) -> Result<bool, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::LrReverse.response_byte()
        || (pdu.op != 0x01 && pdu.op != 0x02)
        || pdu.payload.len() < 2
        || pdu.payload[0] != 0xFF
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "unexpected F30 L/R reverse response".to_owned(),
        });
    }
    match pdu.payload[1] {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(ProtocolError::InvalidEnumValue {
            kind: "LrReverse",
            value: other,
        }),
    }
}

// --- F31 UNIFIED V2 (0x3E / 0x3F, v2-full, strictly <= 20 B) ---

pub fn f31_get_auto_sleep() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::UnifiedV2, 0x01, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

pub fn f31_set_auto_sleep(
    enabled: bool,
    timeout_sec: Option<u16>,
) -> Result<Vec<u8>, ProtocolError> {
    let mut payload = vec![u8::from(enabled)];
    if let Some(tmo) = timeout_sec {
        if tmo != 0 && !(60..=65_534).contains(&tmo) {
            return Err(ProtocolError::InvalidParameter {
                field: "timeout_sec",
                reason: format!("expected 0 or 60..=65534, got {tmo}"),
            });
        }
        payload.extend_from_slice(&tmo.to_le_bytes());
    }
    GaiaPdu::request(GaiaFeature::UnifiedV2, 0x02, payload).encode_ble()
}

pub fn f31_get_master_vol() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::UnifiedV2, 0x03, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

pub fn f31_set_master_vol(volume: u8, mute: Option<bool>) -> Result<Vec<u8>, ProtocolError> {
    if volume > MASTER_VOL_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "volume",
            reason: format!("expected 0..={MASTER_VOL_MAX}, got {volume}"),
        });
    }
    let mut payload = vec![volume];
    if let Some(m) = mute {
        payload.push(u8::from(m));
    }
    GaiaPdu::request(GaiaFeature::UnifiedV2, 0x04, payload).encode_ble()
}

pub fn f31_get_led_ctrl() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::UnifiedV2, 0x05, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}

pub fn f31_set_led_ctrl(cfg: &LedConfig) -> Result<Vec<u8>, ProtocolError> {
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        0x06,
        [
            u8::from(cfg.custom_rgb_enabled),
            cfg.brightness,
            cfg.r,
            cfg.g,
            cfg.b,
            u8::from(cfg.persist),
        ],
    )
    .encode_ble()
}

pub fn f31_get_compact_snapshot() -> Vec<u8> {
    GaiaPdu::request(GaiaFeature::UnifiedV2, 0x07, [])
        .encode_ble()
        .expect("4-byte PDU fits in 20B")
}
