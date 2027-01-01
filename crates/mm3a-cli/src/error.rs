//! 严格对齐 `api/cli-json/error-codes.schema.json` 的稳定错误码与退出码映射。

use std::process::ExitCode;

use mm3a_community::CommunityError;
use mm3a_core::CoreError;
use mm3a_daemon::{DaemonError, RpcErrorCode};
use mm3a_fot::FotError;
use mm3a_protocol::ProtocolError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// 进程退出码常量（严格对齐 `api/cli-json/error-codes.schema.json` `x-exit-codes`）。
pub const EXIT_CODE_INTERNAL_ERROR: u8 = 1;
pub const EXIT_CODE_INVALID_ARGS: u8 = 2;
pub const EXIT_CODE_DEVICE_NOT_FOUND: u8 = 3;
pub const EXIT_CODE_IDENTITY_REJECTED: u8 = 4;
pub const EXIT_CODE_FLASH_PROTECTION_BLOCKED: u8 = 5;
pub const EXIT_CODE_UNSUPPORTED_CAPABILITY: u8 = 6;
pub const EXIT_CODE_PROTOCOL_ERROR: u8 = 7;
pub const EXIT_CODE_FOT_VALIDATION_FAILED: u8 = 8;
pub const EXIT_CODE_OTA_PREFLIGHT_FAILED: u8 = 9;
pub const EXIT_CODE_TRANSPORT_IO: u8 = 10;
pub const EXIT_CODE_DAEMON_UNAVAILABLE: u8 = 11;

/// 稳定机器可读错误码枚举（枚举值与 `x-exit-codes` 严格对应契约 `1.0.0`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CliErrorCode {
    InvalidArgs,
    DeviceNotFound,
    IdentityRejected,
    FlashProtectionBlocked,
    UnsupportedCapability,
    ProtocolError,
    FotValidationFailed,
    OtaPreflightFailed,
    TransportIo,
    DaemonUnavailable,
    InternalError,
}

impl CliErrorCode {
    /// 返回 `api/cli-json/error-codes.schema.json` `x-exit-codes` 规定的精确进程退出码。
    pub const fn exit_code_u8(self) -> u8 {
        match self {
            Self::InternalError => EXIT_CODE_INTERNAL_ERROR,
            Self::InvalidArgs => EXIT_CODE_INVALID_ARGS,
            Self::DeviceNotFound => EXIT_CODE_DEVICE_NOT_FOUND,
            Self::IdentityRejected => EXIT_CODE_IDENTITY_REJECTED,
            Self::FlashProtectionBlocked => EXIT_CODE_FLASH_PROTECTION_BLOCKED,
            Self::UnsupportedCapability => EXIT_CODE_UNSUPPORTED_CAPABILITY,
            Self::ProtocolError => EXIT_CODE_PROTOCOL_ERROR,
            Self::FotValidationFailed => EXIT_CODE_FOT_VALIDATION_FAILED,
            Self::OtaPreflightFailed => EXIT_CODE_OTA_PREFLIGHT_FAILED,
            Self::TransportIo => EXIT_CODE_TRANSPORT_IO,
            Self::DaemonUnavailable => EXIT_CODE_DAEMON_UNAVAILABLE,
        }
    }

    pub fn exit_code(self) -> ExitCode {
        ExitCode::from(self.exit_code_u8())
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidArgs => "INVALID_ARGS",
            Self::DeviceNotFound => "DEVICE_NOT_FOUND",
            Self::IdentityRejected => "IDENTITY_REJECTED",
            Self::FlashProtectionBlocked => "FLASH_PROTECTION_BLOCKED",
            Self::UnsupportedCapability => "UNSUPPORTED_CAPABILITY",
            Self::ProtocolError => "PROTOCOL_ERROR",
            Self::FotValidationFailed => "FOT_VALIDATION_FAILED",
            Self::OtaPreflightFailed => "OTA_PREFLIGHT_FAILED",
            Self::TransportIo => "TRANSPORT_IO",
            Self::DaemonUnavailable => "DAEMON_UNAVAILABLE",
            Self::InternalError => "INTERNAL_ERROR",
        }
    }
}

impl From<RpcErrorCode> for CliErrorCode {
    fn from(code: RpcErrorCode) -> Self {
        match code {
            RpcErrorCode::InvalidArgs => Self::InvalidArgs,
            RpcErrorCode::DeviceNotFound => Self::DeviceNotFound,
            RpcErrorCode::IdentityRejected => Self::IdentityRejected,
            RpcErrorCode::FlashProtectionBlocked => Self::FlashProtectionBlocked,
            RpcErrorCode::UnsupportedCapability => Self::UnsupportedCapability,
            RpcErrorCode::ProtocolError => Self::ProtocolError,
            RpcErrorCode::FotValidationFailed => Self::FotValidationFailed,
            RpcErrorCode::OtaPreflightFailed => Self::OtaPreflightFailed,
            RpcErrorCode::TransportIo => Self::TransportIo,
            RpcErrorCode::DaemonUnavailable => Self::DaemonUnavailable,
            RpcErrorCode::InternalError => Self::InternalError,
        }
    }
}

/// 严格对齐 `error-codes.schema.json#/$defs/ErrorObject` 的结构化错误体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliError {
    pub code: CliErrorCode,
    pub message: String,
    pub recoverable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

impl CliError {
    pub fn new(
        code: CliErrorCode,
        message: impl Into<String>,
        recoverable: bool,
        details: Option<Value>,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            recoverable,
            details,
        }
    }

    pub fn invalid_args(message: impl Into<String>, details: Option<Value>) -> Self {
        Self::new(CliErrorCode::InvalidArgs, message, true, details)
    }

    pub fn device_not_found(message: impl Into<String>, details: Option<Value>) -> Self {
        Self::new(CliErrorCode::DeviceNotFound, message, true, details)
    }

    pub fn flash_protection_blocked(message: impl Into<String>, details: Option<Value>) -> Self {
        Self::new(CliErrorCode::FlashProtectionBlocked, message, true, details)
    }

    pub fn unsupported_capability(message: impl Into<String>, details: Option<Value>) -> Self {
        Self::new(CliErrorCode::UnsupportedCapability, message, true, details)
    }

    pub fn protocol_error(message: impl Into<String>, details: Option<Value>) -> Self {
        Self::new(CliErrorCode::ProtocolError, message, true, details)
    }

    pub fn fot_validation_failed(message: impl Into<String>, details: Option<Value>) -> Self {
        Self::new(CliErrorCode::FotValidationFailed, message, false, details)
    }

    pub fn transport_io(message: impl Into<String>, details: Option<Value>) -> Self {
        Self::new(CliErrorCode::TransportIo, message, true, details)
    }

    pub fn daemon_unavailable(message: impl Into<String>, details: Option<Value>) -> Self {
        Self::new(CliErrorCode::DaemonUnavailable, message, true, details)
    }

    pub fn internal_error(message: impl Into<String>) -> Self {
        Self::new(CliErrorCode::InternalError, message, false, None)
    }

    pub fn exit_code(&self) -> ExitCode {
        self.code.exit_code()
    }
}

impl From<FotError> for CliError {
    fn from(err: FotError) -> Self {
        let details = match &err {
            FotError::MislabeledQualcommImage { size } => Some(json!({
                "errataRef": "E-10",
                "actualSizeBytes": size,
                "expectedSizeBytes": mm3a_fot::FOT_SIZE,
            })),
            FotError::InvalidSize { actual, expected } => Some(json!({
                "actualSizeBytes": actual,
                "expectedSizeBytes": expected,
            })),
            FotError::InvalidProductId { actual, expected } => Some(json!({
                "actualRomProductId": format!("0x{actual:08X}"),
                "expectedRomProductId": format!("0x{expected:08X}"),
            })),
            FotError::RejectedByManifest { version, reason } => Some(json!({
                "errataRef": "E-10",
                "version": version,
                "reason": reason,
            })),
            _ => None,
        };
        Self::fot_validation_failed(err.to_string(), details)
    }
}

impl From<ProtocolError> for CliError {
    fn from(err: ProtocolError) -> Self {
        match &err {
            ProtocolError::InvalidParameter { field, .. }
            | ProtocolError::NonFiniteValue { field } => {
                Self::invalid_args(err.to_string(), Some(json!({ "field": field })))
            }
            ProtocolError::PositivePreGainForbidden { db } => Self::invalid_args(
                err.to_string(),
                Some(json!({ "errataRef": "E-07", "requestedDb": db })),
            ),
            ProtocolError::DangerousActionUnconfirmed { action } => Self::invalid_args(
                err.to_string(),
                Some(json!({ "errataRef": "E-11", "action": action })),
            ),
            _ => Self::protocol_error(err.to_string(), None),
        }
    }
}

fn map_core_guard_error(err: &CoreError) -> Option<CliError> {
    if err.is_identity_rejected() {
        return Some(CliError::new(
            CliErrorCode::IdentityRejected,
            err.to_string(),
            true,
            Some(json!({ "reason": "identity_rejected" })),
        ));
    }
    if err.is_multipoint_ldac_conflict() {
        return Some(CliError::unsupported_capability(
            err.to_string(),
            Some(json!({ "reason": "multipoint_ldac_conflict" })),
        ));
    }
    if err.is_debug_guard_violation() {
        return Some(CliError::invalid_args(
            err.to_string(),
            Some(json!({ "reason": "acm8625s_debug_guard_blocked" })),
        ));
    }
    if err.is_acm_i2c_nack() {
        return Some(CliError::transport_io(
            err.to_string(),
            Some(json!({ "reason": "acm8625s_i2c_nack" })),
        ));
    }
    if err.is_ble_guard_non_bt_rejected() {
        return Some(CliError::transport_io(
            err.to_string(),
            Some(json!({
                "reason": "ble_guard_non_bt_rejected",
                "attErrorCode": "0x08",
            })),
        ));
    }
    None
}

impl From<CoreError> for CliError {
    fn from(err: CoreError) -> Self {
        if let Some(mapped) = map_core_guard_error(&err) {
            return mapped;
        }
        match err {
            CoreError::HidNotConnected
            | CoreError::BleNotConnected
            | CoreError::NoTransportConnected => Self::device_not_found(err.to_string(), None),
            CoreError::FlashWearGuardBlocked { reason } => Self::flash_protection_blocked(
                err.to_string(),
                Some(json!({
                    "reason": reason,
                    "errataRef": "E-06",
                    "recommendedTrack": "custom_v2_lite",
                })),
            ),
            CoreError::UnsupportedByFirmwareTrack {
                feature,
                required,
                current,
            } => Self::unsupported_capability(
                err.to_string(),
                Some(json!({
                    "feature": feature,
                    "requiredTrack": format!("{required:?}"),
                    "currentTrack": format!("{current:?}"),
                })),
            ),
            CoreError::Protocol(inner) => Self::from(inner),
            CoreError::Ota(inner) => Self::new(
                CliErrorCode::OtaPreflightFailed,
                inner.to_string(),
                true,
                None,
            ),
            CoreError::Transport(_) => Self::transport_io(err.to_string(), None),
            CoreError::StaleGeneration { expected, current } => Self::transport_io(
                err.to_string(),
                Some(json!({ "expectedGeneration": expected, "currentGeneration": current })),
            ),
            CoreError::HidCommandCollision { expected, actual } => Self::new(
                CliErrorCode::ProtocolError,
                err.to_string(),
                true,
                Some(json!({
                    "expectedCmd": format!("0x{expected:02X}"),
                    "actualCmd": format!("0x{actual:02X}"),
                })),
            ),
            CoreError::ReadbackVerificationFailed {
                field,
                ref expected,
                ref actual,
            } => Self::protocol_error(
                err.to_string(),
                Some(json!({ "field": field, "expected": expected, "actual": actual })),
            ),
            CoreError::BleResponseTimeout {
                operation,
                timeout_ms,
            } => Self::transport_io(
                err.to_string(),
                Some(json!({ "operation": operation, "timeoutMs": timeout_ms })),
            ),
            CoreError::InvalidPeqBandCount { expected, actual } => Self::invalid_args(
                err.to_string(),
                Some(json!({
                    "expectedBandCount": expected,
                    "actualBandCount": actual
                })),
            ),
            CoreError::InvalidPeqBands { ref reason } => {
                Self::invalid_args(err.to_string(), Some(json!({ "reason": reason })))
            }
        }
    }
}

impl From<DaemonError> for CliError {
    fn from(err: DaemonError) -> Self {
        match err {
            DaemonError::Rpc {
                code,
                message,
                recoverable,
                details,
            } => Self::new(code.into(), message, recoverable, details),
            DaemonError::Io(inner) => Self::daemon_unavailable(
                format!("无法连接或访问本地守护进程：{inner}"),
                Some(json!({ "ioKind": format!("{:?}", inner.kind()) })),
            ),
            DaemonError::ConnectionClosed => Self::daemon_unavailable(
                "守护进程在返回响应前关闭了连接",
                Some(json!({ "reason": "connection_closed" })),
            ),
            DaemonError::EndpointInUse { endpoint } => Self::daemon_unavailable(
                format!("守护进程端点 `{endpoint}` 已被占用"),
                Some(json!({ "endpoint": endpoint })),
            ),
            DaemonError::InvalidFrame(inner) => {
                Self::protocol_error(format!("守护进程返回非法 JSON-RPC 帧：{inner}"), None)
            }
            DaemonError::UnsupportedSchemaVersion { expected, actual } => Self::protocol_error(
                format!("守护进程契约版本不匹配：预期 `{expected}`，实际 `{actual}`"),
                Some(json!({ "expected": expected, "actual": actual })),
            ),
            DaemonError::InvalidFrameKind(kind) => Self::protocol_error(
                format!("守护进程返回非法帧类型 `{kind}`"),
                Some(json!({ "kind": kind })),
            ),
            DaemonError::LineTooLarge { max_bytes } => Self::protocol_error(
                format!("守护进程响应超出单行上限 {max_bytes} 字节"),
                Some(json!({ "maxBytes": max_bytes })),
            ),
        }
    }
}

impl From<CommunityError> for CliError {
    fn from(err: CommunityError) -> Self {
        match err {
            CommunityError::AuthRequired { endpoint } => Self::invalid_args(
                format!("社区操作 `{endpoint}` 需要先登录"),
                Some(json!({ "reason": "auth_required", "endpoint": endpoint })),
            ),
            CommunityError::InvalidPathSegment { param, reason } => Self::invalid_args(
                format!("无效参数 `{param}`：{reason}"),
                Some(json!({ "param": param })),
            ),
            CommunityError::InvalidFrequencyResponse { line, reason } => Self::invalid_args(
                format!("频响数据第 {line} 行解析失败：{reason}"),
                Some(json!({ "line": line })),
            ),
            CommunityError::InvalidAuthInput { field, reason } => Self::invalid_args(
                format!("社区认证参数 `{field}` 无效：{reason}"),
                Some(json!({ "field": field })),
            ),
            CommunityError::PhonePasswordUnsupported => Self::invalid_args(
                "当前不支持手机号密码登录，请改用邮箱或验证码登录",
                Some(json!({ "reason": "phone_password_unsupported" })),
            ),
            CommunityError::InvalidCommunityPeq { reason } => Self::invalid_args(
                format!("社区 PEQ 未通过安全校验：{reason}"),
                Some(json!({ "errataRef": "E-07" })),
            ),
            CommunityError::Timeout { .. } | CommunityError::Transport { .. } => {
                Self::transport_io(err.to_string(), None)
            }
            other => Self::internal_error(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_ble_guard_att_0x08_and_acm_i2c_nack_structurally() {
        let guard: CliError = CoreError::ble_guard_non_bt_rejected("F31_OP_0C").into();
        assert_eq!(guard.code, CliErrorCode::TransportIo);
        let phone: CliError = CommunityError::PhonePasswordUnsupported.into();
        assert_eq!(phone.code, CliErrorCode::InvalidArgs);
        assert_eq!(phone.code.exit_code_u8(), 2);
        let bad_auth: CliError = CommunityError::InvalidAuthInput {
            field: "email",
            reason: "格式错误".to_owned(),
        }
        .into();
        assert_eq!(bad_auth.code, CliErrorCode::InvalidArgs);
        assert_eq!(bad_auth.code.exit_code_u8(), 2);
        assert_eq!(
            guard
                .details
                .as_ref()
                .and_then(|d| d.get("reason"))
                .and_then(Value::as_str),
            Some("ble_guard_non_bt_rejected")
        );

        let nack: CliError = CoreError::acm_i2c_nack(0x58, 0x00, 0x07).into();
        assert_eq!(nack.code, CliErrorCode::TransportIo);
        assert_eq!(
            nack.details
                .as_ref()
                .and_then(|d| d.get("reason"))
                .and_then(Value::as_str),
            Some("acm8625s_i2c_nack")
        );
    }
}
