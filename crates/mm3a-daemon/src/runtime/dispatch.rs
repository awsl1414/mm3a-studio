//! RPC 请求信封校验、写锁串行化分发与读写路由矩阵。

use serde_json::json;

use crate::protocol::{
    DAEMON_NAME, DAEMON_RPC_SCHEMA_VERSION, DAEMON_VERSION, MAX_CLIENT_NAME_CHARS,
    MAX_REQUEST_ID_CHARS, RequestId, RpcErrorCode, RpcErrorObject, RpcMethod, RpcRequest,
    RpcResponse,
};

use super::DaemonRuntime;
use super::helpers::{parse_event_topics, serialize_ok};

pub(super) fn dispatch_sync(runtime: &DaemonRuntime, request: &RpcRequest) -> RpcResponse {
    if let Some(err_rsp) = validate_request_envelope(runtime, request) {
        return err_rsp;
    }
    let rev = runtime.current_revision();
    match request.method {
        RpcMethod::DaemonPing => RpcResponse::ok(
            request.id.clone(),
            rev,
            json!({
                "pong": true,
                "name": DAEMON_NAME,
                "version": DAEMON_VERSION,
            }),
        ),
        RpcMethod::DaemonHealth => serialize_ok(request.id.clone(), rev, runtime.health()),
        RpcMethod::DaemonStatus => serialize_ok(request.id.clone(), rev, runtime.status()),
        other => RpcResponse::err(
            request.id.clone(),
            rev,
            RpcErrorObject {
                code: RpcErrorCode::UnsupportedCapability,
                message: format!(
                    "RPC 方法 `{}` 需在异步运行时经 dispatch_request_async 调用",
                    other.as_str()
                ),
                recoverable: true,
                details: Some(json!({ "method": other.as_str() })),
            },
        ),
    }
}

pub(super) async fn dispatch_async(runtime: &DaemonRuntime, request: &RpcRequest) -> RpcResponse {
    if let Some(err_rsp) = validate_request_header(runtime, request) {
        return err_rsp;
    }
    let id = request.id.clone();

    if is_mutating_method(request.method) {
        if let Some(err_rsp) = reject_if_ota_active(runtime, request) {
            return err_rsp;
        }
        runtime.wait_for_initial_discovery_if_pending().await;
        let _write_guard = runtime.write_lock.lock().await;
        if let Some(err_rsp) = reject_if_ota_active(runtime, request) {
            return err_rsp;
        }
        if let Some(err_rsp) = validate_expected_revision(runtime, request) {
            return err_rsp;
        }
        return dispatch_mutating(runtime, id, request).await;
    }

    if is_readonly_hardware_method(request.method) {
        if let Some(err_rsp) = reject_if_ota_active(runtime, request) {
            return err_rsp;
        }
        runtime.wait_for_initial_discovery_if_pending().await;
    } else if request.method == RpcMethod::DeviceList {
        runtime.wait_for_initial_discovery_if_pending().await;
    }
    if let Some(err_rsp) = validate_expected_revision(runtime, request) {
        return err_rsp;
    }
    let rev = runtime.current_revision();
    dispatch_readonly(runtime, id, rev, request).await
}

async fn dispatch_mutating(
    runtime: &DaemonRuntime,
    id: RequestId,
    request: &RpcRequest,
) -> RpcResponse {
    match request.method {
        RpcMethod::DeviceProbe => runtime.handle_device_probe(id).await,
        RpcMethod::DeviceSetInputSource => {
            runtime.handle_set_input_source(id, &request.params).await
        }
        RpcMethod::DeviceSetMasterVolume => {
            runtime.handle_set_master_volume(id, &request.params).await
        }
        RpcMethod::DeviceApplyVolumeCommand => {
            runtime
                .handle_apply_volume_command(id, &request.params)
                .await
        }
        RpcMethod::DeviceSetMute => runtime.handle_set_mute(id, &request.params).await,
        RpcMethod::DeviceSetEqPreset => runtime.handle_set_eq_preset(id, &request.params).await,
        RpcMethod::DeviceApplyPeqBands | RpcMethod::PeqApplyBands => {
            runtime.handle_apply_peq_bands(id, &request.params).await
        }
        RpcMethod::DeviceSetPreGain => runtime.handle_set_pre_gain(id, &request.params).await,
        RpcMethod::DeviceStepPreGain => runtime.handle_step_pre_gain(id, &request.params).await,
        RpcMethod::DeviceSetLrReverse => runtime.handle_set_lr_reverse(id, &request.params).await,
        RpcMethod::DeviceSetLrBalance => runtime.handle_set_lr_balance(id, &request.params).await,
        RpcMethod::DeviceSetMonoDownmix => {
            runtime.handle_set_mono_downmix(id, &request.params).await
        }
        RpcMethod::DeviceSetAutoSleep => runtime.handle_set_auto_sleep(id, &request.params).await,
        RpcMethod::DeviceSetOffTimer => runtime.handle_set_off_timer(id, &request.params).await,
        RpcMethod::DeviceSetLedConfig => runtime.handle_set_led_config(id, &request.params).await,
        RpcMethod::DeviceSetBootConfig => runtime.handle_set_boot_config(id, &request.params).await,
        RpcMethod::DeviceSetPromptTone => runtime.handle_set_prompt_tone(id, &request.params).await,
        RpcMethod::DeviceSetLdac => runtime.handle_set_ldac(id, &request.params).await,
        RpcMethod::DeviceSetBtGameMode => {
            runtime.handle_set_bt_game_mode(id, &request.params).await
        }
        RpcMethod::DeviceBtEnterPairing => runtime.handle_bt_enter_pairing(id).await,
        RpcMethod::DeviceBtClearPdl => runtime.handle_bt_clear_pdl(id).await,
        RpcMethod::DeviceSetMultipointLabs => {
            runtime
                .handle_set_multipoint_labs(id, &request.params)
                .await
        }
        RpcMethod::DevicePowerOff => runtime.handle_power_off(id).await,
        RpcMethod::DeviceClearBtPairAndPowerOff => {
            runtime
                .handle_clear_bt_pair_and_power_off(id, &request.params)
                .await
        }
        RpcMethod::OtaStart => runtime.handle_ota_start(id, &request.params).await,
        RpcMethod::DebugAgentArm => runtime.handle_debug_agent_arm(id, &request.params).await,
        RpcMethod::DebugAcmI2cWrite => {
            runtime
                .handle_debug_acm_i2c_write(id, &request.params)
                .await
        }
        _ => routing_mismatch(id, runtime.current_revision()),
    }
}

async fn dispatch_readonly(
    runtime: &DaemonRuntime,
    id: RequestId,
    rev: u64,
    request: &RpcRequest,
) -> RpcResponse {
    match request.method {
        RpcMethod::DaemonPing => RpcResponse::ok(
            id,
            rev,
            json!({
                "pong": true,
                "name": DAEMON_NAME,
                "version": DAEMON_VERSION,
            }),
        ),
        RpcMethod::DaemonHealth => serialize_ok(id, rev, runtime.health()),
        RpcMethod::DaemonStatus => serialize_ok(id, rev, runtime.status()),
        RpcMethod::DeviceList => runtime.handle_device_list(id, rev).await,
        RpcMethod::DeviceSnapshot => runtime.handle_device_snapshot(id, rev).await,
        RpcMethod::DeviceReadVuTelemetry => runtime.handle_read_vu(id, rev).await,
        RpcMethod::DeviceReadPeqBands => runtime.handle_read_peq_bands(id, rev).await,
        RpcMethod::PeqSolveAutoEq => runtime.handle_solve_autoeq(id, rev, &request.params).await,
        RpcMethod::PeqImportApo => runtime.handle_import_apo(id, rev, &request.params).await,
        RpcMethod::PeqExportApo => runtime.handle_export_apo(id, rev, &request.params),
        RpcMethod::OtaPreflight => runtime.handle_ota_preflight(id, rev, &request.params).await,
        RpcMethod::OtaStatus => runtime.handle_ota_status(id, rev),
        RpcMethod::DebugAgentStatus => runtime.handle_debug_agent_status(id).await,
        RpcMethod::DebugRingLog => runtime.handle_debug_ring_log(id).await,
        RpcMethod::DebugRamPeek => runtime.handle_debug_ram_peek(id, &request.params).await,
        RpcMethod::DebugAcmI2cRead => runtime.handle_debug_acm_i2c_read(id, &request.params).await,
        RpcMethod::DebugRamSnapshot => runtime.handle_debug_ram_snapshot(id, &request.params).await,
        RpcMethod::EventsSubscribe => {
            let topics = match parse_event_topics(&request.params) {
                Ok(t) => t,
                Err(err) => return RpcResponse::err(id, rev, err),
            };
            RpcResponse::ok(id, rev, json!({ "subscribed": true, "topics": topics }))
        }
        RpcMethod::EventsUnsubscribe => {
            let topics = match parse_event_topics(&request.params) {
                Ok(t) => t,
                Err(err) => return RpcResponse::err(id, rev, err),
            };
            RpcResponse::ok(id, rev, json!({ "unsubscribed": true, "topics": topics }))
        }
        _ => routing_mismatch(id, rev),
    }
}

fn routing_mismatch(id: RequestId, rev: u64) -> RpcResponse {
    RpcResponse::err(
        id,
        rev,
        RpcErrorObject {
            code: RpcErrorCode::InternalError,
            message: "内部路由分类不一致".to_owned(),
            recoverable: false,
            details: None,
        },
    )
}

fn reject_if_ota_active(runtime: &DaemonRuntime, request: &RpcRequest) -> Option<RpcResponse> {
    if request.method == RpcMethod::OtaStart || !runtime.is_ota_in_progress() {
        return None;
    }
    let rev = runtime.current_revision();
    Some(RpcResponse::err(
        request.id.clone(),
        rev,
        RpcErrorObject {
            code: RpcErrorCode::OtaPreflightFailed,
            message: format!(
                "音箱正在无线蓝牙刷写固件期间禁止执行 `{}`（ADR-005），请等待刷写与保连期完成后再重试",
                request.method.as_str()
            ),
            recoverable: true,
            details: Some(json!({
                "reason": "ota_in_progress_blocked",
                "action": request.method.as_str(),
                "adr": "ADR-005",
            })),
        },
    ))
}

fn validate_request_envelope(runtime: &DaemonRuntime, request: &RpcRequest) -> Option<RpcResponse> {
    validate_request_header(runtime, request)
        .or_else(|| validate_expected_revision(runtime, request))
}

fn validate_request_header(runtime: &DaemonRuntime, request: &RpcRequest) -> Option<RpcResponse> {
    let rev = runtime.current_revision();
    if !request.id.is_valid() {
        return Some(RpcResponse::err(
            RequestId::unattributed_error(),
            rev,
            RpcErrorObject {
                code: RpcErrorCode::InvalidArgs,
                message: format!(
                    "非法 RequestId：整数须 >= 1，字符串长度须为 1..={MAX_REQUEST_ID_CHARS}"
                ),
                recoverable: false,
                details: None,
            },
        ));
    }
    if request.schema_version != DAEMON_RPC_SCHEMA_VERSION {
        return Some(RpcResponse::err(
            request.id.clone(),
            rev,
            RpcErrorObject {
                code: RpcErrorCode::ProtocolError,
                message: format!(
                    "不支持的 RPC 契约版本 `{}`，预期 `{DAEMON_RPC_SCHEMA_VERSION}`",
                    request.schema_version
                ),
                recoverable: false,
                details: Some(json!({
                    "expectedSchemaVersion": DAEMON_RPC_SCHEMA_VERSION,
                    "actualSchemaVersion": request.schema_version,
                })),
            },
        ));
    }
    if request.kind != "request" {
        return Some(RpcResponse::err(
            request.id.clone(),
            rev,
            RpcErrorObject {
                code: RpcErrorCode::ProtocolError,
                message: format!("非法帧类型 `{}`，仅接受 `request`", request.kind),
                recoverable: false,
                details: None,
            },
        ));
    }
    if let Some(client_name) = request.client_name.as_deref() {
        let len = client_name.chars().count();
        if !(1..=MAX_CLIENT_NAME_CHARS).contains(&len) {
            return Some(RpcResponse::err(
                request.id.clone(),
                rev,
                RpcErrorObject {
                    code: RpcErrorCode::InvalidArgs,
                    message: format!(
                        "非法 clientName：长度须为 1..={MAX_CLIENT_NAME_CHARS}（实际 {len}）"
                    ),
                    recoverable: false,
                    details: None,
                },
            ));
        }
    }
    if !request.params.is_object() {
        return Some(RpcResponse::err(
            request.id.clone(),
            rev,
            RpcErrorObject {
                code: RpcErrorCode::InvalidArgs,
                message: "请求字段 `params` 必须为 JSON 对象".to_owned(),
                recoverable: false,
                details: None,
            },
        ));
    }
    None
}

fn validate_expected_revision(
    runtime: &DaemonRuntime,
    request: &RpcRequest,
) -> Option<RpcResponse> {
    let rev = runtime.current_revision();
    if let Some(expected) = request.expected_revision
        && expected != rev
    {
        return Some(RpcResponse::err(
            request.id.clone(),
            rev,
            RpcErrorObject {
                code: RpcErrorCode::InvalidArgs,
                message: format!("乐观并发版本冲突：预期 revision={expected}，当前为 {rev}"),
                recoverable: true,
                details: Some(json!({
                    "reason": "revision_conflict",
                    "expectedRevision": expected,
                    "currentRevision": rev,
                })),
            },
        ));
    }
    None
}

const fn is_readonly_hardware_method(method: RpcMethod) -> bool {
    matches!(
        method,
        RpcMethod::DeviceSnapshot
            | RpcMethod::DeviceReadVuTelemetry
            | RpcMethod::DeviceReadPeqBands
            | RpcMethod::OtaPreflight
            | RpcMethod::DebugAgentStatus
            | RpcMethod::DebugRingLog
            | RpcMethod::DebugRamPeek
            | RpcMethod::DebugAcmI2cRead
            | RpcMethod::DebugRamSnapshot
    )
}

const fn is_mutating_method(method: RpcMethod) -> bool {
    matches!(
        method,
        RpcMethod::DeviceProbe
            | RpcMethod::DeviceSetInputSource
            | RpcMethod::DeviceSetMasterVolume
            | RpcMethod::DeviceApplyVolumeCommand
            | RpcMethod::DeviceSetMute
            | RpcMethod::DeviceSetEqPreset
            | RpcMethod::DeviceApplyPeqBands
            | RpcMethod::PeqApplyBands
            | RpcMethod::DeviceSetPreGain
            | RpcMethod::DeviceStepPreGain
            | RpcMethod::DeviceSetLrReverse
            | RpcMethod::DeviceSetLrBalance
            | RpcMethod::DeviceSetMonoDownmix
            | RpcMethod::DeviceSetAutoSleep
            | RpcMethod::DeviceSetOffTimer
            | RpcMethod::DeviceSetLedConfig
            | RpcMethod::DeviceSetBootConfig
            | RpcMethod::DeviceSetPromptTone
            | RpcMethod::DeviceSetLdac
            | RpcMethod::DeviceSetBtGameMode
            | RpcMethod::DeviceBtEnterPairing
            | RpcMethod::DeviceBtClearPdl
            | RpcMethod::DeviceSetMultipointLabs
            | RpcMethod::DevicePowerOff
            | RpcMethod::DeviceClearBtPairAndPowerOff
            | RpcMethod::OtaStart
            | RpcMethod::DebugAgentArm
            | RpcMethod::DebugAcmI2cWrite
    )
}
