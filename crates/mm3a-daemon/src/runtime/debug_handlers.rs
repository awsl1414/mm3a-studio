//! `v2-debug` 诊断代理、环形事件日志、RAM 读取与 ACM8625S I2C 调试 RPC 处理器。

use mm3a_core::{AcmI2cReadRequest, AcmI2cWriteRequest, RamSnapshotRegion};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::protocol::{RequestId, RpcResponse};

use super::DaemonRuntime;
use super::errors::map_core_error;
use super::helpers::{bytes_to_hex, parse_params, serialize_ok};

impl DaemonRuntime {
    pub(super) async fn handle_debug_agent_status(&self, id: RequestId) -> RpcResponse {
        match self.controller.debug_agent_status().await {
            Ok(status) => serialize_ok(id, self.current_revision(), status),
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_debug_agent_arm(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            armed: bool,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self.controller.debug_agent_arm(parsed.armed).await {
            Ok(status) => {
                let rev = self.bump_revision();
                serialize_ok(id, rev, status)
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_debug_ring_log(&self, id: RequestId) -> RpcResponse {
        match self.controller.debug_agent_ring_log().await {
            Ok(ring) => {
                let decoded_events: Vec<Value> = ring
                    .chronological_entries()
                    .into_iter()
                    .map(|(slot, raw, evt)| {
                        json!({
                            "slot": slot,
                            "rawByte": raw,
                            "rawHex": format!("0x{raw:02X}"),
                            "category": evt.category(),
                            "name": evt.code_name(),
                            "event": evt,
                        })
                    })
                    .collect();
                RpcResponse::ok(
                    id,
                    self.current_revision(),
                    json!({
                        "head": ring.head,
                        "entries": ring.entries,
                        "entriesHex": bytes_to_hex(&ring.entries),
                        "decodedEvents": decoded_events,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_debug_ram_peek(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            addr: u32,
            len: u8,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self
            .controller
            .debug_agent_ram_peek(parsed.addr, parsed.len)
            .await
        {
            Ok(bytes) => RpcResponse::ok(
                id,
                self.current_revision(),
                json!({
                    "addr": parsed.addr,
                    "addrHex": format!("0x{:08X}", parsed.addr),
                    "len": bytes.len(),
                    "data": bytes,
                    "rawHex": bytes_to_hex(&bytes),
                }),
            ),
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_debug_acm_i2c_read(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        let req: AcmI2cReadRequest = match parse_params(params) {
            Ok(r) => r,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self.controller.debug_acm_i2c_read(req).await {
            Ok(res) => serialize_ok(id, self.current_revision(), res),
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_debug_acm_i2c_write(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        let req: AcmI2cWriteRequest = match parse_params(params) {
            Ok(r) => r,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self.controller.debug_acm_i2c_write(&req).await {
            Ok(res) => {
                let rev = self.bump_revision();
                serialize_ok(id, rev, res)
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_debug_ram_snapshot(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize, Default)]
        struct Params {
            #[serde(default)]
            regions: Vec<RamSnapshotRegion>,
        }
        let parsed: Params = if params.is_null() {
            Params::default()
        } else {
            match parse_params(params) {
                Ok(p) => p,
                Err(err) => return RpcResponse::err(id, self.current_revision(), err),
            }
        };
        match self.controller.debug_ram_snapshot(&parsed.regions).await {
            Ok(res) => serialize_ok(id, self.current_revision(), res),
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }
}
