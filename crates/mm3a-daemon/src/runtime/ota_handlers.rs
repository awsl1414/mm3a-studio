//! BLE `FF15` 安全 OTA 预检、会话互斥守卫、后台刷写与进度广播处理器。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use mm3a_core::{
    Mm3aController, OtaConfig, OtaPreFlightContext, OtaProgress, validate_ota_preflight,
};
use mm3a_protocol::{DeviceSnapshot, InputSource};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Notify, broadcast, watch};

use crate::protocol::{
    EventTopic, OtaSessionStatus, RequestId, RpcErrorCode, RpcErrorObject, RpcEvent, RpcResponse,
};

use super::DaemonRuntime;
use super::errors::{map_core_error, map_ota_error};
use super::helpers::{default_bt_source, parse_params, serialize_ok};

impl DaemonRuntime {
    pub(super) async fn check_ota_transport_preflight(&self) -> Result<(), RpcErrorObject> {
        let (hid_connected, ble_connected) = self.controller.transport_status().await;
        if hid_connected {
            return Err(RpcErrorObject {
                code: RpcErrorCode::OtaPreflightFailed,
                message: "OTA 预检失败：检测到 USB HID 仍处于连接状态，无线刷写前必须拔掉 USB-C 数据线（ADR-005）"
                    .to_owned(),
                recoverable: true,
                details: Some(json!({
                    "reason": "usb_still_connected",
                    "hidConnected": true,
                    "bleConnected": ble_connected,
                })),
            });
        }
        if !ble_connected {
            return Err(RpcErrorObject {
                code: RpcErrorCode::OtaPreflightFailed,
                message: "OTA 预检失败：BLE 连接不可用，无法执行无线 FF15 OTA 刷写".to_owned(),
                recoverable: true,
                details: Some(json!({
                    "reason": "ble_not_connected",
                    "hidConnected": false,
                    "bleConnected": false,
                })),
            });
        }
        Ok(())
    }

    async fn load_and_validate_ota_fot_blocking(
        parsed: OtaParams,
    ) -> Result<
        (
            Vec<u8>,
            mm3a_fot::FotInspection,
            OtaPreFlightContext,
            OtaConfig,
        ),
        RpcErrorObject,
    > {
        let fot_path = parsed.fot_path.clone();
        let (ctx, cfg) = parsed.into_core_args();
        tokio::task::spawn_blocking(move || {
            let fot_bytes = std::fs::read(&fot_path).map_err(|err| RpcErrorObject {
                code: RpcErrorCode::FotValidationFailed,
                message: format!("读取 .fot 文件 `{}` 失败：{err}", fot_path.display()),
                recoverable: true,
                details: None,
            })?;
            let inspection =
                validate_ota_preflight(&fot_bytes, &ctx, &cfg).map_err(map_ota_error)?;
            Ok((fot_bytes, inspection, ctx, cfg))
        })
        .await
        .map_err(|err| RpcErrorObject {
            code: RpcErrorCode::InternalError,
            message: format!("异步读取与预检 OTA 固件任务异常：{err}"),
            recoverable: true,
            details: None,
        })?
    }

    pub(super) async fn handle_ota_preflight(
        &self,
        id: RequestId,
        rev: u64,
        params: &Value,
    ) -> RpcResponse {
        let parsed: OtaParams = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        if let Err(err) = self.check_ota_transport_preflight().await {
            return RpcResponse::err(id, rev, err);
        }
        match Self::load_and_validate_ota_fot_blocking(parsed).await {
            Ok((_, inspection, _, _)) => RpcResponse::ok(
                id,
                rev,
                json!({
                    "valid": true,
                    "inspection": inspection,
                }),
            ),
            Err(err) => RpcResponse::err(id, rev, err),
        }
    }

    pub(super) async fn handle_ota_start(&self, id: RequestId, params: &Value) -> RpcResponse {
        let rev = self.current_revision();
        let parsed: OtaParams = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        if self.is_shutting_down() {
            return RpcResponse::err(
                id,
                rev,
                RpcErrorObject {
                    code: RpcErrorCode::OtaPreflightFailed,
                    message: "守护进程正在优雅退出，拒绝启动新的 BLE FF15 OTA 刷写会话".to_owned(),
                    recoverable: true,
                    details: Some(json!({ "reason": "daemon_shutting_down" })),
                },
            );
        }
        // 单次持锁原子预占 in_progress=true，消除并发两次 ota.start 的 TOCTOU 竞态；
        // 后续任意前置检查失败或刷写任务结束/异常取消均经 RAII Drop 在 disconnect_ble() 之后释放。
        let Some(in_progress_guard) =
            OtaInProgressGuard::try_acquire(&self.ota_status, &self.ota_idle_notify)
        else {
            return RpcResponse::err(
                id,
                rev,
                RpcErrorObject {
                    code: RpcErrorCode::OtaPreflightFailed,
                    message: "已有正在进行中的 BLE FF15 OTA 刷写会话，禁止并发刷写".to_owned(),
                    recoverable: true,
                    details: Some(json!({ "reason": "ota_already_in_progress" })),
                },
            );
        };
        if self.is_shutting_down() {
            drop(in_progress_guard);
            return RpcResponse::err(
                id,
                rev,
                RpcErrorObject {
                    code: RpcErrorCode::OtaPreflightFailed,
                    message: "守护进程正在优雅退出，拒绝启动新的 BLE FF15 OTA 刷写会话".to_owned(),
                    recoverable: true,
                    details: Some(json!({ "reason": "daemon_shutting_down" })),
                },
            );
        }
        if let Err(err) = self.check_ota_transport_preflight().await {
            return RpcResponse::err(id, rev, err);
        }
        let (fot_bytes, _, ctx, cfg) = match Self::load_and_validate_ota_fot_blocking(parsed).await
        {
            Ok(validated) => validated,
            Err(err) => return RpcResponse::err(id, rev, err),
        };

        let (progress_tx, progress_rx) = watch::channel(OtaProgress::default());
        {
            let mut st = self
                .ota_status
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.progress = Some(OtaProgress::default());
            st.last_error = None;
        }

        let start_rev = self.bump_revision();
        spawn_ota_progress_watcher(
            progress_rx,
            Arc::clone(&self.ota_status),
            self.event_tx.clone(),
            Arc::clone(&self.revision),
        );
        spawn_ota_flash_task(
            Arc::clone(&self.controller),
            Arc::clone(&self.ota_status),
            Arc::clone(&self.last_snapshot),
            self.event_tx.clone(),
            Arc::clone(&self.revision),
            fot_bytes,
            ctx,
            cfg,
            progress_tx,
            in_progress_guard,
        );

        RpcResponse::ok(
            id,
            start_rev,
            json!({
                "started": true,
                "totalBlocks": mm3a_fot::FOT_BLOCKS,
            }),
        )
    }

    pub(super) fn handle_ota_status(&self, id: RequestId, rev: u64) -> RpcResponse {
        let snapshot = self
            .ota_status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        serialize_ok(id, rev, snapshot)
    }
}

fn bump_atomic_revision(revision: &AtomicU64) -> u64 {
    revision.fetch_add(1, Ordering::SeqCst) + 1
}

fn spawn_ota_progress_watcher(
    mut progress_rx: watch::Receiver<OtaProgress>,
    ota_status: Arc<Mutex<OtaSessionStatus>>,
    event_tx: broadcast::Sender<RpcEvent>,
    revision: Arc<AtomicU64>,
) {
    tokio::spawn(async move {
        while progress_rx.changed().await.is_ok() {
            let latest = progress_rx.borrow().clone();
            if let Ok(payload) = serde_json::to_value(&latest) {
                let rev = bump_atomic_revision(&revision);
                let _ = event_tx.send(RpcEvent::new(EventTopic::OtaProgress, rev, payload));
            }
            ota_status
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .progress = Some(latest);
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_ota_flash_task(
    controller: Arc<Mm3aController>,
    ota_status: Arc<Mutex<OtaSessionStatus>>,
    last_snapshot: Arc<Mutex<Option<DeviceSnapshot>>>,
    event_tx: broadcast::Sender<RpcEvent>,
    revision: Arc<AtomicU64>,
    fot_bytes: Vec<u8>,
    ctx: OtaPreFlightContext,
    cfg: OtaConfig,
    progress_tx: watch::Sender<OtaProgress>,
    in_progress_guard: OtaInProgressGuard,
) {
    tokio::spawn(async move {
        let outcome = controller
            .flash_fot_ble(&fot_bytes, ctx, &cfg, Some(progress_tx))
            .await;
        let disconnected_after_ota = if outcome.is_ok() {
            // OTA 刷写完成后设备即将重启至新固件轨道，显式断开并卸载旧 BLE 句柄触发干净重连复探。
            // 维持 `in_progress_guard` 直至断开完成，彻底杜绝排队写请求在终块提交后抢锁发帧。
            controller.disconnect_ble().await;
            true
        } else {
            // 若 OTA 因 BLE 写入超时或链路断连失败，立即清理失效句柄以解除占用并允许重连。
            let _ = controller.prune_disconnected_ble().await;
            let (has_hid, has_ble) = controller.transport_status().await;
            !has_hid && !has_ble
        };
        if disconnected_after_ota {
            *last_snapshot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        }
        let mut st = ota_status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let disconnect_reason = match outcome {
            Ok(report) => {
                st.last_report = Some(report);
                st.last_error = None;
                Some("ota_completed_reboot")
            }
            Err(err) => {
                let rpc_err = map_core_error(err);
                if let Ok(payload) = serde_json::to_value(&rpc_err) {
                    let rev = bump_atomic_revision(&revision);
                    let _ = event_tx.send(RpcEvent::new(EventTopic::DaemonWarning, rev, payload));
                }
                st.last_error = Some(rpc_err);
                disconnected_after_ota.then_some("ota_failed_disconnected")
            }
        };
        st.in_progress = false;
        drop(st);
        in_progress_guard.finish();

        if let Some(reason) = disconnect_reason {
            let rev = bump_atomic_revision(&revision);
            let _ = event_tx.send(RpcEvent::new(
                EventTopic::DeviceConnectionChanged,
                rev,
                json!({
                    "connected": false,
                    "hidConnected": false,
                    "bleConnected": false,
                    "reason": reason,
                }),
            ));
        }
    });
}

struct OtaInProgressGuard {
    status: Arc<Mutex<OtaSessionStatus>>,
    idle_notify: Arc<Notify>,
    armed: bool,
}

impl OtaInProgressGuard {
    fn try_acquire(
        status: &Arc<Mutex<OtaSessionStatus>>,
        idle_notify: &Arc<Notify>,
    ) -> Option<Self> {
        let mut st = status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if st.in_progress {
            return None;
        }
        st.in_progress = true;
        drop(st);
        Some(Self {
            status: Arc::clone(status),
            idle_notify: Arc::clone(idle_notify),
            armed: true,
        })
    }

    fn finish(mut self) {
        self.armed = false;
        self.idle_notify.notify_waiters();
    }
}

impl Drop for OtaInProgressGuard {
    fn drop(&mut self) {
        if self.armed {
            let mut st = self
                .status
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.in_progress = false;
            drop(st);
            self.idle_notify.notify_waiters();
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OtaParams {
    fot_path: PathBuf,
    #[serde(default = "default_bt_source")]
    current_source: InputSource,
    usb_cable_disconnected: bool,
    ac_power_stable: bool,
    #[serde(default)]
    receipt_path: Option<PathBuf>,
    #[serde(default)]
    token: Option<u32>,
    #[serde(default)]
    post_commit_hold_ms: Option<u64>,
    #[serde(default)]
    packet_pacing_ms: Option<u64>,
    #[serde(default)]
    ack_timeout_ms: Option<u64>,
    #[serde(default)]
    chunk_size: Option<usize>,
}

impl OtaParams {
    fn into_core_args(self) -> (OtaPreFlightContext, OtaConfig) {
        let mut cfg = OtaConfig::default();
        if let Some(t) = self.token {
            cfg.token = t;
        }
        if let Some(hold) = self.post_commit_hold_ms {
            cfg.post_commit_hold_ms = hold;
        }
        if let Some(pacing) = self.packet_pacing_ms {
            cfg.packet_pacing_ms = pacing;
        }
        if let Some(ack_tmo) = self.ack_timeout_ms {
            cfg.ack_timeout_ms = ack_tmo;
        }
        if let Some(chunk) = self.chunk_size {
            cfg.chunk_size = chunk;
        }
        let ctx = OtaPreFlightContext {
            current_source: self.current_source,
            usb_cable_disconnected: self.usb_cable_disconnected,
            ac_power_stable: self.ac_power_stable,
            receipt_path: self.receipt_path,
        };
        (ctx, cfg)
    }
}
