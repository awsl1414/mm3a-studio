//! 单拥有者守护进程核心运行时：全方法路由、乐观并发 `expectedRevision` 校验、
//! 安全护栏映射与 `tokio::sync::broadcast` 实时事件推送。

mod debug_handlers;
mod device_handlers;
mod dispatch;
mod errors;
mod helpers;
mod ota_handlers;
mod peq_handlers;
mod session;
mod settings_handlers;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mm3a_core::{AutomationEngine, CoreError, Mm3aController, SceneRule, apply_scene_action};
use mm3a_protocol::DeviceSnapshot;
use serde_json::{Value, json};
use tokio::sync::{Mutex as AsyncMutex, Notify, broadcast, watch};

use crate::protocol::{
    DAEMON_NAME, DAEMON_RPC_SCHEMA_VERSION, DAEMON_VERSION, DEFAULT_EVENT_CHANNEL_CAPACITY,
    DaemonConfig, DaemonHealth, DaemonStatus, EventTopic, OtaSessionStatus, RequestId,
    RpcErrorCode, RpcErrorObject, RpcEvent, RpcRequest, RpcResponse, current_unix_ms,
};

pub use errors::map_core_error;
pub(crate) use helpers::parse_event_topics;

/// 守护进程冷启动首轮异步设备发现完成前，硬件 RPC 的有界等待超时上限。
pub const DEFAULT_INITIAL_DISCOVERY_BARRIER_TIMEOUT: Duration = Duration::from_secs(4);

/// 单拥有者守护进程核心状态容器。
///
/// 持有唯一的 [`Mm3aController`] 实例、单调递增 `revision`、`broadcast::Sender<RpcEvent>`
/// 与后台 OTA 会话状态，所有并发客户端请求经控制器串行队列有序执行。
pub struct DaemonRuntime {
    pub(super) config: DaemonConfig,
    pub(super) controller: Arc<Mm3aController>,
    pub(super) revision: Arc<AtomicU64>,
    pub(super) started_at_ms: u64,
    pub(super) event_tx: broadcast::Sender<RpcEvent>,
    pub(super) ota_status: Arc<Mutex<OtaSessionStatus>>,
    pub(super) ota_idle_notify: Arc<Notify>,
    pub(super) shutting_down: AtomicBool,
    pub(super) automation: Mutex<AutomationEngine>,
    /// 最近一次实机读回成功的状态快照，仅用于在瞬时读回失败时保留真实来源/版本基线。
    pub(super) last_snapshot: Arc<Mutex<Option<DeviceSnapshot>>>,
    /// 串行化全部写请求（含 `expectedRevision` 校验、硬件写入与 `bump_revision()`），彻底消除并发写竞态。
    pub(super) write_lock: AsyncMutex<()>,
    /// 启动期首轮异步设备发现完成信号（`true` 表示已完成或无需等待）。
    pub(super) initial_discovery_done: watch::Receiver<bool>,
    /// 硬件 RPC 等待首轮异步发现完成的有界超时上限。
    pub(super) initial_discovery_barrier_timeout: Duration,
}

impl std::fmt::Debug for DaemonRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonRuntime")
            .field("config", &self.config)
            .field("controller", &self.controller)
            .field("revision", &self.current_revision())
            .field("started_at_ms", &self.started_at_ms)
            .finish_non_exhaustive()
    }
}

impl DaemonRuntime {
    /// 创建保守初始化的守护进程运行时（默认未连接设备且假定 `Stock125`）。
    pub fn new(config: DaemonConfig) -> Self {
        let controller = Arc::new(Mm3aController::new(None, None));
        Self::with_controller(config, controller)
    }

    pub fn with_controller(config: DaemonConfig, controller: Arc<Mm3aController>) -> Self {
        let (event_tx, _) = broadcast::channel(DEFAULT_EVENT_CHANNEL_CAPACITY);
        let (_initial_tx, initial_discovery_done) = watch::channel(true);
        Self {
            config,
            controller,
            revision: Arc::new(AtomicU64::new(0)),
            started_at_ms: current_unix_ms(),
            event_tx,
            ota_status: Arc::new(Mutex::new(OtaSessionStatus::default())),
            ota_idle_notify: Arc::new(Notify::new()),
            shutting_down: AtomicBool::new(false),
            automation: Mutex::new(AutomationEngine::new(Vec::new())),
            last_snapshot: Arc::new(Mutex::new(None)),
            write_lock: AsyncMutex::new(()),
            initial_discovery_done,
            initial_discovery_barrier_timeout: DEFAULT_INITIAL_DISCOVERY_BARRIER_TIMEOUT,
        }
    }

    /// 绑定冷启动首轮异步设备发现的完成信号，使硬件 RPC 在尚无传输句柄时可做有界等待，
    /// 同时保持 `daemon.ping`/`daemon.health`/`daemon.status`/`events.subscribe` 零阻塞响应。
    #[must_use]
    pub fn with_initial_discovery_barrier(
        mut self,
        initial_discovery_done: watch::Receiver<bool>,
    ) -> Self {
        self.initial_discovery_done = initial_discovery_done;
        self
    }

    /// 覆盖首轮异步发现屏障超时（主要用于离线单测快速验证超时边界）。
    #[must_use]
    pub const fn with_initial_discovery_barrier_timeout(mut self, timeout: Duration) -> Self {
        self.initial_discovery_barrier_timeout = timeout;
        self
    }

    /// 若首轮异步硬件发现尚未完成且当前尚未挂载任何传输句柄，等待其完成或达到有界上限。
    pub(super) async fn wait_for_initial_discovery_if_pending(&self) {
        if *self.initial_discovery_done.borrow() {
            return;
        }
        let (has_hid, has_ble) = self.controller.transport_status().await;
        if has_hid || has_ble {
            return;
        }
        let mut rx = self.initial_discovery_done.clone();
        let _ = tokio::time::timeout(
            self.initial_discovery_barrier_timeout,
            rx.wait_for(|done| *done),
        )
        .await;
    }

    pub fn config(&self) -> &DaemonConfig {
        &self.config
    }

    pub fn controller(&self) -> &Arc<Mm3aController> {
        &self.controller
    }

    pub fn is_ota_in_progress(&self) -> bool {
        self.ota_status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .in_progress
    }

    /// 标记守护进程进入优雅退出流程，阻断新启动的 OTA 会话避免与退出排水竞态。
    pub fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }

    /// 若当前存在进行中的 BLE `FF15` OTA（含 5 秒 `post_commit_hold` 保连期），
    /// 在不超过 `max_wait` 的有界时间内等待其安全收敛至非活跃态；
    /// 空闲时立即返回 `true`，超时仍未结束则返回 `false`。
    pub async fn wait_for_ota_idle(&self, max_wait: Duration) -> bool {
        if !self.is_ota_in_progress() {
            return true;
        }
        let deadline = tokio::time::Instant::now() + max_wait;
        loop {
            let notified = self.ota_idle_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if !self.is_ota_in_progress() {
                return true;
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return !self.is_ota_in_progress();
            }
        }
    }

    pub fn current_revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    pub fn bump_revision(&self) -> u64 {
        self.revision.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// 在设备断连、关机或 OTA 刷写重启后清除陈旧的快照缓存，避免跨会话污染后续回退快照。
    pub fn clear_last_snapshot(&self) {
        *self
            .last_snapshot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    /// 订阅守护进程实时事件广播流。
    pub fn subscribe_events(&self) -> broadcast::Receiver<RpcEvent> {
        self.event_tx.subscribe()
    }

    /// 向所有订阅客户端广播一条结构化事件。
    pub fn publish_event(&self, topic: EventTopic, revision: u64, payload: Value) {
        let _ = self.event_tx.send(RpcEvent::new(topic, revision, payload));
    }

    /// 替换守护进程内置的场景自动触发规则集。
    pub fn set_automation_rules(&self, rules: Vec<SceneRule>) {
        self.automation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .set_rules(rules);
    }

    /// 评估前台进程并按需通过单拥有者控制器执行命中场景动作，同时广播 `automation.rule_triggered`。
    pub async fn evaluate_foreground_process(
        &self,
        process_name: &str,
    ) -> Result<Option<mm3a_core::SceneAction>, CoreError> {
        if self.is_ota_in_progress() {
            return Err(CoreError::invalid_input(
                "ota_in_progress_blocked",
                "BLE FF15 OTA 刷写或保连期间禁止自动场景切换（ADR-005）",
            ));
        }
        let action = {
            let mut engine = self
                .automation
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            engine.evaluate_foreground_process(process_name)
        };
        if let Some(ref act) = action {
            let _write_guard = self.write_lock.lock().await;
            if self.is_ota_in_progress() {
                return Err(CoreError::invalid_input(
                    "ota_in_progress_blocked",
                    "BLE FF15 OTA 刷写或保连期间禁止自动场景切换（ADR-005）",
                ));
            }
            apply_scene_action(&self.controller, act).await?;
            let rev = self.bump_revision();
            if let Ok(payload) = serde_json::to_value(act) {
                self.publish_event(EventTopic::AutomationRuleTriggered, rev, payload);
            }
        }
        Ok(action)
    }

    pub fn health(&self) -> DaemonHealth {
        DaemonHealth {
            name: DAEMON_NAME.to_owned(),
            version: DAEMON_VERSION.to_owned(),
            schema_version: DAEMON_RPC_SCHEMA_VERSION.to_owned(),
            ready: true,
            revision: self.current_revision(),
            endpoint: self.config.endpoint.display().to_string(),
        }
    }

    pub fn status(&self) -> DaemonStatus {
        let now = current_unix_ms();
        DaemonStatus {
            name: DAEMON_NAME.to_owned(),
            version: DAEMON_VERSION.to_owned(),
            schema_version: DAEMON_RPC_SCHEMA_VERSION.to_owned(),
            revision: self.current_revision(),
            uptime_ms: now.saturating_sub(self.started_at_ms),
            active_track: self.controller.track(),
            endpoint: self.config.endpoint.display().to_string(),
        }
    }

    /// 同步分发（供纯内存诊断调用，支持 `daemon.ping`/`daemon.health`/`daemon.status`）。
    pub fn dispatch_request(&self, request: &RpcRequest) -> RpcResponse {
        dispatch::dispatch_sync(self, request)
    }

    /// 异步解析单行 NDJSON 并分发至全部 39 项 RPC 方法；解析或安全拦截失败时返回结构化错误响应。
    pub async fn handle_ndjson_line_async(&self, line: &str) -> RpcResponse {
        let rev = self.current_revision();
        let raw_val: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(err) => {
                return RpcResponse::err(
                    RequestId::unattributed_error(),
                    rev,
                    RpcErrorObject {
                        code: RpcErrorCode::ProtocolError,
                        message: format!("无效的 JSON-RPC 请求帧：{err}"),
                        recoverable: false,
                        details: None,
                    },
                );
            }
        };

        let extracted_id = raw_val
            .get("id")
            .and_then(|v| serde_json::from_value::<RequestId>(v.clone()).ok())
            .filter(RequestId::is_valid)
            .unwrap_or_else(RequestId::unattributed_error);

        // 显式识别并永久拒绝任何未登记方法或尝试触碰 HID 0x3A / MSC 0xF0 的非法方法名。
        let req: RpcRequest = match serde_json::from_value(raw_val) {
            Ok(r) => r,
            Err(err) => {
                return RpcResponse::err(
                    extracted_id,
                    rev,
                    RpcErrorObject {
                        code: RpcErrorCode::InvalidArgs,
                        message: format!("非法或未登记的 RPC 请求方法/参数：{err}"),
                        recoverable: false,
                        details: Some(json!({ "reason": "unknown_or_forbidden_method" })),
                    },
                );
            }
        };

        self.dispatch_request_async(&req).await
    }

    /// 异步分发全部 `api/daemon-rpc/rpc.schema.json` 方法。
    ///
    /// 所有写方法均在 `write_lock` 持锁期内原子完成「读当前 revision → 校验 `expectedRevision` → 执行控制器写入 → `bump_revision()`」。
    pub async fn dispatch_request_async(&self, request: &RpcRequest) -> RpcResponse {
        dispatch::dispatch_async(self, request).await
    }
}
