//! Tauri Command 强类型结构化错误模型（对齐 `api/cli-json/error-codes.schema.json`）。
//!
//! 所有错误均附带机器可读 `details.reason` 与结构化上下文字段，前端据此实时按当前语言渲染，
//! `message` 保留作为日志记录与未覆盖分支的技术兜底。

use mm3a_community::CommunityError;
use mm3a_core::{CoreError, OtaError};
#[cfg(desktop)]
use mm3a_daemon::{DaemonError, RpcErrorCode};
use mm3a_fot::FotError;
use mm3a_protocol::{FirmwareTrack, ProtocolError};
use mm3a_storage::StorageError;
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
    OtaInProgressBlocked,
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

    pub fn ota_in_progress_blocked(action: &'static str) -> Self {
        Self {
            code: ErrorCode::OtaInProgressBlocked,
            message: format!(
                "音箱正在无线蓝牙刷写固件期间禁止执行 `{action}`（ADR-005），请等待刷写与保连期完成后再重试"
            ),
            recoverable: true,
            details: Some(json!({
                "reason": "ota_in_progress_blocked",
                "action": action,
                "adr": "ADR-005",
            })),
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

    pub fn protocol_error(message: impl Into<String>, details: Option<Value>) -> Self {
        Self {
            code: ErrorCode::ProtocolError,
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

    #[cfg(any(not(desktop), test))]
    pub fn unsupported_platform_capability(
        feature: &'static str,
        reason: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: ErrorCode::UnsupportedCapability,
            message: message.into(),
            recoverable: true,
            details: Some(json!({
                "reason": reason,
                "feature": feature,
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

#[cfg(desktop)]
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

/// 将 `mm3a-core` 上报的固件能力描述规范化为前端 `m.errors.features` 英文键，杜绝 `en-US` 漏出中文。
pub fn normalize_core_feature_key(feature: &str) -> &'static str {
    let trimmed = feature.trim();
    match trimmed {
        "input_source_switch" => return "input_source_switch",
        "lr_reverse" => return "lr_reverse",
        "lr_reverse_temporary" => return "lr_reverse_temporary",
        "auto_sleep" => return "auto_sleep",
        "led_rgb_dimming" => return "led_rgb_dimming",
        "lr_balance" => return "lr_balance",
        "mono_downmix" => return "mono_downmix",
        "boot_default_input" => return "boot_default_input",
        "bt_advanced_ctrl" => return "bt_advanced_ctrl",
        "bt_multipoint_labs" => return "bt_multipoint_labs",
        "acm_i2c_debug" => return "acm_i2c_debug",
        "hid_debug_only" | "debug_ram_snapshot" => return "debug_ram_snapshot",
        "master_volume" => return "master_volume",
        "vu_telemetry" => return "vu_telemetry",
        "ldac_hires" => return "ldac_hires",
        "native_file_picker" => return "native_file_picker",
        _ => {}
    }

    if trimmed.starts_with("lr_reverse_temporary") {
        return "lr_reverse_temporary";
    }
    if trimmed.contains("开机") || trimmed.contains("0x29") || trimmed.contains("BOOT_CONFIG") {
        "boot_default_input"
    } else if trimmed.contains("输入源") || trimmed.contains("0x2D") || trimmed.contains("F23") {
        "input_source_switch"
    } else if (trimmed.contains("左右") && trimmed.contains("互换"))
        || trimmed.contains("0x30")
        || trimmed.contains("F30")
    {
        "lr_reverse"
    } else if trimmed.contains("休眠") || trimmed.contains("0x39") {
        "auto_sleep"
    } else if trimmed.contains("WS2812B") || trimmed.contains("RGB") || trimmed.contains("0x25") {
        "led_rgb_dimming"
    } else if trimmed.contains("平衡") {
        "lr_balance"
    } else if trimmed.contains("单声道") || trimmed.contains("下混") {
        "mono_downmix"
    } else if trimmed.contains("一拖二")
        || trimmed.contains("Multipoint")
        || trimmed.contains("op 0x0E")
    {
        "bt_multipoint_labs"
    } else if trimmed.contains("配对")
        || trimmed.contains("PDL")
        || trimmed.contains("游戏模式")
        || trimmed.contains("0x3C")
    {
        "bt_advanced_ctrl"
    } else if trimmed.contains("I2C") || trimmed.contains("ACM8625S") {
        "acm_i2c_debug"
    } else if trimmed.contains("RAM") || trimmed.contains("快照") {
        "debug_ram_snapshot"
    } else if trimmed.contains("主音量") || trimmed.contains("0x24") {
        "master_volume"
    } else if trimmed.contains("VU") || trimmed.contains("遥测") || trimmed.contains("0x3B") {
        "vu_telemetry"
    } else if trimmed.contains("LDAC") || trimmed.contains("F16") {
        "ldac_hires"
    } else {
        "firmware_feature"
    }
}

#[cfg(desktop)]
impl From<DaemonError> for CommandError {
    fn from(err: DaemonError) -> Self {
        match err {
            DaemonError::Rpc {
                code,
                mut message,
                recoverable,
                mut details,
            } => {
                if code == RpcErrorCode::UnsupportedCapability
                    && let Some(Value::Object(ref mut map)) = details
                {
                    let is_hid_debug_only = map
                        .get("reason")
                        .and_then(Value::as_str)
                        .is_some_and(|r| r == "hid_debug_requires_usb")
                        || map
                            .get("feature")
                            .and_then(Value::as_str)
                            .is_some_and(|f| f == "hid_debug_only");
                    if let Some(raw_feature) = map.get("feature").and_then(Value::as_str) {
                        let normalized = normalize_core_feature_key(raw_feature);
                        map.insert("feature".to_owned(), Value::String(normalized.to_owned()));
                    }
                    if is_hid_debug_only {
                        map.insert(
                            "reason".to_owned(),
                            Value::String("hid_debug_requires_usb".to_owned()),
                        );
                        if message.contains("hid_debug_only") || message.contains("需要固件轨道")
                        {
                            "免拆调试功能（HID 0x3E / ACM8625S I2C）需要 USB-C 有线连接，纯蓝牙模式下不可用"
                                .clone_into(&mut message);
                        }
                    } else {
                        map.entry("reason".to_owned())
                            .or_insert_with(|| Value::String("unsupported_capability".to_owned()));
                    }
                }
                Self {
                    code: code.into(),
                    message,
                    recoverable,
                    details,
                }
            }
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
    #[allow(clippy::too_many_lines)]
    fn from(err: CommunityError) -> Self {
        let message = err.to_string();
        match err {
            CommunityError::AuthRequired { .. }
            | CommunityError::Unauthorized { .. }
            | CommunityError::RefreshTokenChanged => Self::invalid_args(
                message,
                Some(json!({ "reason": "community_auth_required" })),
            ),
            CommunityError::PhonePasswordUnsupported => Self::invalid_args(
                message,
                Some(json!({ "reason": "community_phone_password_unsupported" })),
            ),
            CommunityError::InvalidAuthInput { field, reason } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "community_invalid_args",
                    "field": field,
                    "detail": reason,
                })),
            ),
            CommunityError::InvalidCommunityPeq { .. }
            | CommunityError::InvalidPathSegment { .. }
            | CommunityError::InvalidFrequencyResponse { .. } => {
                Self::invalid_args(message, Some(json!({ "reason": "community_invalid_args" })))
            }
            CommunityError::Timeout { endpoint } | CommunityError::Transport { endpoint, .. } => {
                Self::transport_io(
                    message,
                    Some(json!({
                        "reason": "community_network_error",
                        "endpoint": endpoint,
                    })),
                )
            }
            CommunityError::RateLimited {
                endpoint,
                retry_after_secs,
                ..
            } => Self::transport_io(
                message,
                Some(json!({
                    "reason": "community_rate_limited",
                    "endpoint": endpoint,
                    "status": 429,
                    "retryAfterSecs": retry_after_secs,
                })),
            ),
            CommunityError::ServerError {
                endpoint, status, ..
            } => Self::transport_io(
                message,
                Some(json!({
                    "reason": "community_server_error",
                    "endpoint": endpoint,
                    "status": status,
                })),
            ),
            CommunityError::NotFound { endpoint, .. } => Self::with_details(
                ErrorCode::ProtocolError,
                message,
                json!({
                    "reason": "community_not_found",
                    "endpoint": endpoint,
                    "status": 404,
                }),
            ),
            CommunityError::Forbidden { endpoint, .. } => Self::with_details(
                ErrorCode::ProtocolError,
                message,
                json!({
                    "reason": "community_forbidden",
                    "endpoint": endpoint,
                    "status": 403,
                }),
            ),
            CommunityError::HttpStatus {
                endpoint, status, ..
            } => Self::with_details(
                ErrorCode::ProtocolError,
                message,
                json!({
                    "reason": "community_http_status",
                    "endpoint": endpoint,
                    "status": status,
                }),
            ),
            CommunityError::Decode { endpoint, .. } => Self::with_details(
                ErrorCode::ProtocolError,
                message,
                json!({
                    "reason": "community_decode_error",
                    "endpoint": endpoint,
                }),
            ),
            CommunityError::ApiError { endpoint, code, .. } => {
                let (err_code, reason) = map_community_api_code(code);
                Self::with_details(
                    err_code,
                    message,
                    json!({
                        "reason": reason,
                        "endpoint": endpoint,
                        "apiCode": code,
                    }),
                )
            }
            CommunityError::CredentialStore { .. }
            | CommunityError::CredentialStoreUnavailable { .. }
            | CommunityError::ClientBuild { .. }
            | CommunityError::SchemaSerialization { .. } => Self::internal(message),
        }
    }
}

const fn map_community_api_code(code: i64) -> (ErrorCode, &'static str) {
    match code {
        1001 => (ErrorCode::InvalidArgs, "community_invalid_credentials"),
        1002 => (ErrorCode::InvalidArgs, "community_username_exists"),
        1003 => (ErrorCode::InvalidArgs, "community_email_exists"),
        1005 => (ErrorCode::InvalidArgs, "community_account_disabled"),
        1007 => (ErrorCode::InvalidArgs, "community_code_expired"),
        1008 => (ErrorCode::InvalidArgs, "community_code_invalid"),
        6001 => (ErrorCode::InvalidArgs, "community_account_not_found"),
        6002 => (ErrorCode::InvalidArgs, "community_phone_not_bound"),
        6004 | 6005 => (ErrorCode::InvalidArgs, "community_auth_required"),
        _ => (ErrorCode::ProtocolError, "community_api_error"),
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
            OtaError::UsbCableStillConnected => Self {
                code: ErrorCode::OtaPreflightFailed,
                message: err.to_string(),
                recoverable: true,
                details: Some(json!({ "reason": "usb_still_connected" })),
            },
            OtaError::NotInBluetoothMode { actual } => Self {
                code: ErrorCode::OtaPreflightFailed,
                message: err.to_string(),
                recoverable: true,
                details: Some(json!({
                    "reason": "not_in_bluetooth_mode",
                    "actualSource": actual,
                })),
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
        if err.is_acm_i2c_nack() {
            return Self::transport_io(message, Some(json!({ "reason": "acm8625s_i2c_nack" })));
        }
        if err.is_ble_guard_non_bt_rejected() {
            return Self::transport_io(
                message,
                Some(json!({
                    "reason": "ble_guard_non_bt_rejected",
                    "attErrorCode": "0x08",
                })),
            );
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
            } => {
                if feature.starts_with("lr_reverse_temporary")
                    && (feature.contains("纯 BLE") || feature.contains("USB HID"))
                {
                    Self::with_details(
                        ErrorCode::UnsupportedCapability,
                        message,
                        json!({
                            "reason": "lr_reverse_temporary_requires_usb",
                            "feature": "lr_reverse_temporary",
                            "requiredTrack": required,
                            "currentTrack": current,
                        }),
                    )
                } else if feature == "hid_debug_only" {
                    Self::with_details(
                        ErrorCode::UnsupportedCapability,
                        "免拆调试功能（HID 0x3E / ACM8625S I2C）需要 USB-C 有线连接，纯蓝牙模式下不可用",
                        json!({
                            "reason": "hid_debug_requires_usb",
                            "feature": "debug_ram_snapshot",
                            "requiredTrack": required,
                            "currentTrack": current,
                        }),
                    )
                } else {
                    Self::unsupported_capability(
                        normalize_core_feature_key(feature),
                        required,
                        current,
                    )
                }
            }
            CoreError::InvalidPeqBandCount { expected, actual } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "peq_band_count_invalid",
                    "actualCount": actual,
                    "expectedCount": expected,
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

impl From<StorageError> for CommandError {
    #[allow(clippy::too_many_lines)]
    fn from(err: StorageError) -> Self {
        let message = err.to_string();
        let storage_code = err.code().as_str();
        match err {
            StorageError::BlobTooLarge { actual, max } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "storage_blob_too_large",
                    "storageCode": storage_code,
                    "actualBytes": actual,
                    "maxBytes": max,
                })),
            ),
            StorageError::InvalidMime { reason } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "storage_invalid_mime",
                    "storageCode": storage_code,
                    "detail": reason,
                })),
            ),
            StorageError::SecretLeakBlocked { rule } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "storage_secret_leak_blocked",
                    "storageCode": storage_code,
                    "rule": rule,
                })),
            ),
            StorageError::NotFound { entity, key } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "storage_not_found",
                    "storageCode": storage_code,
                    "entity": entity,
                    "key": key,
                })),
            ),
            StorageError::InvalidInput { field, reason } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "storage_invalid_input",
                    "storageCode": storage_code,
                    "field": field,
                    "detail": reason,
                })),
            ),
            StorageError::UnsupportedSchemaVersion { found, supported } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "storage_unsupported_schema",
                    "storageCode": storage_code,
                    "foundVersion": found,
                    "supportedVersion": supported,
                })),
            ),
            StorageError::Serialization { context, .. } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "storage_serialization_failed",
                    "storageCode": storage_code,
                    "context": context,
                })),
            ),
            StorageError::UnsafePath { reason } => Self::invalid_args(
                message,
                Some(json!({
                    "reason": "storage_path_unsafe",
                    "storageCode": storage_code,
                    "detail": reason,
                })),
            ),
            StorageError::Busy { attempts, .. } => Self::with_details(
                ErrorCode::InternalError,
                message,
                json!({
                    "reason": "storage_busy",
                    "storageCode": storage_code,
                    "attempts": attempts,
                }),
            ),
            StorageError::CorruptDatabase { .. } | StorageError::MigrationFailed { .. } => {
                Self::with_details(
                    ErrorCode::InternalError,
                    message,
                    json!({
                        "reason": "storage_corrupt",
                        "storageCode": storage_code,
                    }),
                )
            }
            StorageError::Io { .. }
            | StorageError::MissingBaseDirectory { .. }
            | StorageError::Sqlite { .. }
            | StorageError::LockPoisoned { .. } => Self::with_details(
                ErrorCode::InternalError,
                message,
                json!({
                    "reason": "storage_io",
                    "storageCode": storage_code,
                }),
            ),
        }
    }
}
