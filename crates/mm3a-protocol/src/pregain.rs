//! Exact Q8.8 <-> `1/60 dB` `PRE_GAIN` math matching BT8961B `0x1000C2A2`
//! with mandatory `<= 0.0 dB` anti-clipping clamp (Errata E-02 & E-07).

use crate::constants::{PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB, PRE_GAIN_MUTE_Q88};
use crate::error::ProtocolError;

/// Clamps any requested `PRE_GAIN` in dB strictly into `[-128.0, 0.0]`.
///
/// Positive `PRE_GAIN` is prohibited because stock firmware (`0x1000C2A2`) has
/// no upper clamp and amplifies digitally above 0 dBFS, causing hard clipping (Errata E-07).
pub fn clamp_pre_gain_db(db: f32) -> f32 {
    if !db.is_finite() {
        return PRE_GAIN_MIN_DB;
    }
    db.clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB)
}

/// Encodes a dB value into signed Q8.8 (`i16`) after clamping to `[-128.0, 0.0] dB`.
#[allow(clippy::cast_possible_truncation)]
pub fn encode_pre_gain_q88_clamped(db: f32) -> i16 {
    let clamped = clamp_pre_gain_db(db);
    let scaled = (f64::from(clamped) * 256.0).round();
    if scaled <= f64::from(i16::MIN) {
        PRE_GAIN_MUTE_Q88
    } else if scaled >= 0.0 {
        0
    } else {
        scaled as i16
    }
}

/// Strictly validates and encodes `PRE_GAIN` dB to Q8.8, rejecting positive values and NaN/Inf.
pub fn encode_pre_gain_q88_strict(db: f32) -> Result<i16, ProtocolError> {
    if !db.is_finite() {
        return Err(ProtocolError::NonFiniteValue {
            field: "pre_gain_db",
        });
    }
    if db > PRE_GAIN_MAX_DB {
        return Err(ProtocolError::PositivePreGainForbidden { db });
    }
    Ok(encode_pre_gain_q88_clamped(db))
}

/// Validates a raw Q8.8 wire value, rejecting any positive value (`raw > 0`).
pub fn validate_pre_gain_q88(raw_q88: i16) -> Result<i16, ProtocolError> {
    if raw_q88 > 0 {
        return Err(ProtocolError::PositivePreGainForbidden {
            db: q88_to_db(raw_q88),
        });
    }
    Ok(raw_q88)
}

/// Converts raw Q8.8 `i16` to floating-point dB.
pub fn q88_to_db(raw_q88: i16) -> f32 {
    f32::from(raw_q88) / 256.0
}

/// Reproduces BT8961B `0x1000C2A2` write conversion from Q8.8 to internal `1/60 dB` (`0x24FF2`).
///
/// Firmware constants at `XCOD+0x97AE0..0x97AEF`: `(1/4096.0f, 256.0f, 60.0f, 1/256.0f)`.
/// Uses truncating `f32 -> i16` (`fcvt.w.s` toward zero), verified against Unicorn Check 3:
/// `(-11238 -> -2633)`, `(-11827 -> -2771)`, `(-12518 -> -2933)`.
#[allow(clippy::cast_possible_truncation)]
pub fn q88_to_sixtieth_db(raw_q88: i16) -> i16 {
    let db = f32::from(raw_q88) * (1.0_f32 / 256.0_f32);
    let scaled = db * 60.0_f32;
    scaled.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// Reproduces BT8961B `0x1000C2A2` readback conversion from internal `1/60 dB` to Q8.8.
///
/// Verified against Unicorn Check 3:
/// `(-2633 -> -11234)`, `(-2771 -> -11822)`, `(-2933 -> -12514)`.
#[allow(clippy::cast_possible_truncation)]
pub fn sixtieth_db_to_q88(val_60th: i16) -> i16 {
    let db = f32::from(val_60th) / 60.0_f32;
    let scaled = db * 256.0_f32;
    scaled.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// Converts internal `1/60 dB` (`HID 0x26` snapshot field) directly to dB.
pub fn sixtieth_db_to_db(val_60th: i16) -> f32 {
    f32::from(val_60th) / 60.0_f32
}

/// Predicts the exact Q8.8 readback value the MM3A firmware returns after writing `requested_q88`.
pub fn canonical_pre_gain_readback_q88(requested_q88: i16) -> i16 {
    sixtieth_db_to_q88(q88_to_sixtieth_db(requested_q88))
}

/// Verifies whether a firmware `PRE_GAIN` readback matches a requested Q8.8 value,
/// accounting for `1/60 dB` truncation quantization (ADR-007 & Errata E-02).
///
/// `0` (0.0 dB) and `-32768` (-128.0 dB mute floor) require exact equality.
pub fn pre_gain_readback_matches(requested_q88: i16, actual_q88: i16) -> bool {
    if requested_q88 == 0 || requested_q88 == PRE_GAIN_MUTE_Q88 {
        return actual_q88 == requested_q88;
    }
    let expected = canonical_pre_gain_readback_q88(requested_q88);
    (i32::from(actual_q88) - i32::from(expected)).abs() <= 5
}
