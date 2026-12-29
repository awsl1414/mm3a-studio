//! 共享协议错误类型定义。

use thiserror::Error;

/// 纯协议编解码与校验器返回的错误枚举。
#[derive(Debug, Error, Clone, PartialEq)]
pub enum ProtocolError {
    #[error("无效的 HID 报告 ID：期望 0x{expected:02X}，实际 0x{actual:02X}")]
    InvalidHidReportId { expected: u8, actual: u8 },

    #[error("无效的 HID 响应长度：期望 {expected}，实际 {actual}")]
    InvalidHidReportLength { expected: usize, actual: usize },

    #[error(
        "HID 响应不匹配：期望 (op=0x{expected_op:02X}, cmd=0x{expected_cmd:02X}, len={expected_len})，实际 (op=0x{actual_op:02X}, cmd=0x{actual_cmd:02X}, len={actual_len})"
    )]
    HidResponseMismatch {
        expected_op: u8,
        actual_op: u8,
        expected_cmd: u8,
        actual_cmd: u8,
        expected_len: u8,
        actual_len: u8,
    },

    #[error("HID 载荷过大：{len} 字节超过 60 字节上限")]
    HidPayloadTooLarge { len: usize },

    #[error("命令 0x{cmd:02X} 被安全策略永久封锁或禁止旁路构造：{reason}")]
    ForbiddenCommand { cmd: u8, reason: &'static str },

    #[error("危险硬件操作 `{action}` 未提供显式确认标记，已拒绝构造")]
    DangerousActionUnconfirmed { action: &'static str },

    #[error("BLE GAIA PDU 长度 {len} 超过固件 20 字节入站 RX 上限（0x10021682）")]
    BleGaiaPduTooLarge { len: usize },

    #[error("Classic RFCOMM GAIA PDU 长度 {len} 超过 {max} 字节队列上限（0x25508）")]
    RfcommGaiaPduTooLarge { len: usize, max: usize },

    #[error("无效的 GAIA PDU：{reason}")]
    InvalidGaiaPdu { reason: String },

    #[error("GAIA 功能 0x{feature:02X} 命令 0x{op:02X} 处于进行中状态（错误码 0x07 IN_PROGRESS）")]
    GaiaOperationInProgress { feature: u8, op: u8 },

    #[error("GAIA 功能 0x{feature:02X} 命令 0x{op:02X} 返回设备错误码 0x{code:02X}")]
    GaiaDeviceError { feature: u8, op: u8, code: u8 },

    #[error("禁止正值 PRE_GAIN（{db} dB），以防止数字削波（勘误 E-07）")]
    PositivePreGainForbidden { db: f32 },

    #[error("字段 {field} 包含非有限浮点数")]
    NonFiniteValue { field: &'static str },

    #[error("{kind} 的枚举值 0x{value:02X} 无效")]
    InvalidEnumValue { kind: &'static str, value: u8 },

    #[error("{kind} 校验和错误：期望 0x{expected:02X}，实际 0x{actual:02X}")]
    InvalidChecksum {
        kind: &'static str,
        expected: u8,
        actual: u8,
    },

    #[error("参数 `{field}` 无效：{reason}")]
    InvalidParameter { field: &'static str, reason: String },
}
