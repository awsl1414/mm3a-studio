//! 后端路由与原子健康缓存（零热路径 `daemon.ping().await`）：
//! 通过 `daemon_reachable: AtomicBool` 实现纳秒级热路径路由，仅由后台连接循环与显式刷新维护可达状态，
//! 并在守护进程 RPC 发生连接/IO 故障时立即清零并透明回退至进程内单拥有者 `Mm3aController`。

use std::sync::Arc;
#[cfg(desktop)]
use std::sync::atomic::Ordering;

use mm3a_core::Mm3aController;
#[cfg(desktop)]
use mm3a_daemon::{DaemonError, DaemonRpcBackend, RpcMethod};
#[cfg(desktop)]
use serde_json::{Value, json};

#[cfg(desktop)]
use crate::error::CommandError;
use crate::snapshot::StudioState;

pub(crate) enum ActiveBackend {
    #[cfg(desktop)]
    Daemon(DaemonRpcBackend),
    Controller(Arc<Mm3aController>),
    Preview,
    None,
}

#[cfg(desktop)]
pub(crate) fn is_daemon_transport_failure(err: &DaemonError) -> bool {
    matches!(err, DaemonError::Io(_) | DaemonError::ConnectionClosed)
}

impl StudioState {
    pub(crate) async fn release_controller_transports(&self) {
        self.reset_consecutive_ble_timeouts();
        if let Some(ctrl) = &self.controller {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if has_hid {
                ctrl.detach_hid().await;
            }
            if has_ble {
                ctrl.detach_ble().await;
            }
        }
    }

    /// 统一后端路由优先级（热路径 0 冗余 `daemon.ping().await`）：
    /// 1. 手动开发预览激活时保持预览隔离；
    /// 2. `dev-debug` 内存 Mock 激活时路由至 Mock 控制器；
    /// 3. 桌面端存在 `daemon_backend` 时直接读取原子 `daemon_reachable`：
    ///    - `true` -> 直接路由 `ActiveBackend::Daemon`；
    ///    - `false` -> 若进程内 `Mm3aController` 已挂载真实传输则回退进程内控制器；
    ///      若无进程内控制器（纯守护进程模式）仍返回 `ActiveBackend::Daemon` 以保留 `DAEMON_UNAVAILABLE` 语义；
    /// 4. 进程内控制器存在但当前未挂载任何真实传输时返回 `None`，统一交由 Fail-Closed 离线门控报 `DEVICE_NOT_FOUND`。
    pub(crate) async fn resolve_active_backend(&self) -> ActiveBackend {
        if self.is_preview_active() {
            return ActiveBackend::Preview;
        }
        #[cfg(feature = "dev-debug")]
        if let Some(mock_ctrl) = self.dev_debug.mock_controller() {
            let (has_hid, has_ble) = mock_ctrl.transport_status().await;
            if has_hid || has_ble {
                return ActiveBackend::Controller(mock_ctrl);
            }
            return ActiveBackend::None;
        }
        #[cfg(desktop)]
        if let Some(daemon) = &self.daemon_backend {
            if self.daemon_reachable.load(Ordering::Acquire) {
                return ActiveBackend::Daemon(daemon.clone());
            }
            if let Some(ctrl) = &self.controller {
                let (has_hid, has_ble) = ctrl.transport_status().await;
                if has_hid || has_ble {
                    return ActiveBackend::Controller(Arc::clone(ctrl));
                }
                return ActiveBackend::None;
            }
            return ActiveBackend::Daemon(daemon.clone());
        }
        if let Some(ctrl) = &self.controller {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if has_hid || has_ble {
                return ActiveBackend::Controller(Arc::clone(ctrl));
            }
            return ActiveBackend::None;
        }
        ActiveBackend::None
    }

    /// 守护进程 RPC 失败时的统一故障降级处理：
    /// 若为传输/连接失效，立即清除 `daemon_reachable` 缓存；若进程内控制器已挂载真实传输则返回回退句柄。
    #[cfg(desktop)]
    pub(crate) async fn fallback_on_daemon_error(
        &self,
        err: &DaemonError,
    ) -> Option<Arc<Mm3aController>> {
        if !is_daemon_transport_failure(err) {
            return None;
        }
        self.daemon_reachable.store(false, Ordering::Release);
        if let Some(ctrl) = &self.controller {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if has_hid || has_ble {
                return Some(Arc::clone(ctrl));
            }
        }
        None
    }

    /// 显式探测守护进程健康度并刷新 `daemon_reachable`（仅供刷新循环与 OTA 预检使用，禁入滑块热路径）。
    #[cfg(desktop)]
    pub(crate) async fn probe_daemon_reachable(&self, daemon: &DaemonRpcBackend) -> bool {
        let reachable = daemon.ping().await.is_ok();
        self.daemon_reachable.store(reachable, Ordering::Release);
        if reachable {
            self.release_controller_transports().await;
        }
        reachable
    }
}

/// 严格提取守护进程 RPC 响应中的必填 `u8` 字段；缺失或类型错误时 Fail-Closed 返回 `ProtocolError`。
#[cfg(desktop)]
pub(crate) fn require_daemon_rpc_u8(
    res: &Value,
    method: &'static str,
    field: &'static str,
) -> Result<u8, CommandError> {
    res.get(field)
        .and_then(Value::as_u64)
        .and_then(|v| u8::try_from(v).ok())
        .ok_or_else(|| {
            CommandError::protocol_error(
                format!("守护进程 `{method}` 响应缺少合法 u8 字段 `{field}`"),
                Some(json!({
                    "reason": "daemon_rpc_protocol_error",
                    "method": method,
                    "field": field,
                })),
            )
        })
}

/// 严格提取守护进程 RPC 响应中的必填 `u16` 字段；缺失或类型错误时 Fail-Closed 返回 `ProtocolError`。
#[cfg(desktop)]
pub(crate) fn require_daemon_rpc_u16(
    res: &Value,
    method: &'static str,
    field: &'static str,
) -> Result<u16, CommandError> {
    res.get(field)
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok())
        .ok_or_else(|| {
            CommandError::protocol_error(
                format!("守护进程 `{method}` 响应缺少合法 u16 字段 `{field}`"),
                Some(json!({
                    "reason": "daemon_rpc_protocol_error",
                    "method": method,
                    "field": field,
                })),
            )
        })
}

/// 严格提取守护进程 RPC 响应中的必填有限 `f32` 字段；缺失、非数字或非有限数时 Fail-Closed 返回 `ProtocolError`。
#[cfg(desktop)]
pub(crate) fn require_daemon_rpc_f32(
    res: &Value,
    method: &'static str,
    field: &'static str,
) -> Result<f32, CommandError> {
    #[allow(clippy::cast_possible_truncation)]
    res.get(field)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .ok_or_else(|| {
            CommandError::protocol_error(
                format!("守护进程 `{method}` 响应缺少合法 f32 字段 `{field}`"),
                Some(json!({
                    "reason": "daemon_rpc_protocol_error",
                    "method": method,
                    "field": field,
                })),
            )
        })
}

/// 严格提取守护进程 RPC 响应中的必填 `bool` 字段；缺失或类型错误时 Fail-Closed 返回 `ProtocolError`。
#[cfg(desktop)]
pub(crate) fn require_daemon_rpc_bool(
    res: &Value,
    method: &'static str,
    field: &'static str,
) -> Result<bool, CommandError> {
    res.get(field).and_then(Value::as_bool).ok_or_else(|| {
        CommandError::protocol_error(
            format!("守护进程 `{method}` 响应缺少合法 bool 字段 `{field}`"),
            Some(json!({
                "reason": "daemon_rpc_protocol_error",
                "method": method,
                "field": field,
            })),
        )
    })
}

/// 经 `device.list` RPC 查询守护进程真实传输链路连接态，返回 `(hid_connected, ble_connected)`。
#[cfg(desktop)]
pub(crate) async fn query_daemon_transport_status(
    daemon: &DaemonRpcBackend,
) -> Result<(bool, bool), CommandError> {
    let (_, val) = daemon
        .call_value(RpcMethod::DeviceList, json!({}), None)
        .await?;
    let devices = val.get("devices").and_then(Value::as_array);
    let hid_connected = devices.is_some_and(|list| {
        list.iter()
            .any(|dev| dev.get("hidConnected").and_then(Value::as_bool) == Some(true))
    });
    let ble_connected = devices.is_some_and(|list| {
        list.iter()
            .any(|dev| dev.get("bleConnected").and_then(Value::as_bool) == Some(true))
    });
    Ok((hid_connected, ble_connected))
}
