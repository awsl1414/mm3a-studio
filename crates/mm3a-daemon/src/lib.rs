//! MOONDROP MM3A 本地单拥有者守护进程（`mm3a-daemon`）。
//!
//! 严格对齐 `api/daemon-rpc/rpc.schema.json`（`schemaVersion: "1.0.0"`）与
//! `api/cli-json/error-codes.schema.json`，提供跨平台 NDJSON JSON-RPC 2.0 服务
//! （Linux/macOS Unix Domain Socket `0600`、Windows Named Pipe）、单拥有者串行调度、
//! 乐观并发 `expectedRevision` 校验、安全护栏拦截与 `events.subscribe` 实时事件广播。

pub mod client;
pub mod discovery;
pub mod protocol;
pub mod runtime;
pub mod server;
#[cfg(windows)]
mod server_windows;

pub use client::{
    DEFAULT_CLIENT_CALL_TIMEOUT, DEFAULT_CLIENT_CONNECT_TIMEOUT, DEFAULT_CLIENT_PING_TIMEOUT,
    DaemonClient, DaemonRpcBackend, MAX_BUFFERED_EVENTS,
};
pub use discovery::{
    DEFAULT_NATIVE_BLE_SCAN_TIMEOUT, HidHealthQuarantine, NativeDiscoverySource,
    clear_hid_health_quarantine, is_any_hid_health_quarantined, refresh_native_transports,
    refresh_transports_with_source,
};
pub use protocol::{
    DAEMON_NAME, DAEMON_RPC_SCHEMA_VERSION, DAEMON_VERSION, DEFAULT_EVENT_CHANNEL_CAPACITY,
    DaemonConfig, DaemonError, DaemonHealth, DaemonStatus, EventTopic, MAX_CLIENT_NAME_CHARS,
    MAX_NDJSON_LINE_BYTES, MAX_REQUEST_ID_CHARS, OtaSessionStatus, RequestId, RpcErrorCode,
    RpcErrorObject, RpcEvent, RpcMethod, RpcRequest, RpcResponse, ServerFrame,
    UNATTRIBUTED_ERROR_REQUEST_ID, VolumeCommandRpcParams, default_daemon_endpoint,
    resolve_shared_storage_paths,
};
pub use runtime::{DEFAULT_INITIAL_DISCOVERY_BARRIER_TIMEOUT, DaemonRuntime, map_core_error};
pub use server::{
    DEFAULT_SERVER_WRITE_TIMEOUT, DaemonServer, serve_ndjson_stream,
    serve_ndjson_stream_with_write_timeout,
};

#[cfg(test)]
mod tests {
    use mm3a_protocol::FirmwareTrack;
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn health_and_version_match_workspace_contract() {
        let runtime = DaemonRuntime::new(DaemonConfig::default());
        let health = runtime.health();
        assert_eq!(health.name, "mm3a-daemon");
        assert_eq!(health.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(health.schema_version, "1.0.0");
        assert!(health.ready);
        assert_eq!(health.revision, 0);
        assert_ne!(health.endpoint, "");

        let status = runtime.status();
        assert_eq!(status.active_track, FirmwareTrack::Stock125);
        assert_eq!(runtime.bump_revision(), 1);
        assert_eq!(runtime.current_revision(), 1);
    }

    #[tokio::test]
    async fn dispatches_ping_health_and_status_over_ndjson() {
        let runtime = DaemonRuntime::new(DaemonConfig::default());

        let ping_line = r#"{"schemaVersion":"1.0.0","kind":"request","id":1,"method":"daemon.ping","clientName":"mm3a-cli","params":{}}"#;
        let ping_rsp = runtime.handle_ndjson_line_async(ping_line).await;
        assert!(ping_rsp.ok);
        assert_eq!(ping_rsp.id, RequestId::Integer(1));
        assert_eq!(ping_rsp.result.unwrap()["pong"], Value::Bool(true));

        let health_line = r#"{"schemaVersion":"1.0.0","kind":"request","id":"h1","method":"daemon.health","params":{}}"#;
        let health_rsp = runtime.handle_ndjson_line_async(health_line).await;
        assert!(health_rsp.ok);
        assert_eq!(health_rsp.result.unwrap()["ready"], Value::Bool(true));

        let status_line = r#"{"schemaVersion":"1.0.0","kind":"request","id":3,"method":"daemon.status","params":{}}"#;
        let status_rsp = runtime.handle_ndjson_line_async(status_line).await;
        assert!(status_rsp.ok);
        assert_eq!(
            status_rsp.result.unwrap()["name"],
            Value::String("mm3a-daemon".to_owned())
        );
    }

    #[tokio::test]
    async fn rejects_stale_expected_revision_and_forbidden_wired_ota_methods() {
        let runtime = DaemonRuntime::new(DaemonConfig::default());
        runtime.bump_revision();

        let stale_req = RpcRequest {
            schema_version: DAEMON_RPC_SCHEMA_VERSION.to_owned(),
            kind: "request".to_owned(),
            id: RequestId::Integer(9),
            method: RpcMethod::DaemonPing,
            client_name: Some("studio-main".to_owned()),
            expected_revision: Some(0),
            params: json!({}),
        };
        let rsp = runtime.dispatch_request(&stale_req);
        assert!(!rsp.ok);
        assert_eq!(rsp.error.unwrap().code, RpcErrorCode::InvalidArgs);

        // 严禁解析不存在的有线刷机方法（如 ota.usb_hid_0x3a / ota.msc_0xf0）。
        let forbidden = r#"{"schemaVersion":"1.0.0","kind":"request","id":10,"method":"ota.usb_hid_0x3a","params":{}}"#;
        let forbidden_rsp = runtime.handle_ndjson_line_async(forbidden).await;
        assert!(!forbidden_rsp.ok);
        assert_eq!(forbidden_rsp.id, RequestId::Integer(10));
        assert_eq!(forbidden_rsp.error.unwrap().code, RpcErrorCode::InvalidArgs);
    }

    #[test]
    fn all_contract_methods_serialize_cleanly() {
        let samples = [
            (RpcMethod::DaemonPing, "daemon.ping"),
            (RpcMethod::DaemonStatus, "daemon.status"),
            (RpcMethod::DeviceReadVuTelemetry, "device.read_vu_telemetry"),
            (RpcMethod::DeviceReadPeqBands, "device.read_peq_bands"),
            (RpcMethod::DeviceSetLrBalance, "device.set_lr_balance"),
            (RpcMethod::DeviceSetMonoDownmix, "device.set_mono_downmix"),
            (RpcMethod::DeviceSetBtGameMode, "device.set_bt_game_mode"),
            (RpcMethod::DeviceBtEnterPairing, "device.bt_enter_pairing"),
            (RpcMethod::DeviceBtClearPdl, "device.bt_clear_pdl"),
            (
                RpcMethod::DeviceSetMultipointLabs,
                "device.set_multipoint_labs",
            ),
            (
                RpcMethod::DeviceClearBtPairAndPowerOff,
                "device.clear_bt_pair_and_power_off",
            ),
            (RpcMethod::PeqApplyBands, "peq.apply_bands"),
            (RpcMethod::PeqSolveAutoEq, "peq.solve_autoeq"),
            (RpcMethod::PeqImportApo, "peq.import_apo"),
            (RpcMethod::PeqExportApo, "peq.export_apo"),
            (RpcMethod::DebugAcmI2cRead, "debug.acm_i2c_read"),
            (RpcMethod::DebugAcmI2cWrite, "debug.acm_i2c_write"),
            (RpcMethod::DebugRamSnapshot, "debug.ram_snapshot"),
            (RpcMethod::EventsSubscribe, "events.subscribe"),
            (RpcMethod::EventsUnsubscribe, "events.unsubscribe"),
        ];
        for (method, expected) in samples {
            assert_eq!(method.as_str(), expected);
            let encoded = serde_json::to_string(&method).unwrap();
            assert_eq!(encoded, format!("\"{expected}\""));
            let decoded: RpcMethod = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, method);
        }
    }
}
