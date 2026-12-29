//! `Q8.8` 与 `1/60 dB` 之间的 `PRE_GAIN` 精确换算，对齐 `BT8961B 0x1000C2A2` 实现，
//! 并强制执行 `<= 0.0 dB` 防削波钳位（勘误 E-02 与 E-07）。

use crate::constants::{
    PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB, PRE_GAIN_MUTE_Q88, PRE_GAIN_READBACK_TOLERANCE_Q88,
    Q88_SCALE_F32, Q88_SCALE_F64, SIXTIETH_DB_SCALE_F32, SIXTIETH_DB_SCALE_F64,
};
use crate::error::ProtocolError;

/// 将请求写入的 `PRE_GAIN`（dB）严格钳位至 `[-128.0, 0.0]`。
///
/// 原厂固件（`0x1000C2A2`）缺乏上限钳位，正值会在 0 dBFS 之上进行数字放大导致硬削波（勘误 E-07）。
pub fn clamp_pre_gain_db(db: f32) -> f32 {
    if !db.is_finite() {
        return PRE_GAIN_MIN_DB;
    }
    db.clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB)
}

/// 将 dB 值钳位至 `[-128.0, 0.0] dB` 后编码为有符号 `Q8.8`（`i16`）。
#[allow(clippy::cast_possible_truncation)]
pub fn encode_pre_gain_q88_clamped(db: f32) -> i16 {
    let clamped = clamp_pre_gain_db(db);
    let scaled = (f64::from(clamped) * Q88_SCALE_F64).round();
    if scaled <= f64::from(i16::MIN) {
        PRE_GAIN_MUTE_Q88
    } else if scaled >= 0.0 {
        0
    } else {
        scaled as i16
    }
}

/// 严格校验并将 `PRE_GAIN`（dB）编码为 `Q8.8`，拒绝正值与 `NaN`/`Inf`。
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

/// 严格校验并将 `PRE_GAIN`（dB）编码为 `1/60 dB`（用于 `BLE GAIA F5` `0x0A06`），拒绝正值与 `NaN`/`Inf`。
#[allow(clippy::cast_possible_truncation)]
pub fn encode_pre_gain_sixtieth_strict(db: f32) -> Result<i16, ProtocolError> {
    if !db.is_finite() {
        return Err(ProtocolError::NonFiniteValue {
            field: "pre_gain_db",
        });
    }
    if db > PRE_GAIN_MAX_DB {
        return Err(ProtocolError::PositivePreGainForbidden { db });
    }
    let clamped = db.clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);
    Ok((f64::from(clamped) * SIXTIETH_DB_SCALE_F64)
        .round()
        .clamp(f64::from(i16::MIN), 0.0) as i16)
}

/// 校验线协议中的原始 `Q8.8` 值，拒绝任意正值（`raw > 0`）。
pub fn validate_pre_gain_q88(raw_q88: i16) -> Result<i16, ProtocolError> {
    if raw_q88 > 0 {
        return Err(ProtocolError::PositivePreGainForbidden {
            db: q88_to_db(raw_q88),
        });
    }
    Ok(raw_q88)
}

/// 将原始 `Q8.8` `i16` 转换为浮点 dB。
pub fn q88_to_db(raw_q88: i16) -> f32 {
    f32::from(raw_q88) / Q88_SCALE_F32
}

/// 复刻 `BT8961B 0x1000C2A2` 写入路径从 `Q8.8` 到内部 `1/60 dB`（`0x24FF2`）的转换。
///
/// 固件在 `XCOD+0x97AE0..0x97AEF` 存放常量 `(1/4096.0f, 256.0f, 60.0f, 1/256.0f)`，
/// 使用向零截断的 `f32 -> i16`（`fcvt.w.s`），已通过 Unicorn Check 3 验证：
/// `(-11238 -> -2633)`、`(-11827 -> -2771)`、`(-12518 -> -2933)`。
#[allow(clippy::cast_possible_truncation)]
pub fn q88_to_sixtieth_db(raw_q88: i16) -> i16 {
    let db = f32::from(raw_q88) * (1.0_f32 / Q88_SCALE_F32);
    let scaled = db * SIXTIETH_DB_SCALE_F32;
    scaled.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// 复刻 `BT8961B 0x1000C2A2` 读回路径从内部 `1/60 dB` 到 `Q8.8` 的转换。
///
/// 已通过 Unicorn Check 3 验证：`(-2633 -> -11234)`、`(-2771 -> -11822)`、`(-2933 -> -12514)`。
#[allow(clippy::cast_possible_truncation)]
pub fn sixtieth_db_to_q88(val_60th: i16) -> i16 {
    let db = f32::from(val_60th) / SIXTIETH_DB_SCALE_F32;
    let scaled = db * Q88_SCALE_F32;
    scaled.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// 将内部 `1/60 dB`（`HID 0x26` 快照与 `GAIA F5` 字段）直接换算为 dB。
pub fn sixtieth_db_to_db(val_60th: i16) -> f32 {
    f32::from(val_60th) / SIXTIETH_DB_SCALE_F32
}

/// 预测 MM3A 固件写入 `requested_q88` 后精确返回的 `Q8.8` 读回值。
pub fn canonical_pre_gain_readback_q88(requested_q88: i16) -> i16 {
    sixtieth_db_to_q88(q88_to_sixtieth_db(requested_q88))
}

/// 判断固件 `PRE_GAIN` 读回值是否与请求的 `Q8.8` 值一致。
///
/// 优先拒绝任意正增益（`requested_q88 > 0 || actual_q88 > 0`，勘误 E-07）；
/// 允许 `1/60 dB` 截断量化误差（ADR-007 与勘误 E-02，容差 `<= 5/256 ≈ 0.02 dB`）；
/// 但 `0`（0.0 dB）与 `-32768`（-128.0 dB 静音底）要求精确相等。
pub fn pre_gain_readback_matches(requested_q88: i16, actual_q88: i16) -> bool {
    if requested_q88 > 0 || actual_q88 > 0 {
        return false;
    }
    if requested_q88 == 0 || requested_q88 == PRE_GAIN_MUTE_Q88 {
        return actual_q88 == requested_q88;
    }
    let expected = canonical_pre_gain_readback_q88(requested_q88);
    (i32::from(actual_q88) - i32::from(expected)).abs() <= PRE_GAIN_READBACK_TOLERANCE_Q88
}
