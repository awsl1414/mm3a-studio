use mm3a_community::CommunityError;
use serde_json::json;

use super::{CommandError, ErrorCode};

pub(super) fn map_community_auth_or_input(
    err: &CommunityError,
    message: &str,
) -> Option<CommandError> {
    let msg = message.to_owned();
    match err {
        CommunityError::AuthRequired { .. }
        | CommunityError::Unauthorized { .. }
        | CommunityError::RefreshTokenChanged => Some(CommandError::invalid_args(
            msg,
            Some(json!({ "reason": "community_auth_required" })),
        )),
        CommunityError::PhonePasswordUnsupported => Some(CommandError::invalid_args(
            msg,
            Some(json!({ "reason": "community_phone_password_unsupported" })),
        )),
        CommunityError::InvalidAuthInput { field, reason } => Some(CommandError::invalid_args(
            msg,
            Some(json!({
                "reason": "community_invalid_args",
                "field": field,
                "detail": reason,
            })),
        )),
        CommunityError::InvalidCommunityPeq { .. }
        | CommunityError::InvalidPathSegment { .. }
        | CommunityError::InvalidFrequencyResponse { .. } => Some(CommandError::invalid_args(
            msg,
            Some(json!({ "reason": "community_invalid_args" })),
        )),
        _ => None,
    }
}

pub(super) fn map_community_http_or_internal(err: CommunityError, message: String) -> CommandError {
    match err {
        CommunityError::Timeout { endpoint } | CommunityError::Transport { endpoint, .. } => {
            CommandError::transport_io(
                message,
                Some(json!({ "reason": "community_network_error", "endpoint": endpoint })),
            )
        }
        CommunityError::RateLimited {
            endpoint,
            retry_after_secs,
            ..
        } => CommandError::transport_io(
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
        } => CommandError::transport_io(
            message,
            Some(
                json!({ "reason": "community_server_error", "endpoint": endpoint, "status": status }),
            ),
        ),
        CommunityError::NotFound { endpoint, .. } => CommandError::with_details(
            ErrorCode::ProtocolError,
            message,
            json!({ "reason": "community_not_found", "endpoint": endpoint, "status": 404 }),
        ),
        CommunityError::Forbidden { endpoint, .. } => CommandError::with_details(
            ErrorCode::ProtocolError,
            message,
            json!({ "reason": "community_forbidden", "endpoint": endpoint, "status": 403 }),
        ),
        CommunityError::HttpStatus {
            endpoint, status, ..
        } => CommandError::with_details(
            ErrorCode::ProtocolError,
            message,
            json!({ "reason": "community_http_status", "endpoint": endpoint, "status": status }),
        ),
        CommunityError::Decode { endpoint, .. } => CommandError::with_details(
            ErrorCode::ProtocolError,
            message,
            json!({ "reason": "community_decode_error", "endpoint": endpoint }),
        ),
        CommunityError::ApiError { endpoint, code, .. } => {
            let (err_code, reason) = map_community_api_code(code);
            CommandError::with_details(
                err_code,
                message,
                json!({ "reason": reason, "endpoint": endpoint, "apiCode": code }),
            )
        }
        _ => CommandError::internal(message),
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
