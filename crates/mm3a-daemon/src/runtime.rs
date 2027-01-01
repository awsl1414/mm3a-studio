//! 单拥有者守护进程核心运行时：全方法路由、乐观并发 `expectedRevision` 校验、
//! 安全护栏映射与 `tokio::sync::broadcast` 实时事件推送。

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, AutomationEngine, ClearBtPairConfirmation, CoreError,
    Mm3aController, OtaConfig, OtaError, OtaPreFlightContext, OtaProgress, PreGainWritePurpose,
    RamSnapshotRegion, SceneRule, apply_scene_action, validate_ota_preflight,
};
use mm3a_fot::FotError;
use mm3a_protocol::constants::{
    AUTOEQ_DEFAULT_MAX_BOOST_DB, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, PEQ_BAND_COUNT,
};
use mm3a_protocol::{
    AutoEqOptions, DeviceSnapshot, EqPreset, FirmwareTrack, FrPoint, InputSource, LedConfig,
    MuteAction, PeqBand, PersistenceMode, ProtocolError, SleepConfig, SwitchFeature,
    TargetCurveProfile, VolumeCommand, gaia, hid, switch_persistence_policy,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Mutex as AsyncMutex, broadcast, watch};

use crate::protocol::{
    DAEMON_NAME, DAEMON_RPC_SCHEMA_VERSION, DAEMON_VERSION, DEFAULT_EVENT_CHANNEL_CAPACITY,
    DaemonConfig, DaemonHealth, DaemonStatus, EventTopic, OtaSessionStatus, RequestId,
    RpcErrorCode, RpcErrorObject, RpcEvent, RpcMethod, RpcRequest, RpcResponse, current_unix_ms,
};

/// 单拥有者守护进程核心状态容器。
///
/// 持有唯一的 [`Mm3aController`] 实例、单调递增 `revision`、`broadcast::Sender<RpcEvent>`
/// 与后台 OTA 会话状态，所有并发客户端请求经控制器串行队列有序执行。
pub struct DaemonRuntime {
    config: DaemonConfig,
    controller: Arc<Mm3aController>,
    revision: AtomicU64,
    started_at_ms: u64,
    event_tx: broadcast::Sender<RpcEvent>,
    ota_status: Arc<Mutex<OtaSessionStatus>>,
    automation: Mutex<AutomationEngine>,
    /// 最近一次实机读回成功的状态快照，仅用于在瞬时读回失败时保留真实来源/版本基线。
    last_snapshot: Mutex<Option<DeviceSnapshot>>,
    /// 串行化全部写请求（含 `expectedRevision` 校验、硬件写入与 `bump_revision()`），彻底消除并发写竞态。
    write_lock: AsyncMutex<()>,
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
        Self {
            config,
            controller,
            revision: AtomicU64::new(0),
            started_at_ms: current_unix_ms(),
            event_tx,
            ota_status: Arc::new(Mutex::new(OtaSessionStatus::default())),
            automation: Mutex::new(AutomationEngine::new(Vec::new())),
            last_snapshot: Mutex::new(None),
            write_lock: AsyncMutex::new(()),
        }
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

    pub fn current_revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    pub fn bump_revision(&self) -> u64 {
        self.revision.fetch_add(1, Ordering::SeqCst) + 1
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
        let action = {
            let mut engine = self
                .automation
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            engine.evaluate_foreground_process(process_name)
        };
        if let Some(ref act) = action {
            let _write_guard = self.write_lock.lock().await;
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
        if let Some(err_rsp) = self.validate_request_envelope(request) {
            return err_rsp;
        }
        let rev = self.current_revision();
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
            RpcMethod::DaemonHealth => serialize_ok(request.id.clone(), rev, self.health()),
            RpcMethod::DaemonStatus => serialize_ok(request.id.clone(), rev, self.status()),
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

    /// 异步解析单行 NDJSON 并分发至全部 39 项 RPC 方法；解析或安全拦截失败时返回结构化错误响应。
    pub async fn handle_ndjson_line_async(&self, line: &str) -> RpcResponse {
        let rev = self.current_revision();
        let raw_val: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(err) => {
                return RpcResponse::err(
                    RequestId::Integer(0),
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
            .unwrap_or(RequestId::Integer(0));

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
    #[allow(clippy::too_many_lines)]
    pub async fn dispatch_request_async(&self, request: &RpcRequest) -> RpcResponse {
        if let Some(err_rsp) = self.validate_request_header(request) {
            return err_rsp;
        }
        let id = request.id.clone();

        if is_mutating_method(request.method) {
            let _write_guard = self.write_lock.lock().await;
            if let Some(err_rsp) = self.validate_expected_revision(request) {
                return err_rsp;
            }
            return match request.method {
                RpcMethod::DeviceProbe => self.handle_device_probe(id).await,
                RpcMethod::DeviceSetInputSource => {
                    self.handle_set_input_source(id, &request.params).await
                }
                RpcMethod::DeviceSetMasterVolume => {
                    self.handle_set_master_volume(id, &request.params).await
                }
                RpcMethod::DeviceApplyVolumeCommand => {
                    self.handle_apply_volume_command(id, &request.params).await
                }
                RpcMethod::DeviceSetMute => self.handle_set_mute(id, &request.params).await,
                RpcMethod::DeviceSetEqPreset => {
                    self.handle_set_eq_preset(id, &request.params).await
                }
                RpcMethod::DeviceApplyPeqBands | RpcMethod::PeqApplyBands => {
                    self.handle_apply_peq_bands(id, &request.params).await
                }
                RpcMethod::DeviceSetPreGain => self.handle_set_pre_gain(id, &request.params).await,
                RpcMethod::DeviceStepPreGain => {
                    self.handle_step_pre_gain(id, &request.params).await
                }
                RpcMethod::DeviceSetLrReverse => {
                    self.handle_set_lr_reverse(id, &request.params).await
                }
                RpcMethod::DeviceSetLrBalance => {
                    self.handle_set_lr_balance(id, &request.params).await
                }
                RpcMethod::DeviceSetMonoDownmix => {
                    self.handle_set_mono_downmix(id, &request.params).await
                }
                RpcMethod::DeviceSetAutoSleep => {
                    self.handle_set_auto_sleep(id, &request.params).await
                }
                RpcMethod::DeviceSetOffTimer => {
                    self.handle_set_off_timer(id, &request.params).await
                }
                RpcMethod::DeviceSetLedConfig => {
                    self.handle_set_led_config(id, &request.params).await
                }
                RpcMethod::DeviceSetBootConfig => {
                    self.handle_set_boot_config(id, &request.params).await
                }
                RpcMethod::DeviceSetPromptTone => {
                    self.handle_set_prompt_tone(id, &request.params).await
                }
                RpcMethod::DeviceSetLdac => self.handle_set_ldac(id, &request.params).await,
                RpcMethod::DeviceSetBtGameMode => {
                    self.handle_set_bt_game_mode(id, &request.params).await
                }
                RpcMethod::DeviceBtEnterPairing => self.handle_bt_enter_pairing(id).await,
                RpcMethod::DeviceBtClearPdl => self.handle_bt_clear_pdl(id).await,
                RpcMethod::DeviceSetMultipointLabs => {
                    self.handle_set_multipoint_labs(id, &request.params).await
                }
                RpcMethod::DevicePowerOff => self.handle_power_off(id).await,
                RpcMethod::DeviceClearBtPairAndPowerOff => {
                    self.handle_clear_bt_pair_and_power_off(id, &request.params)
                        .await
                }
                RpcMethod::OtaStart => self.handle_ota_start(id, &request.params).await,
                RpcMethod::DebugAgentArm => self.handle_debug_agent_arm(id, &request.params).await,
                RpcMethod::DebugAcmI2cWrite => {
                    self.handle_debug_acm_i2c_write(id, &request.params).await
                }
                _ => RpcResponse::err(
                    id,
                    self.current_revision(),
                    RpcErrorObject {
                        code: RpcErrorCode::InternalError,
                        message: "内部路由分类不一致".to_owned(),
                        recoverable: false,
                        details: None,
                    },
                ),
            };
        }

        if let Some(err_rsp) = self.validate_expected_revision(request) {
            return err_rsp;
        }
        let rev = self.current_revision();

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
            RpcMethod::DaemonHealth => serialize_ok(id, rev, self.health()),
            RpcMethod::DaemonStatus => serialize_ok(id, rev, self.status()),
            RpcMethod::DeviceList => self.handle_device_list(id, rev).await,
            RpcMethod::DeviceSnapshot => self.handle_device_snapshot(id, rev).await,
            RpcMethod::DeviceReadVuTelemetry => self.handle_read_vu(id, rev).await,
            RpcMethod::DeviceReadPeqBands => self.handle_read_peq_bands(id, rev).await,
            RpcMethod::PeqSolveAutoEq => self.handle_solve_autoeq(id, rev, &request.params),
            RpcMethod::PeqImportApo => self.handle_import_apo(id, rev, &request.params),
            RpcMethod::PeqExportApo => self.handle_export_apo(id, rev, &request.params),
            RpcMethod::OtaPreflight => self.handle_ota_preflight(id, rev, &request.params).await,
            RpcMethod::OtaStatus => self.handle_ota_status(id, rev),
            RpcMethod::DebugAgentStatus => self.handle_debug_agent_status(id).await,
            RpcMethod::DebugRingLog => self.handle_debug_ring_log(id).await,
            RpcMethod::DebugRamPeek => self.handle_debug_ram_peek(id, &request.params).await,
            RpcMethod::DebugAcmI2cRead => self.handle_debug_acm_i2c_read(id, &request.params).await,
            RpcMethod::DebugRamSnapshot => {
                self.handle_debug_ram_snapshot(id, &request.params).await
            }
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
            _ => RpcResponse::err(
                id,
                rev,
                RpcErrorObject {
                    code: RpcErrorCode::InternalError,
                    message: "内部路由分类不一致".to_owned(),
                    recoverable: false,
                    details: None,
                },
            ),
        }
    }

    fn validate_request_envelope(&self, request: &RpcRequest) -> Option<RpcResponse> {
        self.validate_request_header(request)
            .or_else(|| self.validate_expected_revision(request))
    }

    fn validate_request_header(&self, request: &RpcRequest) -> Option<RpcResponse> {
        let rev = self.current_revision();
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
        None
    }

    fn validate_expected_revision(&self, request: &RpcRequest) -> Option<RpcResponse> {
        let rev = self.current_revision();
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

    async fn read_snapshot_best_effort(&self) -> Result<DeviceSnapshot, CoreError> {
        let caps = self.controller.capabilities();
        let fw = firmware_label(caps.track);
        let snap = self.controller.read_device_snapshot(fw).await?;
        *self
            .last_snapshot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(snap.clone());
        Ok(snap)
    }

    async fn fallback_snapshot_for_track(&self, track: FirmwareTrack) -> DeviceSnapshot {
        let cached = self
            .last_snapshot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(snap) = cached
            && snap.track == track
        {
            return snap;
        }
        let (has_hid, has_ble) = self.controller.transport_status().await;
        let fw = self
            .controller
            .probed_firmware_version()
            .unwrap_or_else(|| firmware_label(track).to_owned());
        let mut snap = conservative_stock_snapshot(track, &fw);
        if !has_hid && has_ble {
            snap.source = InputSource::Bluetooth;
            snap.internal_mode = InputSource::Bluetooth.internal_mode();
        }
        snap
    }

    async fn read_post_mutation_snapshot(
        &self,
        expected_eq_preset: Option<EqPreset>,
    ) -> DeviceSnapshot {
        let track = self.controller.track();
        let settle_ms = self.controller.timing().eq_preset_settle_ms;
        let first = self.read_snapshot_best_effort().await;
        let needs_retry = match (&first, expected_eq_preset) {
            (Err(_), _) => true,
            (Ok(snap), Some(expected)) => {
                let caps = self.controller.capabilities();
                let (_, has_ble) = self.controller.transport_status().await;
                let supports_live_eq_readback =
                    caps.supports_hid_snapshot || caps.supports_ble_gaia_f31 || has_ble;
                supports_live_eq_readback && snap.eq_preset != expected
            }
            (Ok(_), None) => false,
        };

        let mut snapshot = if needs_retry {
            if settle_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(settle_ms)).await;
            }
            match self.read_snapshot_best_effort().await {
                Ok(s) => s,
                Err(_) => match first {
                    Ok(s) => s,
                    Err(_) => self.fallback_snapshot_for_track(track).await,
                },
            }
        } else if let Ok(s) = first {
            s
        } else {
            self.fallback_snapshot_for_track(track).await
        };

        // 若当前为纯 USB 原厂/v2-lite（硬件无 HID 读回 EQ 预设能力）或两次读回仍瞬时失败，
        // 至少确保已成功下发的预设同步反映在当次响应快照中，避免返回静态默认值 Monitor。
        if let Some(expected) = expected_eq_preset {
            let caps = self.controller.capabilities();
            let (_, has_ble) = self.controller.transport_status().await;
            let has_live_eq_readback =
                caps.supports_hid_snapshot || caps.supports_ble_gaia_f31 || has_ble;
            if !has_live_eq_readback || snapshot.eq_preset != expected {
                snapshot.eq_preset = expected;
            }
        }
        snapshot
    }

    async fn build_mutation_response_with_expected_preset(
        &self,
        id: RequestId,
        action: &str,
        frame_hex: String,
        expected_eq_preset: Option<EqPreset>,
    ) -> RpcResponse {
        let rev = self.bump_revision();
        let track = self.controller.track();
        let snapshot = self.read_post_mutation_snapshot(expected_eq_preset).await;
        if let Ok(snap_val) = serde_json::to_value(&snapshot) {
            self.publish_event(EventTopic::DeviceSnapshotUpdated, rev, snap_val);
        }
        RpcResponse::ok(
            id,
            rev,
            json!({
                "backend": "daemon",
                "track": track,
                "action": action,
                "applied": true,
                "transportFrameHex": frame_hex,
                "snapshot": snapshot,
            }),
        )
    }

    async fn build_mutation_response(
        &self,
        id: RequestId,
        action: &str,
        frame_hex: String,
    ) -> RpcResponse {
        self.build_mutation_response_with_expected_preset(id, action, frame_hex, None)
            .await
    }

    async fn handle_device_list(&self, id: RequestId, rev: u64) -> RpcResponse {
        let _ = self.controller.prune_disconnected_ble().await;
        let (has_hid, has_ble) = self.controller.transport_status().await;
        if (has_hid || has_ble)
            && self.controller.needs_capability_probe()
            && !self.is_ota_in_progress()
        {
            let _ = self.controller.probe_capabilities_if_needed().await;
        }
        let caps = self.controller.capabilities();
        let devices = if has_hid || has_ble {
            vec![json!({
                "connected": true,
                "hidConnected": has_hid,
                "bleConnected": has_ble,
                "track": caps.track,
                "capabilities": caps,
            })]
        } else {
            Vec::new()
        };
        RpcResponse::ok(id, rev, json!({ "devices": devices }))
    }

    async fn handle_device_probe(&self, id: RequestId) -> RpcResponse {
        match self.controller.probe_capabilities().await {
            Ok(caps) => {
                let rev = self.bump_revision();
                let mut payload = json!({
                    "backend": "daemon",
                    "track": caps.track,
                    "capabilities": caps,
                });
                if let Some(obj) = payload.as_object_mut() {
                    if let Some(model_name) = self.controller.probed_model_name() {
                        obj.insert("modelName".to_owned(), json!(model_name));
                    }
                    if let Some(fw_ver) = self.controller.probed_firmware_version() {
                        obj.insert("firmwareVersion".to_owned(), json!(fw_ver));
                    }
                }
                self.publish_event(
                    EventTopic::DeviceConnectionChanged,
                    rev,
                    json!({ "connected": true, "track": caps.track }),
                );
                RpcResponse::ok(id, rev, payload)
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_device_snapshot(&self, id: RequestId, rev: u64) -> RpcResponse {
        match self.read_snapshot_best_effort().await {
            Ok(snap) => serialize_ok(id, rev, snap),
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }

    async fn handle_read_vu(&self, id: RequestId, rev: u64) -> RpcResponse {
        match self.controller.read_vu_telemetry().await {
            Ok(vu) => {
                if let Ok(val) = serde_json::to_value(vu) {
                    self.publish_event(EventTopic::DeviceVuTelemetry, rev, val.clone());
                    return RpcResponse::ok(id, rev, val);
                }
                serialize_ok(id, rev, vu)
            }
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }

    async fn handle_read_peq_bands(&self, id: RequestId, rev: u64) -> RpcResponse {
        match self.controller.read_all_peq_bands().await {
            Ok(bands) => RpcResponse::ok(
                id,
                rev,
                json!({
                    "bandCount": bands.len(),
                    "bands": bands,
                }),
            ),
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }

    async fn handle_set_input_source(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            source: InputSource,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let frame_hex =
            hid::encode_input_source_write(parsed.source).map_or_default(|f| bytes_to_hex(&f[..5]));
        match self.controller.set_input_source(parsed.source).await {
            Ok(()) => {
                self.build_mutation_response(id, "set_input_source", frame_hex)
                    .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_master_volume(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            #[serde(default)]
            volume: Option<u8>,
            #[serde(default)]
            delta: Option<i8>,
            #[serde(default = "default_true")]
            unmute_on_up: bool,
            #[serde(default)]
            mute: Option<bool>,
            #[serde(default)]
            mute_action: Option<MuteAction>,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let cmd = if let Some(delta) = parsed.delta {
            if parsed.volume.is_some() {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    invalid_args_error("volume 与 delta 不能同时指定"),
                );
            }
            VolumeCommand::RelativeStep {
                delta,
                unmute_on_up: parsed.unmute_on_up,
            }
        } else if let Some(level) = parsed.volume {
            let persistence = match switch_persistence_policy(SwitchFeature::MasterVolume)
                .resolve(parsed.persistence)
            {
                Ok(m) => m,
                Err(err) => {
                    return RpcResponse::err(
                        id,
                        self.current_revision(),
                        map_core_error(CoreError::Protocol(err)),
                    );
                }
            };
            let mute = parsed
                .mute_action
                .unwrap_or_else(|| MuteAction::from_opt_bool(parsed.mute));
            VolumeCommand::Absolute {
                level,
                mute,
                persistence,
            }
        } else if let Some(action) = parsed.mute_action {
            VolumeCommand::MuteOnly(action)
        } else if let Some(muted) = parsed.mute {
            VolumeCommand::MuteOnly(MuteAction::from_opt_bool(Some(muted)))
        } else {
            return RpcResponse::err(
                id,
                self.current_revision(),
                invalid_args_error("必须提供 volume、delta、mute 或 muteAction 之一"),
            );
        };
        self.execute_volume_command(id, "set_master_volume", cmd)
            .await
    }

    async fn handle_apply_volume_command(&self, id: RequestId, params: &Value) -> RpcResponse {
        let cmd: VolumeCommand = match parse_params(params) {
            Ok(c) => c,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        self.execute_volume_command(id, "apply_volume_command", cmd)
            .await
    }

    async fn execute_volume_command(
        &self,
        id: RequestId,
        action: &str,
        cmd: VolumeCommand,
    ) -> RpcResponse {
        let frame_hex = hid::encode_master_vol_command(cmd)
            .map_or_default(|f| bytes_to_hex(&f[..4 + usize::from(f[3])]));
        match self.controller.apply_volume_command(cmd).await {
            Ok((volume, muted)) => {
                let mut rsp = self.build_mutation_response(id, action, frame_hex).await;
                if let Some(obj) = rsp.result.as_mut().and_then(Value::as_object_mut) {
                    obj.insert("volume".to_owned(), json!(volume));
                    obj.insert("muted".to_owned(), json!(muted));
                }
                rsp
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_mute(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            #[serde(default)]
            muted: Option<bool>,
            #[serde(default)]
            action: Option<MuteAction>,
            #[serde(default)]
            volume: Option<u8>,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let mute_action = match (parsed.action, parsed.muted) {
            (Some(act), _) => act,
            (None, Some(m)) => MuteAction::from_opt_bool(Some(m)),
            (None, None) => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    invalid_args_error("device.set_mute 需要提供 muted 或 action"),
                );
            }
        };
        let cmd = if let Some(level) = parsed.volume {
            let persistence = match switch_persistence_policy(SwitchFeature::MasterVolume)
                .resolve(parsed.persistence)
            {
                Ok(m) => m,
                Err(err) => {
                    return RpcResponse::err(
                        id,
                        self.current_revision(),
                        map_core_error(CoreError::Protocol(err)),
                    );
                }
            };
            VolumeCommand::Absolute {
                level,
                mute: mute_action,
                persistence,
            }
        } else {
            VolumeCommand::MuteOnly(mute_action)
        };
        self.execute_volume_command(id, "set_mute", cmd).await
    }

    async fn handle_set_eq_preset(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            preset: EqPreset,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let frame_hex =
            hid::encode_eq_active_write(parsed.preset).map_or_default(|f| bytes_to_hex(&f[..5]));
        match self.controller.set_eq_preset(parsed.preset).await {
            Ok(()) => {
                self.build_mutation_response_with_expected_preset(
                    id,
                    "set_eq_preset",
                    frame_hex,
                    Some(parsed.preset),
                )
                .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_apply_peq_bands(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            bands: Vec<PeqBand>,
            #[serde(default = "default_sample_rate_hz")]
            sample_rate_hz: f64,
            #[serde(default)]
            pre_gain_db: Option<f32>,
            #[serde(default = "default_true")]
            persist: bool,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self
            .controller
            .apply_peq_bands_with_pre_gain(
                &parsed.bands,
                parsed.sample_rate_hz,
                parsed.pre_gain_db,
                parsed.persist,
            )
            .await
        {
            Ok(headroom_db) => {
                let rev = self.bump_revision();
                if let Ok(snap) = self.read_snapshot_best_effort().await
                    && let Ok(val) = serde_json::to_value(&snap)
                {
                    self.publish_event(EventTopic::DeviceSnapshotUpdated, rev, val);
                }
                RpcResponse::ok(
                    id,
                    rev,
                    json!({
                        "applied": true,
                        "headroomDb": headroom_db,
                        "persist": parsed.persist,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_pre_gain(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            db: f32,
            #[serde(default)]
            purpose: Option<String>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let purpose = match parsed.purpose.as_deref().unwrap_or("peq_headroom") {
            "volume" | "interactive_volume" => PreGainWritePurpose::InteractiveVolume,
            "peq_headroom" | "peqHeadroom" => PreGainWritePurpose::PeqHeadroom,
            other => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    invalid_args_error(format!(
                        "未知的 pre_gain purpose `{other}`（仅支持 `volume` 或 `peq_headroom`）"
                    )),
                );
            }
        };
        let frame_hex =
            hid::encode_pre_gain_write(parsed.db).map_or_default(|f| bytes_to_hex(&f[..6]));
        match self.controller.set_pre_gain_db(parsed.db, purpose).await {
            Ok(()) => {
                self.build_mutation_response(id, "set_pre_gain", frame_hex)
                    .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_step_pre_gain(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            delta_db: f32,
            #[serde(default)]
            purpose: Option<String>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let purpose = match parsed.purpose.as_deref().unwrap_or("peq_headroom") {
            "volume" | "interactive_volume" => PreGainWritePurpose::InteractiveVolume,
            "peq_headroom" | "peqHeadroom" => PreGainWritePurpose::PeqHeadroom,
            other => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    invalid_args_error(format!(
                        "未知的 pre_gain purpose `{other}`（仅支持 `volume` 或 `peq_headroom`）"
                    )),
                );
            }
        };
        match self
            .controller
            .step_pre_gain_db(parsed.delta_db, purpose)
            .await
        {
            Ok(next_db) => {
                let frame_hex =
                    hid::encode_pre_gain_write(next_db).map_or_default(|f| bytes_to_hex(&f[..6]));
                let mut rsp = self
                    .build_mutation_response(id, "step_pre_gain", frame_hex)
                    .await;
                if let Some(obj) = rsp.result.as_mut().and_then(Value::as_object_mut) {
                    obj.insert("preGainDb".to_owned(), json!(next_db));
                }
                rsp
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_lr_reverse(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            reversed: bool,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence =
            match switch_persistence_policy(SwitchFeature::LrReverse).resolve(parsed.persistence) {
                Ok(m) => m,
                Err(err) => {
                    return RpcResponse::err(
                        id,
                        self.current_revision(),
                        map_core_error(CoreError::Protocol(err)),
                    );
                }
            };
        let caps = self.controller.capabilities();
        let frame_hex = if caps.supports_hid_lr_reverse {
            hid::encode_lr_reverse_write_with_persistence(parsed.reversed, persistence)
                .map_or_default(|f| bytes_to_hex(&f[..6]))
        } else {
            bytes_to_hex(&gaia::f30_set_lr_reverse(parsed.reversed))
        };
        match self
            .controller
            .set_lr_reverse_with_persistence(parsed.reversed, persistence)
            .await
        {
            Ok(()) => {
                self.build_mutation_response(id, "set_lr_reverse", frame_hex)
                    .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_lr_balance(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            left_attenuation_db: f32,
            right_attenuation_db: f32,
            #[serde(default = "default_true")]
            persist: bool,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence = parsed
            .persistence
            .unwrap_or_else(|| PersistenceMode::from_bool(parsed.persist));
        match self
            .controller
            .set_lr_balance_with_persistence(
                parsed.left_attenuation_db,
                parsed.right_attenuation_db,
                persistence,
            )
            .await
        {
            Ok((left_db, right_db)) => {
                let rev = self.bump_revision();
                if let Ok(snap) = self.read_snapshot_best_effort().await
                    && let Ok(val) = serde_json::to_value(&snap)
                {
                    self.publish_event(EventTopic::DeviceSnapshotUpdated, rev, val);
                }
                RpcResponse::ok(
                    id,
                    rev,
                    json!({
                        "applied": true,
                        "leftAttenuationDb": left_db,
                        "rightAttenuationDb": right_db,
                        "persist": persistence.as_bool(),
                        "persistence": persistence,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_mono_downmix(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            enabled: bool,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self.controller.set_mono_downmix(parsed.enabled).await {
            Ok(actual) => {
                let rev = self.bump_revision();
                if let Ok(snap) = self.read_snapshot_best_effort().await
                    && let Ok(val) = serde_json::to_value(&snap)
                {
                    self.publish_event(EventTopic::DeviceSnapshotUpdated, rev, val);
                }
                RpcResponse::ok(id, rev, json!({ "applied": true, "enabled": actual }))
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_auto_sleep(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            enabled: bool,
            #[serde(default)]
            timeout_sec: Option<u16>,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence =
            match switch_persistence_policy(SwitchFeature::AutoSleep).resolve(parsed.persistence) {
                Ok(m) => m,
                Err(err) => {
                    return RpcResponse::err(
                        id,
                        self.current_revision(),
                        map_core_error(CoreError::Protocol(err)),
                    );
                }
            };
        let timeout_frame_hex = if let Some(tmo) = parsed.timeout_sec {
            match hid::encode_sleep_timeout_write_with_persistence(tmo, persistence) {
                Ok(f) => Some(bytes_to_hex(&f[..7])),
                Err(err) => {
                    return RpcResponse::err(
                        id,
                        self.current_revision(),
                        map_core_error(CoreError::Protocol(err)),
                    );
                }
            }
        } else {
            None
        };
        let frame_hex = hid::encode_auto_sleep_write_with_persistence(parsed.enabled, persistence)
            .map_or_default(|f| bytes_to_hex(&f[..6]));
        if let Err(err) = self
            .controller
            .set_auto_sleep_with_persistence(parsed.enabled, persistence)
            .await
        {
            return RpcResponse::err(id, self.current_revision(), map_core_error(err));
        }
        if let Some(tmo) = parsed.timeout_sec
            && let Err(err) = self
                .controller
                .set_sleep_timeout_with_persistence(tmo, persistence)
                .await
        {
            return RpcResponse::err(id, self.current_revision(), map_core_error(err));
        }
        let mut rsp = self
            .build_mutation_response(id, "set_auto_sleep", frame_hex)
            .await;
        if let Some(obj) = rsp.result.as_mut().and_then(Value::as_object_mut) {
            obj.insert("persistence".to_owned(), json!(persistence));
            if let Some(tmo) = parsed.timeout_sec {
                obj.insert("timeoutSec".to_owned(), json!(tmo));
                if let Some(hex) = timeout_frame_hex {
                    obj.insert("timeoutFrameHex".to_owned(), json!(hex));
                }
                obj.insert("timeoutAppliedViaHid".to_owned(), json!(true));
            }
        }
        rsp
    }

    async fn handle_set_off_timer(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            enabled: bool,
            #[serde(default)]
            minutes: u8,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let frame_hex = match hid::encode_off_timer_write(parsed.enabled, parsed.minutes) {
            Ok(f) => bytes_to_hex(&f[..6]),
            Err(err) => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    map_core_error(CoreError::Protocol(err)),
                );
            }
        };
        match self
            .controller
            .set_off_timer(parsed.enabled, parsed.minutes)
            .await
        {
            Ok(()) => {
                let mut rsp = self
                    .build_mutation_response(id, "set_off_timer", frame_hex)
                    .await;
                if let Some(obj) = rsp.result.as_mut().and_then(Value::as_object_mut) {
                    obj.insert("enabled".to_owned(), json!(parsed.enabled));
                    obj.insert(
                        "minutes".to_owned(),
                        json!(if parsed.enabled { parsed.minutes } else { 0 }),
                    );
                    obj.insert("persistence".to_owned(), json!(PersistenceMode::Temporary));
                }
                rsp
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_led_config(&self, id: RequestId, params: &Value) -> RpcResponse {
        let cfg: LedConfig = match parse_params::<LedConfig>(params) {
            Ok(c) => c.normalized(),
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let frame_hex = hid::encode_led_ctrl_write(&cfg).map_or_default(|f| bytes_to_hex(&f[..10]));
        match self.controller.set_led_config(&cfg).await {
            Ok(()) => {
                self.build_mutation_response(id, "set_led_config", frame_hex)
                    .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_boot_config(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            #[serde(default)]
            boot_default_source: Option<InputSource>,
            #[serde(default)]
            flags_mask: u8,
            #[serde(default)]
            flags_val: u8,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence = match switch_persistence_policy(SwitchFeature::BootConfig)
            .resolve(parsed.persistence)
        {
            Ok(m) => m,
            Err(err) => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    map_core_error(CoreError::Protocol(err)),
                );
            }
        };
        match self
            .controller
            .set_boot_config_with_persistence(
                parsed.boot_default_source,
                parsed.flags_mask,
                parsed.flags_val,
                persistence,
            )
            .await
        {
            Ok(cfg) => {
                let rev = self.bump_revision();
                serialize_ok(id, rev, cfg)
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_prompt_tone(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            muted: bool,
            #[serde(default = "default_prompt_volume")]
            volume: u8,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let res = match parsed.persistence {
            Some(mode) => {
                self.controller
                    .set_prompt_tone_with_persistence(parsed.muted, parsed.volume, mode)
                    .await
            }
            None => {
                self.controller
                    .set_prompt_tone(parsed.muted, parsed.volume)
                    .await
            }
        };
        match res {
            Ok(()) => {
                let rev = self.bump_revision();
                RpcResponse::ok(
                    id,
                    rev,
                    json!({
                        "applied": true,
                        "muted": parsed.muted,
                        "volume": parsed.volume,
                        "persistence": parsed.persistence,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_ldac(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            enabled: bool,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self.controller.set_ldac(parsed.enabled).await {
            Ok(()) => {
                let rev = self.bump_revision();
                RpcResponse::ok(
                    id,
                    rev,
                    json!({ "applied": true, "enabled": parsed.enabled }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_bt_game_mode(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            enabled: bool,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence = match switch_persistence_policy(SwitchFeature::BtGameMode)
            .resolve(parsed.persistence)
        {
            Ok(m) => m,
            Err(err) => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    map_core_error(CoreError::Protocol(err)),
                );
            }
        };
        match self
            .controller
            .set_bt_game_mode_with_persistence(parsed.enabled, persistence)
            .await
        {
            Ok((enabled, latency_ms)) => {
                let rev = self.bump_revision();
                RpcResponse::ok(
                    id,
                    rev,
                    json!({
                        "applied": true,
                        "enabled": enabled,
                        "latencyMs": latency_ms,
                        "persistence": persistence,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_bt_enter_pairing(&self, id: RequestId) -> RpcResponse {
        match self.controller.bt_enter_pairing().await {
            Ok(()) => {
                let rev = self.bump_revision();
                RpcResponse::ok(id, rev, json!({ "triggered": true }))
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_bt_clear_pdl(&self, id: RequestId) -> RpcResponse {
        match self.controller.bt_clear_pdl().await {
            Ok(()) => {
                let rev = self.bump_revision();
                RpcResponse::ok(id, rev, json!({ "cleared": true }))
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_set_multipoint_labs(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            enabled: bool,
            acknowledge_labs_risk: bool,
            #[serde(default = "default_true")]
            disable_ldac_automatically: bool,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence = match switch_persistence_policy(SwitchFeature::MultipointLabs)
            .resolve(parsed.persistence)
        {
            Ok(m) => m,
            Err(err) => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    map_core_error(CoreError::Protocol(err)),
                );
            }
        };
        match self
            .controller
            .set_multipoint_labs_with_persistence(
                parsed.enabled,
                parsed.acknowledge_labs_risk,
                parsed.disable_ldac_automatically,
                persistence,
            )
            .await
        {
            Ok((enabled, ldac_forced_off)) => {
                let rev = self.bump_revision();
                RpcResponse::ok(
                    id,
                    rev,
                    json!({
                        "applied": true,
                        "enabled": enabled,
                        "ldacDisabled": ldac_forced_off,
                        "persistence": persistence,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_power_off(&self, id: RequestId) -> RpcResponse {
        match self.controller.power_off().await {
            Ok(()) => {
                let rev = self.bump_revision();
                self.publish_event(
                    EventTopic::DeviceConnectionChanged,
                    rev,
                    json!({ "connected": false, "reason": "power_off" }),
                );
                RpcResponse::ok(id, rev, json!({ "poweredOff": true }))
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_clear_bt_pair_and_power_off(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        let confirmed = params
            .get("confirmed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !confirmed {
            return RpcResponse::err(
                id,
                self.current_revision(),
                RpcErrorObject {
                    code: RpcErrorCode::InvalidArgs,
                    message: "原厂 HID 0x05 会清空蓝牙配对表并立即关机（勘误 E-11），必须显式携带 confirmed=true".to_owned(),
                    recoverable: true,
                    details: Some(json!({
                        "reason": "dangerous_action_unconfirmed",
                        "requiredParam": "confirmed",
                        "errataRef": "E-11",
                    })),
                },
            );
        }
        match self
            .controller
            .clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
            .await
        {
            Ok(()) => {
                let rev = self.bump_revision();
                self.publish_event(
                    EventTopic::DeviceConnectionChanged,
                    rev,
                    json!({ "connected": false, "reason": "clear_bt_pair_and_power_off" }),
                );
                RpcResponse::ok(
                    id,
                    rev,
                    json!({ "cleared": true, "poweredOff": true, "confirmed": true }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    fn handle_solve_autoeq(&self, id: RequestId, rev: u64, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct CurvePointParam {
            freq_hz: f64,
            spl_db: f64,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            measured_curve: Vec<CurvePointParam>,
            target_profile: TargetCurveProfile,
            #[serde(default = "default_sample_rate_hz")]
            sample_rate_hz: f64,
            #[serde(default = "default_max_boost_db")]
            max_boost_db: f32,
            #[serde(default = "default_band_count")]
            band_count: usize,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        if parsed.measured_curve.len() < 8 {
            return RpcResponse::err(
                id,
                rev,
                invalid_args_error("measuredCurve 至少需要 8 个频响测量点"),
            );
        }
        let points: Vec<FrPoint> = parsed
            .measured_curve
            .into_iter()
            .map(|p| FrPoint {
                freq_hz: p.freq_hz,
                spl_db: p.spl_db,
            })
            .collect();
        let options = AutoEqOptions {
            sample_rate_hz: parsed.sample_rate_hz,
            max_boost_db: parsed.max_boost_db,
            band_count: parsed.band_count,
            ..AutoEqOptions::default()
        };
        match self
            .controller
            .solve_autoeq(&points, parsed.target_profile, &options)
        {
            Ok(sol) => RpcResponse::ok(
                id,
                rev,
                json!({
                    "bands": sol.bands,
                    "recommendedPreGainDb": sol.recommended_pre_gain_db,
                    "rmsErrorBeforeDb": sol.rms_error_before_db,
                    "rmsErrorAfterDb": sol.rms_error_after_db,
                }),
            ),
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }

    fn handle_import_apo(&self, id: RequestId, rev: u64, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            text: String,
            #[serde(default)]
            max_bands: Option<usize>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        let res = match parsed.max_bands {
            Some(limit) => self.controller.import_apo_with_limit(&parsed.text, limit),
            None => self.controller.import_apo(&parsed.text),
        };
        match res {
            Ok(imported) => serialize_ok(id, rev, imported),
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }

    fn handle_export_apo(&self, id: RequestId, rev: u64, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            bands: Vec<PeqBand>,
            #[serde(default)]
            preamp_db: Option<f32>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        match self.controller.export_apo(&parsed.bands, parsed.preamp_db) {
            Ok(text) => RpcResponse::ok(id, rev, json!({ "text": text })),
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }

    async fn check_ota_transport_preflight(&self) -> Result<(), RpcErrorObject> {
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

    async fn handle_ota_preflight(&self, id: RequestId, rev: u64, params: &Value) -> RpcResponse {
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

    #[allow(clippy::too_many_lines)]
    async fn handle_ota_start(&self, id: RequestId, params: &Value) -> RpcResponse {
        let rev = self.current_revision();
        let parsed: OtaParams = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        // 单次持锁原子预占 in_progress=true，消除并发两次 ota.start 的 TOCTOU 竞态；
        // 后续任意前置检查失败或取消均经 RAII Drop 自动回滚 in_progress=false。
        let Some(mut in_progress_guard) = OtaInProgressGuard::try_acquire(&self.ota_status) else {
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
        if let Err(err) = self.check_ota_transport_preflight().await {
            return RpcResponse::err(id, rev, err);
        }
        let (fot_bytes, _, ctx, cfg) = match Self::load_and_validate_ota_fot_blocking(parsed).await
        {
            Ok(validated) => validated,
            Err(err) => return RpcResponse::err(id, rev, err),
        };

        let (progress_tx, mut progress_rx) = watch::channel(OtaProgress::default());
        {
            let mut st = self
                .ota_status
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.progress = Some(OtaProgress::default());
            st.last_error = None;
        }
        in_progress_guard.disarm();

        let controller = Arc::clone(&self.controller);
        let ota_status = Arc::clone(&self.ota_status);
        let event_tx = self.event_tx.clone();
        let start_rev = self.bump_revision();

        let status_for_watch = Arc::clone(&ota_status);
        let events_for_watch = event_tx.clone();
        tokio::spawn(async move {
            while progress_rx.changed().await.is_ok() {
                let latest = progress_rx.borrow().clone();
                if let Ok(payload) = serde_json::to_value(&latest) {
                    let _ = events_for_watch.send(RpcEvent::new(
                        EventTopic::OtaProgress,
                        start_rev,
                        payload,
                    ));
                }
                status_for_watch
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .progress = Some(latest);
            }
        });

        tokio::spawn(async move {
            let outcome = controller
                .flash_fot_ble(&fot_bytes, ctx, &cfg, Some(progress_tx))
                .await;
            if outcome.is_ok() {
                // OTA 刷写完成后设备即将重启至新固件轨道，显式断开并卸载旧 BLE 句柄触发干净重连复探。
                controller.disconnect_ble().await;
            } else {
                // 若 OTA 因 BLE 写入超时或链路断连失败，立即清理失效句柄以解除占用并允许重连。
                let _ = controller.prune_disconnected_ble().await;
            }
            let mut st = ota_status
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.in_progress = false;
            match outcome {
                Ok(report) => {
                    st.last_report = Some(report);
                    st.last_error = None;
                }
                Err(err) => {
                    let rpc_err = map_core_error(err);
                    if let Ok(payload) = serde_json::to_value(&rpc_err) {
                        let _ = event_tx.send(RpcEvent::new(
                            EventTopic::DaemonWarning,
                            start_rev,
                            payload,
                        ));
                    }
                    st.last_error = Some(rpc_err);
                }
            }
        });

        RpcResponse::ok(
            id,
            start_rev,
            json!({
                "started": true,
                "totalBlocks": mm3a_fot::FOT_BLOCKS,
            }),
        )
    }

    fn handle_ota_status(&self, id: RequestId, rev: u64) -> RpcResponse {
        let snapshot = self
            .ota_status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        serialize_ok(id, rev, snapshot)
    }

    async fn handle_debug_agent_status(&self, id: RequestId) -> RpcResponse {
        match self.controller.debug_agent_status().await {
            Ok(status) => serialize_ok(id, self.current_revision(), status),
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_debug_agent_arm(&self, id: RequestId, params: &Value) -> RpcResponse {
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

    async fn handle_debug_ring_log(&self, id: RequestId) -> RpcResponse {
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

    async fn handle_debug_ram_peek(&self, id: RequestId, params: &Value) -> RpcResponse {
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

    async fn handle_debug_acm_i2c_read(&self, id: RequestId, params: &Value) -> RpcResponse {
        let req: AcmI2cReadRequest = match parse_params(params) {
            Ok(r) => r,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self.controller.debug_acm_i2c_read(req).await {
            Ok(res) => serialize_ok(id, self.current_revision(), res),
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    async fn handle_debug_acm_i2c_write(&self, id: RequestId, params: &Value) -> RpcResponse {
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

    async fn handle_debug_ram_snapshot(&self, id: RequestId, params: &Value) -> RpcResponse {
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

struct OtaInProgressGuard {
    status: Arc<Mutex<OtaSessionStatus>>,
    armed: bool,
}

impl OtaInProgressGuard {
    fn try_acquire(status: &Arc<Mutex<OtaSessionStatus>>) -> Option<Self> {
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
            armed: true,
        })
    }

    fn disarm(&mut self) {
        self.armed = false;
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
        }
    }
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

fn serialize_ok<T: serde::Serialize>(id: RequestId, rev: u64, val: T) -> RpcResponse {
    match serde_json::to_value(val) {
        Ok(v) => RpcResponse::ok(id, rev, v),
        Err(err) => RpcResponse::err(
            id,
            rev,
            RpcErrorObject {
                code: RpcErrorCode::InternalError,
                message: format!("序列化 RPC 响应失败：{err}"),
                recoverable: false,
                details: None,
            },
        ),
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

pub(crate) fn parse_event_topics(params: &Value) -> Result<Vec<EventTopic>, RpcErrorObject> {
    #[derive(Deserialize, Default)]
    struct TopicParams {
        #[serde(default)]
        topics: Vec<EventTopic>,
    }
    let parsed: TopicParams = if params.is_null() {
        TopicParams::default()
    } else {
        parse_params(params)?
    };
    if parsed.topics.is_empty() {
        Ok(EventTopic::ALL.to_vec())
    } else {
        Ok(parsed.topics)
    }
}

fn parse_params<T: serde::de::DeserializeOwned>(params: &Value) -> Result<T, RpcErrorObject> {
    serde_json::from_value(params.clone())
        .map_err(|err| invalid_args_error(format!("请求参数校验失败：{err}")))
}

fn invalid_args_error(message: impl Into<String>) -> RpcErrorObject {
    RpcErrorObject {
        code: RpcErrorCode::InvalidArgs,
        message: message.into(),
        recoverable: true,
        details: None,
    }
}

/// 将 `mm3a-core::CoreError` 强类型映射到 `api/cli-json/error-codes.schema.json` 稳定错误码。
#[allow(clippy::too_many_lines)]
pub fn map_core_error(err: CoreError) -> RpcErrorObject {
    let message = err.to_string();
    if err.is_identity_rejected() {
        return RpcErrorObject {
            code: RpcErrorCode::IdentityRejected,
            message,
            recoverable: true,
            details: Some(json!({ "reason": "identity_rejected" })),
        };
    }
    if err.is_multipoint_ldac_conflict() {
        return RpcErrorObject {
            code: RpcErrorCode::UnsupportedCapability,
            message,
            recoverable: true,
            details: Some(json!({ "reason": "multipoint_ldac_conflict" })),
        };
    }
    if err.is_debug_guard_violation() {
        return RpcErrorObject {
            code: RpcErrorCode::InvalidArgs,
            message,
            recoverable: true,
            details: Some(json!({ "reason": "acm8625s_debug_guard_blocked" })),
        };
    }
    if err.is_acm_i2c_nack() {
        return RpcErrorObject {
            code: RpcErrorCode::TransportIo,
            message,
            recoverable: true,
            details: Some(json!({ "reason": "acm8625s_i2c_nack" })),
        };
    }
    if err.is_ble_guard_non_bt_rejected() {
        return RpcErrorObject {
            code: RpcErrorCode::TransportIo,
            message,
            recoverable: true,
            details: Some(json!({
                "reason": "ble_guard_non_bt_rejected",
                "attErrorCode": "0x08",
            })),
        };
    }
    match err {
        CoreError::HidNotConnected
        | CoreError::BleNotConnected
        | CoreError::NoTransportConnected => RpcErrorObject {
            code: RpcErrorCode::DeviceNotFound,
            message,
            recoverable: true,
            details: None,
        },
        CoreError::FlashWearGuardBlocked { reason } => RpcErrorObject {
            code: RpcErrorCode::FlashProtectionBlocked,
            message,
            recoverable: true,
            details: Some(json!({
                "reason": reason,
                "errataRef": "E-06",
                "requiredTrack": FirmwareTrack::V2Lite,
            })),
        },
        CoreError::UnsupportedByFirmwareTrack {
            feature,
            required,
            current,
        } => {
            if feature == "hid_debug_only" {
                RpcErrorObject {
                    code: RpcErrorCode::UnsupportedCapability,
                    message,
                    recoverable: true,
                    details: Some(json!({
                        "reason": "hid_debug_requires_usb",
                        "feature": "debug_ram_snapshot",
                        "requiredTrack": required,
                        "currentTrack": current,
                    })),
                }
            } else {
                RpcErrorObject {
                    code: RpcErrorCode::UnsupportedCapability,
                    message,
                    recoverable: true,
                    details: Some(json!({
                        "feature": feature,
                        "requiredTrack": required,
                        "currentTrack": current,
                    })),
                }
            }
        }
        CoreError::InvalidPeqBandCount { expected, actual } => RpcErrorObject {
            code: RpcErrorCode::InvalidArgs,
            message,
            recoverable: true,
            details: Some(json!({
                "actualBandCount": actual,
                "expectedBandCount": expected,
            })),
        },
        CoreError::InvalidPeqBands { reason } => RpcErrorObject {
            code: RpcErrorCode::InvalidArgs,
            message,
            recoverable: true,
            details: Some(json!({ "reason": reason })),
        },
        CoreError::HidCommandCollision { expected, actual } => RpcErrorObject {
            code: RpcErrorCode::ProtocolError,
            message,
            recoverable: true,
            details: Some(json!({
                "expectedCmd": format!("0x{expected:02X}"),
                "actualCmd": format!("0x{actual:02X}"),
            })),
        },
        CoreError::ReadbackVerificationFailed {
            field,
            expected,
            actual,
        } => RpcErrorObject {
            code: RpcErrorCode::ProtocolError,
            message,
            recoverable: true,
            details: Some(json!({
                "field": field,
                "expected": expected,
                "actual": actual,
            })),
        },
        CoreError::StaleGeneration { expected, current } => RpcErrorObject {
            code: RpcErrorCode::TransportIo,
            message,
            recoverable: true,
            details: Some(json!({
                "expectedGeneration": expected,
                "currentGeneration": current,
            })),
        },
        CoreError::BleResponseTimeout {
            operation,
            timeout_ms,
        } => RpcErrorObject {
            code: RpcErrorCode::TransportIo,
            message,
            recoverable: true,
            details: Some(json!({
                "operation": operation,
                "timeoutMs": timeout_ms,
            })),
        },
        CoreError::Transport(_) => RpcErrorObject {
            code: RpcErrorCode::TransportIo,
            message,
            recoverable: true,
            details: None,
        },
        CoreError::Ota(inner) => map_ota_error(inner),
        CoreError::Protocol(
            ProtocolError::InvalidParameter { .. }
            | ProtocolError::PositivePreGainForbidden { .. }
            | ProtocolError::NonFiniteValue { .. }
            | ProtocolError::DangerousActionUnconfirmed { .. },
        ) => RpcErrorObject {
            code: RpcErrorCode::InvalidArgs,
            message,
            recoverable: true,
            details: None,
        },
        CoreError::Protocol(_) => RpcErrorObject {
            code: RpcErrorCode::ProtocolError,
            message,
            recoverable: true,
            details: None,
        },
    }
}

fn map_ota_error(err: OtaError) -> RpcErrorObject {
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

fn firmware_label(track: FirmwareTrack) -> &'static str {
    match track {
        FirmwareTrack::Stock125 => "1.2.5",
        FirmwareTrack::V2Lite => "1.2.5-v2-lite",
        FirmwareTrack::V2Full => "1.2.5-v2-full",
        FirmwareTrack::V2Debug => "1.2.5-v2-debug",
    }
}

fn conservative_stock_snapshot(track: FirmwareTrack, fw_version: &str) -> DeviceSnapshot {
    DeviceSnapshot {
        track,
        firmware_version: fw_version.to_owned(),
        source: InputSource::Usb,
        internal_mode: InputSource::Usb.internal_mode(),
        master_volume: 10,
        muted: false,
        eq_preset: EqPreset::Monitor,
        pre_gain_db: 0.0,
        lr_reverse: false,
        led: LedConfig::default(),
        led_state: None,
        sleep: SleepConfig::default(),
        sample_rate_hz: None,
        ldac_hires: false,
        prompt_tone_muted: false,
        boot_default_source: None,
        usb_keepalive_enabled: false,
        awake: true,
        active_boot_slot: None,
        max_peq_bands: Some(mm3a_protocol::DeviceCapabilities::for_track(track).max_peq_bands),
        vu: None,
    }
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

const fn default_true() -> bool {
    true
}

const fn default_sample_rate_hz() -> f64 {
    AUTOEQ_DEFAULT_SAMPLE_RATE_HZ
}

const fn default_max_boost_db() -> f32 {
    AUTOEQ_DEFAULT_MAX_BOOST_DB
}

const fn default_band_count() -> usize {
    PEQ_BAND_COUNT
}

const fn default_prompt_volume() -> u8 {
    50
}

const fn default_bt_source() -> InputSource {
    InputSource::Bluetooth
}
