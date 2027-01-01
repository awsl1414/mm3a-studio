//! `CoreError` / `OtaError` / `FotError` 到 `api/cli-json/error-codes.schema.json` 稳定错误码映射。

use mm3a_core::{CoreError, OtaError};
use mm3a_fot::FotError;
use mm3a_protocol::{FirmwareTrack, ProtocolError};
use serde_json::json;

use crate::protocol::{RpcErrorCode, RpcErrorObject};

fn rpc_error(
    code: RpcErrorCode,
    message: impl Into<String>,
    recoverable: bool,
    details: Option<serde_json::Value>,
) -> RpcErrorObject {
    RpcErrorObject {
        code,
        message: message.into(),
        recoverable,
        details,
    }
}

pub(super) fn invalid_args_error(message: impl Into<String>) -> RpcErrorObject {
    rpc_error(RpcErrorCode::InvalidArgs, message, true, None)
}

/// 将 `mm3a-core::CoreError` 强类型映射到 `api/cli-json/error-codes.schema.json` 稳定错误码。
pub fn map_core_error(err: CoreError) -> RpcErrorObject {
    let message = err.to_string();
    if let Some(mapped) = map_guard_core_error(&err, &message) {
        return mapped;
    }
    map_core_error_variant(err, message)
}

fn map_guard_core_error(err: &CoreError, message: &str) -> Option<RpcErrorObject> {
    if err.is_identity_rejected() {
        return Some(rpc_error(
            RpcErrorCode::IdentityRejected,
            message,
            true,
            Some(json!({ "reason": "identity_rejected" })),
        ));
    }
    if err.is_multipoint_ldac_conflict() {
        return Some(rpc_error(
            RpcErrorCode::UnsupportedCapability,
            message,
            true,
            Some(json!({ "reason": "multipoint_ldac_conflict" })),
        ));
    }
    if err.is_debug_guard_violation() {
        return Some(rpc_error(
            RpcErrorCode::InvalidArgs,
            message,
            true,
            Some(json!({ "reason": "acm8625s_debug_guard_blocked" })),
        ));
    }
    if err.is_acm_i2c_nack() {
        return Some(rpc_error(
            RpcErrorCode::TransportIo,
            message,
            true,
            Some(json!({
                "reason": "acm8625s_i2c_nack",
                "channel": "hid",
            })),
        ));
    }
    if err.is_ble_guard_non_bt_rejected() {
        return Some(rpc_error(
            RpcErrorCode::TransportIo,
            message,
            true,
            Some(json!({
                "reason": "ble_guard_non_bt_rejected",
                "channel": "ble",
                "attErrorCode": "0x08",
            })),
        ));
    }
    None
}

fn device_not_found_error(reason: &'static str, message: String) -> RpcErrorObject {
    rpc_error(
        RpcErrorCode::DeviceNotFound,
        message,
        true,
        Some(json!({ "reason": reason })),
    )
}

fn map_core_error_variant(err: CoreError, message: String) -> RpcErrorObject {
    let transport_channel = err.transport_channel();
    match err {
        CoreError::HidNotConnected => device_not_found_error("hid_not_connected", message),
        CoreError::BleNotConnected => device_not_found_error("ble_not_connected", message),
        CoreError::NoTransportConnected => device_not_found_error("no_transport", message),
        CoreError::FlashWearGuardBlocked { reason } => rpc_error(
            RpcErrorCode::FlashProtectionBlocked,
            message,
            true,
            Some(json!({
                "reason": reason,
                "errataRef": "E-06",
                "requiredTrack": FirmwareTrack::V2Lite,
            })),
        ),
        CoreError::UnsupportedByFirmwareTrack {
            feature,
            required,
            current,
        } => map_unsupported_capability(message, feature, required, current),
        CoreError::InvalidPeqBandCount { expected, actual } => rpc_error(
            RpcErrorCode::InvalidArgs,
            message,
            true,
            Some(json!({
                "actualBandCount": actual,
                "expectedBandCount": expected,
            })),
        ),
        CoreError::InvalidPeqBands { reason } => rpc_error(
            RpcErrorCode::InvalidArgs,
            message,
            true,
            Some(json!({ "reason": reason })),
        ),
        CoreError::HidCommandCollision { expected, actual } => rpc_error(
            RpcErrorCode::ProtocolError,
            message,
            true,
            Some(json!({
                "expectedCmd": format!("0x{expected:02X}"),
                "actualCmd": format!("0x{actual:02X}"),
            })),
        ),
        CoreError::ReadbackVerificationFailed {
            field,
            expected,
            actual,
        } => rpc_error(
            RpcErrorCode::ProtocolError,
            message,
            true,
            Some(json!({
                "field": field,
                "expected": expected,
                "actual": actual,
            })),
        ),
        CoreError::StaleGeneration { expected, current } => rpc_error(
            RpcErrorCode::TransportIo,
            message,
            true,
            Some(json!({
                "expectedGeneration": expected,
                "currentGeneration": current,
            })),
        ),
        CoreError::BleResponseTimeout {
            operation,
            timeout_ms,
        } => rpc_error(
            RpcErrorCode::TransportIo,
            message,
            true,
            Some(json!({
                "reason": "ble_timeout",
                "channel": "ble",
                "operation": operation,
                "timeoutMs": timeout_ms,
            })),
        ),
        CoreError::Transport(_) => {
            let details = transport_channel.map(|channel| {
                json!({
                    "reason": "transport_io",
                    "channel": channel.as_str(),
                })
            });
            rpc_error(RpcErrorCode::TransportIo, message, true, details)
        }
        CoreError::Ota(inner) => map_ota_error(inner),
        CoreError::Protocol(
            ProtocolError::InvalidParameter { .. }
            | ProtocolError::PositivePreGainForbidden { .. }
            | ProtocolError::NonFiniteValue { .. }
            | ProtocolError::DangerousActionUnconfirmed { .. },
        ) => rpc_error(RpcErrorCode::InvalidArgs, message, true, None),
        CoreError::Protocol(_) => rpc_error(RpcErrorCode::ProtocolError, message, true, None),
    }
}

fn map_unsupported_capability(
    message: String,
    feature: &'static str,
    required: FirmwareTrack,
    current: FirmwareTrack,
) -> RpcErrorObject {
    let details = if feature == "hid_debug_only" {
        json!({
            "reason": "hid_debug_requires_usb",
            "feature": "debug_ram_snapshot",
            "requiredTrack": required,
            "currentTrack": current,
        })
    } else if feature.starts_with("lr_reverse_temporary")
        && (feature.contains("纯 BLE") || feature.contains("USB HID"))
    {
        json!({
            "reason": "lr_reverse_temporary_requires_usb",
            "feature": "lr_reverse_temporary",
            "requiredTrack": required,
            "currentTrack": current,
        })
    } else if feature == "lr_reverse_persistent" {
        json!({
            "reason": "lr_reverse_persistent",
            "feature": "lr_reverse_persistent",
            "requiredTrack": required,
            "currentTrack": current,
        })
    } else {
        json!({
            "feature": feature,
            "requiredTrack": required,
            "currentTrack": current,
        })
    };
    RpcErrorObject {
        code: RpcErrorCode::UnsupportedCapability,
        message,
        recoverable: true,
        details: Some(details),
    }
}

pub(super) fn map_ota_error(err: OtaError) -> RpcErrorObject {
    match err {
        OtaError::InvalidFotImage(fot) => map_fot_error(&fot),
        OtaError::Transport(inner) => RpcErrorObject {
            code: RpcErrorCode::TransportIo,
            message: inner.to_string(),
            recoverable: true,
            details: None,
        },
        OtaError::Protocol(inner) => RpcErrorObject {
            code: RpcErrorCode::ProtocolError,
            message: inner.to_string(),
            recoverable: true,
            details: None,
        },
        OtaError::Machine(inner) => RpcErrorObject {
            code: RpcErrorCode::ProtocolError,
            message: inner.to_string(),
            recoverable: true,
            details: None,
        },
        other => RpcErrorObject {
            code: RpcErrorCode::OtaPreflightFailed,
            message: other.to_string(),
            recoverable: true,
            details: None,
        },
    }
}

fn map_fot_error(err: &FotError) -> RpcErrorObject {
    let details = match err {
        FotError::MislabeledQualcommImage { size } => Some(json!({
            "errataRef": "E-10",
            "actualSizeBytes": size,
            "expectedSizeBytes": mm3a_fot::FOT_SIZE,
        })),
        FotError::InvalidSize { actual, expected } => Some(json!({
            "actualSizeBytes": actual,
            "expectedSizeBytes": expected,
        })),
        _ => None,
    };
    RpcErrorObject {
        code: RpcErrorCode::FotValidationFailed,
        message: err.to_string(),
        recoverable: false,
        details,
    }
}
