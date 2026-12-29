//! Shared protocol error types.

use thiserror::Error;

/// Errors returned by pure protocol encoders, decoders, and validators.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum ProtocolError {
    #[error("invalid HID report ID: expected 0x{expected:02X}, got 0x{actual:02X}")]
    InvalidHidReportId { expected: u8, actual: u8 },

    #[error("invalid HID response length: expected {expected}, got {actual}")]
    InvalidHidReportLength { expected: usize, actual: usize },

    #[error(
        "HID response mismatch: expected (op=0x{expected_op:02X}, cmd=0x{expected_cmd:02X}, len={expected_len}), got (op=0x{actual_op:02X}, cmd=0x{actual_cmd:02X}, len={actual_len})"
    )]
    HidResponseMismatch {
        expected_op: u8,
        actual_op: u8,
        expected_cmd: u8,
        actual_cmd: u8,
        expected_len: u8,
        actual_len: u8,
    },

    #[error("HID payload too large: {len} bytes exceeds 60-byte limit")]
    HidPayloadTooLarge { len: usize },

    #[error("BLE GAIA PDU length {len} exceeds firmware 20-byte RX limit (0x10021682)")]
    BleGaiaPduTooLarge { len: usize },

    #[error("invalid GAIA PDU: {reason}")]
    InvalidGaiaPdu { reason: String },

    #[error("positive PRE_GAIN ({db} dB) is forbidden to prevent digital clipping (Errata E-07)")]
    PositivePreGainForbidden { db: f32 },

    #[error("invalid non-finite floating-point value for {field}")]
    NonFiniteValue { field: &'static str },

    #[error("invalid enum value {value} for {kind}")]
    InvalidEnumValue { kind: &'static str, value: u8 },

    #[error("invalid parameter `{field}`: {reason}")]
    InvalidParameter { field: &'static str, reason: String },
}
