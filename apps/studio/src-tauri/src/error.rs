//! Tauri Command 强类型结构化错误模型（对齐 `api/cli-json/error-codes.schema.json`）。
//!
//! 所有错误均附带机器可读 `details.reason` 与结构化上下文字段，前端据此实时按当前语言渲染，
//! `message` 保留作为日志记录与未覆盖分支的技术兜底。

use mm3a_community::CommunityError;
use mm3a_core::{CoreError, OtaError};
use mm3a_daemon::{DaemonError, RpcErrorCode};
use mm3a_fot::FotError;
use mm3a_protocol::constants::PEQ_BAND_COUNT;
use mm3a_protocol::{FirmwareTrack, ProtocolError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// 稳定机器可读错误码（与 `api/cli-json/error-codes.schema.json` 一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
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

/// 跨 Tauri IPC 返回的结构化错误载荷，严禁返回裸字符串或静默吞错。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: ErrorCode,
    pub message: String,
    pub recoverable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

impl CommandError {
    pub fn invalid_args(message: impl Into<String>, details: Option<Value>) -> Self {
        Self {
            code: ErrorCode::InvalidArgs,
            message: message.into(),
            recoverable: true,
            details,
        }
    }

    pub fn device_not_found(message: impl Into<String>, details: Option<Value>) -> Self {
        Self {
            code: ErrorCode::DeviceNotFound,
            message: message.into(),
            recoverable: true,
            details,
        }
    }

    pub fn daemon_unavailable(message: impl Into<String>, details: Option<Value>) -> Self {
        Self {
            code: ErrorCode::DaemonUnavailable,
            message: message.into(),
            recoverable: true,
            details,
        }
    }

    pub fn fot_validation_failed(message: impl Into<String>, details: Option<Value>) -> Self {
        Self {
            code: ErrorCode::FotValidationFailed,
            message: message.into(),
            recoverable: true,
            details,
        }
    }

    pub fn ota_preflight_failed(message: impl Into<String>, details: Option<Value>) -> Self {
        Self {
            code: ErrorCode::OtaPreflightFailed,
            message: message.into(),
            recoverable: true,
            details,
        }
    }

    pub fn transport_io(message: impl Into<String>, details: Option<Value>) -> Self {
        Self {
            code: ErrorCode::TransportIo,
            message: message.into(),
            recoverable: true,
            details,
        }
    }

    pub fn flash_protection_blocked(action: &'static str, reason: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::FlashProtectionBlocked,
            message: reason.into(),
            recoverable: true,
            details: Some(json!({
                "reason": "flash_wear_guard",
                "action": action,
                "requiredTrack": FirmwareTrack::V2Lite,
                "adr": "ADR-002",
            })),
        }
    }

    pub fn unsupported_capability(
        feature: &'static str,
        required_track: FirmwareTrack,
        current_track: FirmwareTrack,
    ) -> Self {
        Self {
            code: ErrorCode::UnsupportedCapability,
            message: format!(
                "当前固件轨道（{current_track:?}）不支持 `{feature}`，需升级至 {required_track:?}"
            ),
            recoverable: true,
            details: Some(json!({
                "reason": "unsupported_capability",
                "feature": feature,
                "requiredTrack": required_track,
                "currentTrack": current_track,
            })),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::InternalError,
            message: message.into(),
            recoverable: false,
            details: Some(json!({ "reason": "internal_error" })),
        }
    }

    fn with_details(code: ErrorCode, message: impl Into<String>, details: Value) -> Self {
        Self {
            code,
            message: message.into(),
            recoverable: true,
            details: Some(details),
        }
    }
}

impl From<RpcErrorCode> for ErrorCode {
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

impl From<DaemonError> for CommandError {
    fn from(err: DaemonError) -> Self {
        match err {
            DaemonError::Rpc {
                code,
                message,
                recoverable,
                details,
            } => Self {
                code: code.into(),
                message,
                recoverable,
                details,
            },
            DaemonError::Io(io_err) => Self::daemon_unavailable(
                format!("无法连接本地 mm3a-daemon 守护进程：{io_err}"),
                Some(json!({ "reason": "daemon_unavailable" })),
            ),
            DaemonError::ConnectionClosed => Self::daemon_unavailable(
                "mm3a-daemon 守护进程连接已断开",
                Some(json!({ "reason": "daemon_unavailable" })),
            ),
            other => Self::with_details(
                ErrorCode::ProtocolError,
                other.to_string(),
                json!({ "reason": "daemon_rpc_protocol_error" }),
            ),
        }
    }
}

impl From<CommunityError> for CommandError {
    fn from(err: CommunityError) -> Self {
        let message = err.to_string();
        match err {
            CommunityError::AuthRequired { .. } | CommunityError::Unauthorized { .. } => {
                Self::invalid_args(
                    message,
                    Some(json!({ "reason": "community_auth_required" })),
                )
            }
            CommunityError::InvalidCommunityPeq { .. }
            | CommunityError::InvalidPathSegment { .. }
            | CommunityError::InvalidFrequencyResponse { .. } => {
                Self::invalid_args(message, Some(json!({ "reason": "community_invalid_args" })))
            }
            CommunityError::Timeout { .. }
            | CommunityError::Transport { .. }
            | CommunityError::RateLimited { .. }
            | CommunityError::ServerError { .. }
            | CommunityError::HttpStatus { .. }
            | CommunityError::Forbidden { .. }
            | CommunityError::NotFound { .. }
            | CommunityError::Decode { .. }
            | CommunityError::ApiError { .. }
            | CommunityError::RefreshTokenChanged => Self::transport_io(
                message,
                Some(json!({ "reason": "community_network_error" })),
            ),
            CommunityError::CredentialStore { .. }
            | CommunityError::CredentialStoreUnavailable { .. }
            | CommunityError::ClientBuild { .. }
            | CommunityError::SchemaSerialization { .. } => Self::internal(message),
        }
    }
}

impl From<ProtocolError> for CommandError {
    fn from(err: ProtocolError) -> Self {
        let message = err.to_string();
        match &err {
            ProtocolError::DangerousActionUnconfirmed { .. } => {
                return Self::invalid_args(
                    message,
                    Some(json!({
                        "reason": "dangerous_confirm_required",
                        "cmd": "0x05",
                    })),
                );
            }
            ProtocolError::PositivePreGainForbidden { db } => {
                return Self {
                    code: ErrorCode::ProtocolError,
                    message,
                    recoverable: true,
                    details: Some(json!({
                        "reason": "pre_gain_out_of_range",
                        "preGainDb": db,
                        "minDb": mm3a_protocol::constants::PRE_GAIN_MIN_DB,
                        "maxDb": mm3a_protocol::constants::PRE_GAIN_MAX_DB,
                    })),
                };
            }
            ProtocolError::ForbiddenCommand { cmd, .. } => {
                return Self {
                    code: ErrorCode::ProtocolError,
                    message,
                    recoverable: true,
                    details: Some(json!({
                        "reason": "forbidden_command",
                        "cmd": format!("0x{cmd:02X}"),
                    })),
                };
            }
            ProtocolError::InvalidChecksum {
                kind,
                expected,
                actual,
            } => {
                return Self {
                    code: ErrorCode::ProtocolError,
                    message,
                    recoverable: true,
                    details: Some(json!({
                        "reason": "crc_mismatch",
                        "kind": kind,
                        "expected": format!("0x{expected:02X}"),
                        "actual": format!("0x{actual:02X}"),
                    })),
                };
            }
            ProtocolError::HidResponseMismatch {
                expected_cmd,
                actual_cmd,
                ..
            } => {
                return Self {
                    code: ErrorCode::ProtocolError,
                    message,
                    recoverable: true,
                    details: Some(json!({
                        "reason": "hid_command_collision",
                        "expectedCmd": format!("0x{expected_cmd:02X}"),
                        "actualCmd": format!("0x{actual_cmd:02X}"),
                    })),
                };
            }
            _ => {}
        }
        Self {
            code: ErrorCode::ProtocolError,
            message,
            recoverable: true,
            details: Some(json!({ "reason": "protocol_error" })),
        }
    }
}

impl From<FotError> for CommandError {
    fn from(err: FotError) -> Self {
        let message = err.to_string();
        let details = match &err {
            FotError::MislabeledQualcommImage { size } => json!({
                "reason": "mislabeled_qualcomm_e10",
                "sizeBytes": size,
            }),
            FotError::InvalidSize { actual, expected } => json!({
                "reason": "invalid_size",
                "actualBytes": actual,
                "expectedBytes": expected,
            }),
            FotError::InvalidMagic { .. } => json!({
                "reason": "invalid_magic",
            }),
            FotError::InvalidProductId { actual, expected } => json!({
                "reason": "invalid_product_id",
                "actualProductId": format!("0x{actual:08X}"),
                "expectedProductId": format!("0x{expected:08X}"),
            }),
            FotError::HeaderCrcMismatch { .. }
            | FotError::InfoCrcMismatch { .. }
            | FotError::BootHeaderCrcMismatch { .. }
            | FotError::BootLoaderCrcMismatch { .. }
            | FotError::RegionTableCrcMismatch { .. }
            | FotError::SectorCrcMismatch { .. }
            | FotError::AggregateCrcMismatch { .. } => json!({
                "reason": "crc_mismatch",
            }),
            FotError::RejectedByManifest {
                version,
                reason: manifest_reason,
            } => json!({
                "reason": "manifest_rejected",
                "version": version,
                "detail": manifest_reason,
            }),
            _ => json!({
                "reason": "fot_validation_failed",
            }),
        };
        Self {
            code: ErrorCode::FotValidationFailed,
            message,
            recoverable: true,
            details: Some(details),
        }
    }
}

impl From<OtaError> for CommandError {
    fn from(err: OtaError) -> Self {
        match err {
            OtaError::InvalidFotImage(fot) => fot.into(),
            OtaError::Protocol(proto) => proto.into(),
            OtaError::Transport(transport) => {
                let message = transport.to_string();
                Self {
                    code: ErrorCode::TransportIo,
                    message,
                    recoverable: true,
                    details: Some(json!({ "reason": "transport_io" })),
                }
            }
            OtaError::Machine(machine) => Self {
                code: ErrorCode::ProtocolError,
                message: machine.to_string(),
                recoverable: true,
                details: Some(json!({ "reason": "protocol_error" })),
            },
            other => Self {
                code: ErrorCode::OtaPreflightFailed,
                message: other.to_string(),
                recoverable: true,
                details: Some(json!({ "reason": "ota_preflight_failed" })),
            },
        }
    }
}

impl From<CoreError> for CommandError {
    #[allow(clippy::too_many_lines)]
    fn from(err: CoreError) -> Self {
        let message = err.to_string();
        if err.is_multipoint_ldac_conflict() {
            return Self::invalid_args(message, Some(json!({ "reason": "multipoint_ldac_mutex" })));
        }
        if err.is_dangerous_action_unconfirmed() {
            return Self::invalid_args(
                message,
                Some(json!({
                    "reason": "dangerous_confirm_required",
                    "cmd": "0x05",
                })),
            );
        }
        if err.is_debug_guard_violation() {
            return Self::invalid_args(message, Some(json!({ "reason": "acm_i2c_debug_guard" })));
        }
        match err {
            CoreError::HidNotConnected => Self::with_details(
                ErrorCode::DeviceNotFound,
                message,
                json!({ "reason": "hid_not_connected" }),
            ),
            CoreError::BleNotConnected => Self::with_details(
                ErrorCode::DeviceNotFound,
                message,
                json!({ "reason": "ble_not_connected" }),
            ),
            CoreError::NoTransportConnected => Self::with_details(
                ErrorCode::DeviceNotFound,
                message,
                json!({ "reason": "no_transport" }),
            ),
            CoreError::FlashWearGuardBlocked { reason } => {
                Self::flash_protection_blocked("pre_gain", reason)
            }
            CoreError::UnsupportedByFirmwareTrack {
                feature,
                required,
                current,
            } => Self::unsupported_capability(feature, required, current),
            CoreError::InvalidPeqBandCount { actual } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "peq_band_count_invalid",
                    "actualCount": actual,
                    "expectedCount": PEQ_BAND_COUNT,
                })),
            ),
            CoreError::InvalidPeqBands { reason } => Self::invalid_args(
                message,
                Some(json!({ "reason": "peq_bands_invalid", "detail": reason })),
            ),
            CoreError::HidCommandCollision { expected, actual } => Self::with_details(
                ErrorCode::ProtocolError,
                message,
                json!({
                    "reason": "hid_command_collision",
                    "expectedCmd": format!("0x{expected:02X}"),
                    "actualCmd": format!("0x{actual:02X}"),
                }),
            ),
            CoreError::Protocol(inner) => inner.into(),
            CoreError::Ota(inner) => inner.into(),
            CoreError::ReadbackVerificationFailed {
                field,
                expected,
                actual,
            } => Self::with_details(
                ErrorCode::ProtocolError,
                message,
                json!({
                    "reason": "readback_mismatch",
                    "field": field,
                    "expected": expected,
                    "actual": actual,
                }),
            ),
            CoreError::Transport(_) if err.is_identity_rejected() => Self::with_details(
                ErrorCode::IdentityRejected,
                message,
                json!({ "reason": "identity_rejected" }),
            ),
            CoreError::StaleGeneration { expected, current } => Self::with_details(
                ErrorCode::TransportIo,
                message,
                json!({ "reason": "stale_generation", "expected": expected, "current": current }),
            ),
            CoreError::BleResponseTimeout {
                operation,
                timeout_ms,
            } => Self::with_details(
                ErrorCode::TransportIo,
                message,
                json!({ "reason": "ble_timeout", "operation": operation, "timeoutMs": timeout_ms }),
            ),
            CoreError::Transport(_) => Self::with_details(
                ErrorCode::TransportIo,
                message,
                json!({ "reason": "transport_io" }),
            ),
        }
    }
}
