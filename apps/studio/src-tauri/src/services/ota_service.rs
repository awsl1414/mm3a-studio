//! `.fot` 校验/离线构建与 BLE `FF15` 安全 OTA 编排服务：
//! 所有 857 KB `.fot` 读取、CRC-16/SHA-256 校验与补丁构建均卸载至 `tokio::task::spawn_blocking`，
//! 严守 ADR-005 预检门禁与 ≥5 秒不可取消收尾保连。

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use mm3a_core::{OtaConfig, OtaPreFlightContext, OtaProgress, OtaState};
#[cfg(desktop)]
use mm3a_daemon::{DaemonRpcBackend, EventTopic, OtaSessionStatus, RpcMethod};
#[cfg(all(desktop, not(test)))]
use mm3a_daemon::{NativeDiscoverySource, refresh_native_transports};
use mm3a_fot::{FOT_BLOCKS, FOT_SIZE, detect_fot_profile_from_bytes};
use mm3a_protocol::InputSource;
use mm3a_protocol::constants::OTA_MIN_POST_COMMIT_HOLD_MS;
use serde_json::{Value, json};

#[cfg(desktop)]
use crate::bridge::build_offline_patch_fot_command;
use crate::bridge::inspect_fot_file_command;
#[cfg(any(desktop, test))]
use crate::dto::BuildPatchFotRequest;
use crate::dto::{OtaPreflightDto, PatchFotInspectDto, StartBleOtaRequest};
use crate::error::CommandError;
use crate::services::backend_router::ActiveBackend;
#[cfg(desktop)]
use crate::services::backend_router::{is_daemon_transport_failure, query_daemon_transport_status};
use crate::snapshot::{
    OtaStatusDto, SnapshotNotifier, StudioOtaGuard, StudioSnapshotDto, StudioState,
    is_ota_phase_active,
};

const OTA_SAFETY_CHECKLIST_LEN: usize = 5;
#[cfg(desktop)]
const OTA_TRACKER_POLL_INTERVAL_MS: u64 = 120;
#[cfg(desktop)]
const OTA_TRACKER_MAX_CONSECUTIVE_ERRORS: u8 = 5;

const fn input_source_zh_label(source: InputSource) -> &'static str {
    match source {
        InputSource::Bluetooth => "蓝牙",
        InputSource::Usb => "USB-C",
        InputSource::Aux => "AUX 模拟输入",
        InputSource::Optical => "光纤",
        InputSource::Coax => "同轴",
    }
}

impl StudioState {
    /// 当 OTA 状态停留在已结束终态且非活跃刷机/保连期时复位为标准 `idle`，防止后续快照刷新回推上一轮残留进度。
    pub(crate) fn reset_terminal_ota_status_if_idle(&self) -> bool {
        let Ok(mut guard) = self.inner.lock() else {
            return false;
        };
        if is_ota_phase_active(&guard.ota.phase)
            || !matches!(
                guard.ota.phase.as_str(),
                "completed" | "failed" | "preview_simulated"
            )
        {
            return false;
        }
        guard.ota = OtaStatusDto::default();
        guard.revision = guard.revision.saturating_add(1);
        true
    }

    /// 异步校验 `.fot` 文件（`spawn_blocking` 卸载 857 KB 读取 + 全量 CRC-16/SHA-256/XRES）。
    pub async fn inspect_fot_file_async(
        &self,
        path: String,
    ) -> Result<PatchFotInspectDto, CommandError> {
        self.reset_terminal_ota_status_if_idle();
        #[cfg(not(desktop))]
        let path = ota_preflight::confine_mobile_fot_path(&path, &self.firmware_dir)?
            .display()
            .to_string();
        tokio::task::spawn_blocking(move || inspect_fot_file_command(&path))
            .await
            .map_err(|err| CommandError::internal(format!("异步校验固件镜像任务异常：{err}")))?
    }

    #[cfg(test)]
    pub fn inspect_fot_file(&self, path: &str) -> Result<PatchFotInspectDto, CommandError> {
        self.reset_terminal_ota_status_if_idle();
        inspect_fot_file_command(path)
    }

    /// 异步构建离线 `.fot` 补丁（`spawn_blocking` 卸载基线读取、6 重门禁打补丁、原子写盘与回读复验）。
    #[cfg(desktop)]
    pub async fn build_offline_patch_fot_async(
        &self,
        req: BuildPatchFotRequest,
    ) -> Result<PatchFotInspectDto, CommandError> {
        self.reset_terminal_ota_status_if_idle();
        let out_dir = self.offline_builds_dir.clone();
        tokio::task::spawn_blocking(move || build_offline_patch_fot_command(&req, &out_dir))
            .await
            .map_err(|err| CommandError::internal(format!("异步构建离线补丁固件任务异常：{err}")))?
    }

    #[cfg(test)]
    pub fn build_offline_patch_fot(
        &self,
        req: &BuildPatchFotRequest,
    ) -> Result<PatchFotInspectDto, CommandError> {
        self.reset_terminal_ota_status_if_idle();
        #[cfg(desktop)]
        {
            build_offline_patch_fot_command(req, &self.offline_builds_dir)
        }
        #[cfg(not(desktop))]
        {
            let _ = req;
            Err(CommandError::unsupported_platform_capability(
                "offline_firmware_build",
                "unsupported_platform",
                "当前移动平台不支持离线 .fot 补丁构建，请导入已校验的固件镜像进行 BLE OTA 升级",
            ))
        }
    }

    async fn probe_ota_link_state(&self) -> (bool, bool, bool, bool, Option<InputSource>) {
        if self.is_preview_active() {
            let Ok(snap) = self.lock() else {
                return (false, true, false, false, None);
            };
            let lower = snap.transport_mode.to_ascii_lowercase();
            let usb_off = !lower.contains("usb") && !lower.contains("dual");
            let ble =
                snap.connected && (usb_off || lower.contains("ble") || lower.contains("dual"));
            return (ble, usb_off, ble, false, ble.then_some(snap.input_source));
        }
        #[cfg(feature = "dev-debug")]
        if let Some(mock_ctrl) = self.dev_debug.mock_controller() {
            return probe_controller_ota_link(&mock_ctrl).await;
        }
        #[cfg(desktop)]
        if let Some(daemon) = &self.daemon_backend
            && (self.probe_daemon_reachable(daemon).await || self.controller.is_none())
        {
            return if let Ok((hid_connected, ble_connected)) =
                query_daemon_transport_status(daemon).await
            {
                if !ble_connected {
                    return (false, !hid_connected, false, false, None);
                }
                match daemon.snapshot().await {
                    Ok((_, s)) => (true, !hid_connected, true, false, Some(s.source)),
                    Err(err) if is_daemon_transport_failure(&err) => {
                        self.set_daemon_reachable(false);
                        (false, false, false, true, None)
                    }
                    Err(_) => (true, !hid_connected, false, false, None),
                }
            } else {
                self.set_daemon_reachable(false);
                (false, false, false, true, None)
            };
        }
        if let Some(ctrl) = &self.controller {
            self.refresh_in_process_controller_if_enabled(ctrl, false)
                .await;
            if !ctrl.transport_status().await.1 {
                self.refresh_in_process_controller_if_enabled(ctrl, true)
                    .await;
            }
            return probe_controller_ota_link(ctrl).await;
        }
        (false, true, false, false, None)
    }

    async fn evaluate_ota_preflight_from_fot(
        &self,
        fot_path: &str,
        fot_verified: bool,
        fot_detail: &str,
        detected_profile: Option<String>,
    ) -> OtaPreflightDto {
        let (
            ble_connected,
            usb_disconnected,
            gaia_core_verified,
            daemon_unreachable,
            current_source,
        ) = self.probe_ota_link_state().await;
        let in_bluetooth_mode = current_source == Some(InputSource::Bluetooth);
        let battery_or_ac_stable = ble_connected && !daemon_unreachable;
        let blocking_reason = if !fot_verified {
            Some("fot_not_verified")
        } else if daemon_unreachable {
            Some("daemon_unavailable")
        } else if !ble_connected {
            Some("ble_not_connected")
        } else if !usb_disconnected {
            Some("usb_still_connected")
        } else if !gaia_core_verified {
            Some("gaia_core_unverified")
        } else if !in_bluetooth_mode {
            Some("not_in_bluetooth_mode")
        } else {
            None
        }
        .map(str::to_owned);
        let ready = blocking_reason.is_none() && battery_or_ac_stable;
        let checks = build_ota_preflight_checks(
            daemon_unreachable,
            ble_connected,
            usb_disconnected,
            gaia_core_verified,
            battery_or_ac_stable,
            fot_verified,
            fot_detail,
            current_source,
        );

        let current_track = if ble_connected && !daemon_unreachable {
            self.lock().ok().map(|snap| snap.firmware_track)
        } else {
            None
        };
        let warnings = build_ota_preflight_warnings(current_track, detected_profile.as_deref());

        tracing::info!(
            ready,
            fot_verified,
            ble_connected,
            usb_disconnected,
            blocking_reason = ?blocking_reason,
            warning_count = warnings.len(),
            "完成 BLE FF15 OTA 预检"
        );
        OtaPreflightDto {
            ready,
            fot_path: fot_path.to_owned(),
            ble_connected,
            usb_disconnected,
            gaia_core_verified,
            battery_or_ac_stable,
            fot_verified,
            checks,
            blocking_reason,
            warnings,
        }
    }

    pub async fn run_ota_preflight(&self, fot_path: &str) -> Result<OtaPreflightDto, CommandError> {
        self.ensure_not_ota_active("run_ota_preflight")?;
        self.reset_terminal_ota_status_if_idle();
        #[cfg(not(desktop))]
        let fot_path_owned = ota_preflight::confine_mobile_fot_path(fot_path, &self.firmware_dir)?
            .display()
            .to_string();
        #[cfg(desktop)]
        let fot_path_owned = fot_path.to_owned();
        let fot_result =
            tokio::task::spawn_blocking(move || inspect_fot_file_command(&fot_path_owned))
                .await
                .map_err(|err| {
                    CommandError::internal(format!("异步预检固件镜像任务异常：{err}"))
                })?;
        let (fot_verified, fot_detail, detected_profile) = match &fot_result {
            Ok(info) => (
                info.valid,
                format!("{} B · {}", info.size_bytes, info.detected_profile.as_str()),
                Some(info.detected_profile.as_str().to_owned()),
            ),
            Err(err) => {
                let reason = err
                    .details
                    .as_ref()
                    .and_then(|d| d.get("reason"))
                    .and_then(Value::as_str)
                    .unwrap_or("fot_validation_failed");
                (
                    false,
                    format!("Firmware image check failed ({reason})"),
                    None,
                )
            }
        };
        Ok(self
            .evaluate_ota_preflight_from_fot(fot_path, fot_verified, &fot_detail, detected_profile)
            .await)
    }

    #[cfg(test)]
    pub async fn start_ble_ff15_ota(
        &self,
        req: &StartBleOtaRequest,
    ) -> Result<(Option<StudioSnapshotDto>, OtaStatusDto), CommandError> {
        self.start_ble_ff15_ota_with_notifier(req, None).await
    }

    pub async fn start_ble_ff15_ota_with_notifier(
        &self,
        req: &StartBleOtaRequest,
        on_snapshot_updated: Option<SnapshotNotifier>,
    ) -> Result<(Option<StudioSnapshotDto>, OtaStatusDto), CommandError> {
        if req.safety_checklist.len() != OTA_SAFETY_CHECKLIST_LEN
            || !req.safety_checklist.iter().all(|&checked| checked)
        {
            return Err(CommandError::ota_preflight_failed(
                "开始 BLE FF15 刷机前必须显式勾选全部 5 项安全确认清单（ADR-005）",
                Some(json!({ "reason": "ota_preflight_failed" })),
            ));
        }
        let trimmed_path = req.fot_path.trim().to_owned();
        if trimmed_path.is_empty() {
            return Err(CommandError::fot_validation_failed(
                "BLE FF15 OTA 固件文件路径不能为空",
                Some(
                    json!({ "reason": "invalid_size", "actualBytes": 0, "expectedBytes": FOT_SIZE }),
                ),
            ));
        }
        #[cfg(not(desktop))]
        let trimmed_path =
            ota_preflight::confine_mobile_fot_path(&trimmed_path, &self.firmware_dir)?
                .display()
                .to_string();
        let mut ota_guard = self.try_acquire_ota_guard()?;
        ota_guard.set_notifier(on_snapshot_updated.clone());
        ota_guard.mark_handshaking();
        // 串行化固件准备锁，避免并发下载/构建覆盖正在校验或交由守护进程读取的 `.fot` 文件。
        let fw_prepare_guard = self.firmware_prepare_lock.lock().await;
        let validated_fot =
            read_and_validate_ota_fot(trimmed_path.clone(), req.target_profile.as_str().to_owned())
                .await?;
        #[cfg(desktop)]
        if !self.is_preview_active()
            && !self.has_dev_mock_controller()
            && let Some(daemon) = &self.daemon_backend
        {
            let _ = self.probe_daemon_reachable(daemon).await;
        }
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let res = self
                    .start_ota_via_daemon(
                        &daemon,
                        &trimmed_path,
                        req.target_profile.as_str(),
                        &validated_fot,
                        on_snapshot_updated,
                    )
                    .await;
                drop(fw_prepare_guard);
                if res.is_ok() {
                    ota_guard.disarm();
                }
                res
            }
            ActiveBackend::Controller(ctrl) => {
                drop(fw_prepare_guard);
                self.start_ota_via_controller(
                    &ctrl,
                    validated_fot.bytes,
                    ota_guard,
                    on_snapshot_updated,
                )
                .await
            }
            ActiveBackend::Preview => {
                drop(fw_prepare_guard);
                let msg = "开发预览模式仅用于界面流程校验，未向真实 MM3A 硬件写入任何固件数据";
                let status = status_dto("preview_simulated", 0, FOT_BLOCKS, Some(msg.to_owned()));
                let updated = self.mutate(|snap| {
                    snap.ota = status.clone();
                    Ok(())
                })?;
                Ok((Some(updated), status))
            }
            ActiveBackend::None => {
                drop(fw_prepare_guard);
                if self.controller.is_some() || self.has_dev_mock_controller() {
                    let err = CommandError::ota_preflight_failed(
                        "未建立 BLE 连接，无法启动 BLE FF15 OTA 刷机",
                        Some(json!({ "reason": "ble_not_connected" })),
                    );
                    self.mark_ota_failed(on_snapshot_updated.as_ref(), err.message.clone());
                    Err(err)
                } else {
                    Err(CommandError::device_not_found(
                        "未检测到已连接的 MM3A BLE 设备，生产模式拒绝伪造 OTA 刷机",
                        Some(json!({ "reason": "ble_not_connected" })),
                    ))
                }
            }
        }
    }

    #[cfg(desktop)]
    async fn start_ota_via_daemon(
        &self,
        daemon: &mm3a_daemon::DaemonRpcBackend,
        trimmed_path: &str,
        target_profile: &str,
        validated_fot: &ota_preflight::ValidatedOtaFot,
        on_snapshot_updated: Option<SnapshotNotifier>,
    ) -> Result<(Option<StudioSnapshotDto>, OtaStatusDto), CommandError> {
        let fot_detail = format!(
            "{} B · {}",
            validated_fot.size_bytes,
            validated_fot
                .detected_profile
                .as_deref()
                .unwrap_or("unknown")
        );
        let preflight = self
            .evaluate_ota_preflight_from_fot(
                trimmed_path,
                true,
                &fot_detail,
                validated_fot.detected_profile.clone(),
            )
            .await;
        if let Err(err) = validate_daemon_ota_preflight(&preflight) {
            self.mark_ota_failed(on_snapshot_updated.as_ref(), err.message.clone());
            return Err(err);
        }
        let (_, snap) = match daemon.snapshot().await {
            Ok(pair) => pair,
            Err(err) => {
                let _ = self.fallback_on_daemon_error(&err).await;
                let cmd_err = CommandError::from(err);
                self.mark_ota_failed(on_snapshot_updated.as_ref(), cmd_err.message.clone());
                return Err(cmd_err);
            }
        };
        if let Err(err) =
            validate_ota_link_state(true, preflight.usb_disconnected, true, Some(snap.source))
        {
            self.mark_ota_failed(on_snapshot_updated.as_ref(), err.message.clone());
            return Err(err);
        }
        let current_source = snap.source;
        let receipt_path = self
            .offline_builds_dir
            .join(format!("ota-receipt-{}.json", std::process::id()));
        if let Err(err) = daemon
            .call_value(
                RpcMethod::OtaStart,
                json!({
                    "fotPath": trimmed_path,
                    "expectedSha256": validated_fot.sha256,
                    "targetProfile": target_profile,
                    "currentSource": current_source,
                    "usbCableDisconnected": preflight.usb_disconnected,
                    "acPowerStable": true,
                    "receiptPath": receipt_path.display().to_string(),
                    "postCommitHoldMs": OTA_MIN_POST_COMMIT_HOLD_MS,
                }),
                None,
            )
            .await
        {
            let _ = self.fallback_on_daemon_error(&err).await;
            return Err(err.into());
        }
        let status = status_dto("handshaking", 0, FOT_BLOCKS, None);
        let updated = self.mutate(|snap| {
            snap.ota = status.clone();
            Ok(())
        })?;
        spawn_daemon_ota_progress_tracker(
            daemon.clone(),
            Arc::clone(&self.inner),
            on_snapshot_updated,
        );
        Ok((Some(updated), status))
    }

    fn mark_ota_failed(&self, notifier: Option<&SnapshotNotifier>, message: String) {
        mark_ota_failed_inner(&self.inner, notifier, message);
    }

    async fn start_ota_via_controller(
        &self,
        ctrl: &Arc<mm3a_core::Mm3aController>,
        fot_bytes: Vec<u8>,
        mut ota_guard: StudioOtaGuard,
        on_snapshot_updated: Option<SnapshotNotifier>,
    ) -> Result<(Option<StudioSnapshotDto>, OtaStatusDto), CommandError> {
        // 调用方已持有唯一 ota_guard，直接做一次不阻塞扫描的快速原生链路刷新以感知刚拔除的 USB-C 或新连 BLE。
        if self.native_discovery_enabled() {
            let _guard = self.discovery_lock.lock().await;
            #[cfg(all(desktop, not(test)))]
            {
                let source = NativeDiscoverySource::default();
                let _ = refresh_native_transports(ctrl, &source, false).await;
            }
        }
        let (has_ble, usb_disconnected, gaia_ok, _, live_source) =
            probe_controller_ota_link(ctrl).await;
        if let Err(err) = validate_ota_link_state(has_ble, usb_disconnected, gaia_ok, live_source) {
            self.mark_ota_failed(on_snapshot_updated.as_ref(), err.message.clone());
            return Err(err);
        }
        let current_source = live_source.unwrap_or(InputSource::Usb);
        let receipt_path = self
            .offline_builds_dir
            .join(format!("ota-receipt-{}.json", std::process::id()));
        let ctx = OtaPreFlightContext {
            current_source,
            usb_cable_disconnected: usb_disconnected,
            ac_power_stable: true,
            receipt_path: Some(receipt_path),
        };
        let cfg = OtaConfig {
            post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            ..OtaConfig::default()
        };

        // 一旦通过预检进入真实硬件刷写，将 `ota_guard` 移交不可取消的后台任务全程托管：
        // 即使前端 IPC/WebView 在流式写块或 5 秒 `HoldingPostCommit` 期间取消/刷新，
        // 仍持续维持 OTA 互斥锁直至刷写与保连自然结束并推进至终态，彻底消除锁击穿与 `post_commit_hold` 永久冻结。
        let ctrl_owned = Arc::clone(ctrl);
        let inner_owned = Arc::clone(&self.inner);
        let peq_hydrated = Arc::clone(&self.peq_bands_hydrated);
        let (result_tx, result_rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (progress_tx, mut progress_rx) =
                tokio::sync::watch::channel(OtaProgress::default());
            let inner_for_watch = Arc::clone(&inner_owned);
            let notifier_for_watch = on_snapshot_updated.clone();
            let watch_task = tokio::spawn(async move {
                while progress_rx.changed().await.is_ok() {
                    let dto = map_ota_progress_to_dto(&progress_rx.borrow().clone());
                    apply_ota_status_and_notify(&inner_for_watch, notifier_for_watch.as_ref(), dto);
                }
            });
            let flash_res = ctrl_owned
                .flash_fot_ble(&fot_bytes, ctx, &cfg, Some(progress_tx))
                .await;
            let _ = watch_task.await;
            peq_hydrated.store(false, Ordering::Release);
            let outcome = match flash_res {
                Ok(report) => {
                    let mut status =
                        status_dto("completed", report.blocks_written, FOT_BLOCKS, None);
                    status.min_post_commit_hold_ms =
                        report.post_commit_hold_ms.max(OTA_MIN_POST_COMMIT_HOLD_MS);
                    let updated = apply_ota_status_and_notify(
                        &inner_owned,
                        on_snapshot_updated.as_ref(),
                        status.clone(),
                    );
                    Ok((updated, status))
                }
                Err(err) => {
                    let _ = ctrl_owned.prune_disconnected_ble().await;
                    mark_ota_failed_inner(
                        &inner_owned,
                        on_snapshot_updated.as_ref(),
                        err.to_string(),
                    );
                    Err(err.into())
                }
            };
            ota_guard.disarm();
            drop(ota_guard);
            let _ = result_tx.send(outcome);
        });

        result_rx.await.map_err(|_| {
            CommandError::internal("后台 BLE FF15 OTA 刷写任务意外中止，请检查设备状态后重试")
        })?
    }
}

async fn probe_controller_ota_link(
    ctrl: &Arc<mm3a_core::Mm3aController>,
) -> (bool, bool, bool, bool, Option<InputSource>) {
    let (has_hid, has_ble) = ctrl.transport_status().await;
    let source = if has_ble {
        if ctrl.needs_capability_probe() {
            let _ = ctrl.probe_capabilities().await;
        }
        ctrl.read_device_snapshot("1.2.5")
            .await
            .ok()
            .map(|s| s.source)
    } else {
        None
    };
    (
        has_ble,
        !has_hid,
        has_ble && source.is_some(),
        false,
        source,
    )
}

#[path = "ota_preflight.rs"]
mod ota_preflight;
#[cfg(desktop)]
use ota_preflight::validate_daemon_ota_preflight;
use ota_preflight::{
    build_ota_preflight_checks, build_ota_preflight_warnings, read_and_validate_ota_fot,
    validate_ota_link_state,
};

#[cfg(test)]
pub(crate) fn ota_preflight_warnings_for_test(
    current_track: Option<mm3a_protocol::FirmwareTrack>,
    detected_profile: Option<&str>,
) -> Vec<String> {
    build_ota_preflight_warnings(current_track, detected_profile)
}

fn status_dto(
    phase: &str,
    blocks_sent: usize,
    total_blocks: usize,
    last_error: Option<String>,
) -> OtaStatusDto {
    OtaStatusDto {
        phase: phase.to_owned(),
        blocks_sent,
        total_blocks,
        min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
        hold_remaining_ms: 0,
        last_error,
    }
}

fn map_ota_progress_to_dto(progress: &OtaProgress) -> OtaStatusDto {
    let total = progress.total_blocks.max(1);
    match progress.state {
        OtaState::PreFlightValidated
        | OtaState::VerifyingGaiaCore
        | OtaState::ReceiptSynced
        | OtaState::Authenticating
        | OtaState::Handshaking => status_dto("handshaking", progress.blocks_sent, total, None),
        OtaState::StreamingBlocks { sent, total: t } => status_dto(
            "streaming",
            sent.max(progress.blocks_sent),
            t.max(total),
            None,
        ),
        OtaState::HoldingPostCommit { hold_ms } => OtaStatusDto {
            min_post_commit_hold_ms: hold_ms.max(OTA_MIN_POST_COMMIT_HOLD_MS),
            hold_remaining_ms: progress.hold_remaining_ms,
            ..status_dto("post_commit_hold", progress.blocks_sent, total, None)
        },
        OtaState::Completed { blocks_written } => status_dto(
            "completed",
            blocks_written.max(progress.blocks_sent),
            total,
            None,
        ),
    }
}

#[cfg(desktop)]
fn map_daemon_ota_session_to_dto(session: &OtaSessionStatus) -> (OtaStatusDto, bool) {
    if session.in_progress {
        let dto = session.progress.as_ref().map_or_else(
            || status_dto("handshaking", 0, FOT_BLOCKS, None),
            map_ota_progress_to_dto,
        );
        return (dto, false);
    }
    if let Some(err) = &session.last_error {
        let (sent, total) = session
            .progress
            .as_ref()
            .map_or((0, FOT_BLOCKS), |p| (p.blocks_sent, p.total_blocks.max(1)));
        return (
            status_dto("failed", sent, total, Some(err.message.clone())),
            true,
        );
    }
    if let Some(report) = &session.last_report {
        let mut dto = status_dto("completed", report.blocks_written, FOT_BLOCKS, None);
        dto.min_post_commit_hold_ms = report.post_commit_hold_ms.max(OTA_MIN_POST_COMMIT_HOLD_MS);
        return (dto, true);
    }
    if let Some(progress) = &session.progress
        && matches!(progress.state, OtaState::Completed { .. })
    {
        return (map_ota_progress_to_dto(progress), true);
    }
    (OtaStatusDto::default(), true)
}

fn mark_ota_failed_inner(
    inner: &Arc<Mutex<StudioSnapshotDto>>,
    notifier: Option<&SnapshotNotifier>,
    message: String,
) {
    let prev = inner.lock().map_or_default(|g| g.ota.clone());
    let mut failed = status_dto(
        "failed",
        prev.blocks_sent,
        prev.total_blocks.max(1),
        Some(message),
    );
    failed.min_post_commit_hold_ms = prev
        .min_post_commit_hold_ms
        .max(OTA_MIN_POST_COMMIT_HOLD_MS);
    let _ = apply_ota_status_and_notify(inner, notifier, failed);
}

fn apply_ota_status_and_notify(
    inner: &Arc<Mutex<StudioSnapshotDto>>,
    notifier: Option<&SnapshotNotifier>,
    next_status: OtaStatusDto,
) -> Option<StudioSnapshotDto> {
    let updated = {
        let Ok(mut guard) = inner.lock() else {
            return None;
        };
        if guard.ota == next_status {
            return Some(guard.clone());
        }
        guard.ota = next_status;
        guard.revision = guard.revision.saturating_add(1);
        guard.clone()
    };
    if let Some(cb) = notifier {
        cb(&updated);
    }
    Some(updated)
}

/// 后台追踪守护进程真实 OTA 进度：独立子任务转发 `ota.progress` 事件（避免 `select!` 取消半帧读取），
/// 并以低开销定时轮询 `ota.status` 兜底捕获终态（`completed` / `failed` / `idle`）。
#[cfg(desktop)]
fn spawn_daemon_ota_progress_tracker(
    daemon: DaemonRpcBackend,
    inner: Arc<Mutex<StudioSnapshotDto>>,
    notifier: Option<SnapshotNotifier>,
) {
    tokio::spawn(async move {
        let (evt_tx, mut evt_rx) = tokio::sync::mpsc::channel(32);
        let daemon_for_events = daemon.clone();
        let event_reader = tokio::spawn(async move {
            let Ok(mut client) = daemon_for_events.connect_client().await else {
                return;
            };
            if client
                .subscribe(&[EventTopic::OtaProgress, EventTopic::DaemonWarning])
                .await
                .is_err()
            {
                return;
            }
            while let Ok(Some(evt)) = client.next_event().await {
                if evt_tx.send(evt).await.is_err() {
                    break;
                }
            }
        });

        let mut poll_ticker = tokio::time::interval(std::time::Duration::from_millis(
            OTA_TRACKER_POLL_INTERVAL_MS,
        ));
        poll_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut events_open = true;
        let mut consecutive_poll_errors: u8 = 0;

        loop {
            let mut should_poll_status = false;

            if events_open {
                tokio::select! {
                    maybe_evt = evt_rx.recv() => {
                        match maybe_evt {
                            Some(evt) if evt.topic == EventTopic::OtaProgress => {
                                if let Ok(progress) = serde_json::from_value::<OtaProgress>(evt.payload) {
                                    let dto = map_ota_progress_to_dto(&progress);
                                    let is_completed = dto.phase == "completed";
                                    apply_ota_status_and_notify(&inner, notifier.as_ref(), dto);
                                    if is_completed {
                                        break;
                                    }
                                }
                            }
                            Some(evt) if evt.topic == EventTopic::DaemonWarning => {
                                should_poll_status = true;
                            }
                            Some(_) => {}
                            None => {
                                events_open = false;
                                should_poll_status = true;
                            }
                        }
                    }
                    _ = poll_ticker.tick() => {
                        should_poll_status = true;
                    }
                }
            } else {
                poll_ticker.tick().await;
                should_poll_status = true;
            }

            if should_poll_status {
                match daemon.ota_status().await {
                    Ok(session) => {
                        consecutive_poll_errors = 0;
                        let (dto, is_terminal) = map_daemon_ota_session_to_dto(&session);
                        apply_ota_status_and_notify(&inner, notifier.as_ref(), dto);
                        if is_terminal {
                            break;
                        }
                    }
                    Err(err) => {
                        consecutive_poll_errors = consecutive_poll_errors.saturating_add(1);
                        if consecutive_poll_errors >= OTA_TRACKER_MAX_CONSECUTIVE_ERRORS {
                            let failed = {
                                let prev = inner.lock().map_or_default(|g| g.ota.clone());
                                let msg = format!(
                                    "与本地 mm3a-daemon 失去连接，无法继续追踪 OTA 进度：{err}"
                                );
                                let mut dto = status_dto(
                                    "failed",
                                    prev.blocks_sent,
                                    prev.total_blocks,
                                    Some(msg),
                                );
                                dto.min_post_commit_hold_ms = prev.min_post_commit_hold_ms;
                                dto
                            };
                            apply_ota_status_and_notify(&inner, notifier.as_ref(), failed);
                            break;
                        }
                    }
                }
            }
        }

        event_reader.abort();
    });
}
