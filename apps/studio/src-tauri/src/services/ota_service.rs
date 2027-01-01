//! `.fot` 校验/离线构建与 BLE `FF15` 安全 OTA 编排服务：
//! 所有 857 KB `.fot` 读取、CRC-16/SHA-256 校验与补丁构建均卸载至 `tokio::task::spawn_blocking`，
//! 严守 ADR-005 预检门禁与 ≥5 秒不可取消收尾保连。

use std::fs;
use std::sync::{Arc, Mutex};

use mm3a_core::{OtaConfig, OtaPreFlightContext, OtaProgress, OtaState};
#[cfg(desktop)]
use mm3a_daemon::{DaemonRpcBackend, EventTopic, OtaSessionStatus, RpcMethod};
#[cfg(all(desktop, not(test)))]
use mm3a_daemon::{NativeDiscoverySource, refresh_native_transports};
use mm3a_fot::{FOT_BLOCKS, FOT_SIZE, detect_fot_profile_from_bytes, inspect_fot};
use mm3a_protocol::InputSource;
use mm3a_protocol::constants::OTA_MIN_POST_COMMIT_HOLD_MS;
use serde_json::{Value, json};

#[cfg(desktop)]
use crate::bridge::build_offline_patch_fot_command;
use crate::bridge::inspect_fot_file_command;
#[cfg(any(desktop, test))]
use crate::dto::BuildPatchFotRequest;
use crate::dto::{
    OtaPreflightCheckItemDto, OtaPreflightDto, PatchFotInspectDto, StartBleOtaRequest,
};
use crate::error::CommandError;
use crate::services::backend_router::ActiveBackend;
#[cfg(desktop)]
use crate::services::backend_router::query_daemon_transport_status;
use crate::snapshot::{OtaStatusDto, SnapshotNotifier, StudioSnapshotDto, StudioState};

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
    /// 异步校验 `.fot` 文件（`spawn_blocking` 卸载 857 KB 读取 + 全量 CRC-16/SHA-256/XRES）。
    pub async fn inspect_fot_file_async(
        &self,
        path: String,
    ) -> Result<PatchFotInspectDto, CommandError> {
        let _ = self;
        tokio::task::spawn_blocking(move || inspect_fot_file_command(&path))
            .await
            .map_err(|err| CommandError::internal(format!("异步校验固件镜像任务异常：{err}")))?
    }

    #[cfg(test)]
    pub fn inspect_fot_file(&self, path: &str) -> Result<PatchFotInspectDto, CommandError> {
        let _ = self;
        inspect_fot_file_command(path)
    }

    /// 异步构建离线 `.fot` 补丁（`spawn_blocking` 卸载基线读取、6 重门禁打补丁、原子写盘与回读复验）。
    #[cfg(desktop)]
    pub async fn build_offline_patch_fot_async(
        &self,
        req: BuildPatchFotRequest,
    ) -> Result<PatchFotInspectDto, CommandError> {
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
        #[cfg(desktop)]
        {
            build_offline_patch_fot_command(req, &self.offline_builds_dir)
        }
        #[cfg(not(desktop))]
        {
            let _ = (self, req);
            Err(CommandError::unsupported_platform_capability(
                "offline_firmware_build",
                "unsupported_platform",
                "当前移动平台不支持离线 .fot 补丁构建，请导入已校验的固件镜像进行 BLE OTA 升级",
            ))
        }
    }

    #[allow(clippy::too_many_lines)]
    pub async fn run_ota_preflight(&self, fot_path: &str) -> Result<OtaPreflightDto, CommandError> {
        let fot_path_owned = fot_path.to_owned();
        let fot_result =
            tokio::task::spawn_blocking(move || inspect_fot_file_command(&fot_path_owned))
                .await
                .map_err(|err| {
                    CommandError::internal(format!("异步预检固件镜像任务异常：{err}"))
                })?;
        let (fot_verified, fot_detail) = match &fot_result {
            Ok(info) => (
                info.valid,
                format!("{} B · {}", info.size_bytes, info.detected_profile.as_str()),
            ),
            Err(err) => {
                let reason = err
                    .details
                    .as_ref()
                    .and_then(|d| d.get("reason"))
                    .and_then(Value::as_str)
                    .unwrap_or("fot_validation_failed");
                (false, format!("Firmware image check failed ({reason})"))
            }
        };

        let fallback_source = self.lock()?.input_source;
        let (
            ble_connected,
            usb_disconnected,
            gaia_core_verified,
            daemon_unreachable,
            current_source,
        ) = if self.is_preview_active() {
            let snap = self.lock()?;
            let usb_off = !snap.transport_mode.contains("usb");
            let ble = snap.connected && usb_off;
            (ble, usb_off, ble, false, snap.input_source)
        } else {
            #[cfg(feature = "dev-debug")]
            let dev_mock_ctrl = self.dev_debug.mock_controller();
            #[cfg(not(feature = "dev-debug"))]
            let dev_mock_ctrl: Option<Arc<mm3a_core::Mm3aController>> = None;

            if let Some(mock_ctrl) = dev_mock_ctrl {
                let (has_hid, has_ble) = mock_ctrl.transport_status().await;
                let source = if has_ble {
                    if mock_ctrl.needs_capability_probe() {
                        let _ = mock_ctrl.probe_capabilities().await;
                    }
                    mock_ctrl
                        .read_device_snapshot("1.2.5")
                        .await
                        .map_or(fallback_source, |s| s.source)
                } else {
                    fallback_source
                };
                (has_ble, !has_hid, has_ble, false, source)
            } else {
                #[cfg(desktop)]
                let daemon_result = if let Some(daemon) = &self.daemon_backend
                    && (self.probe_daemon_reachable(daemon).await || self.controller.is_none())
                {
                    Some(
                        if let Ok((hid_connected, ble_connected)) =
                            query_daemon_transport_status(daemon).await
                        {
                            let source = if ble_connected {
                                daemon
                                    .snapshot()
                                    .await
                                    .map_or(fallback_source, |(_, s)| s.source)
                            } else {
                                fallback_source
                            };
                            (ble_connected, !hid_connected, ble_connected, false, source)
                        } else {
                            self.set_daemon_reachable(false);
                            (false, false, false, true, fallback_source)
                        },
                    )
                } else {
                    None
                };
                #[cfg(not(desktop))]
                let daemon_result: Option<(bool, bool, bool, bool, InputSource)> = None;

                if let Some(res) = daemon_result {
                    res
                } else if let Some(ctrl) = &self.controller {
                    self.refresh_in_process_controller_if_enabled(ctrl, false)
                        .await;
                    let (_, has_ble_after_usb) = ctrl.transport_status().await;
                    if !has_ble_after_usb {
                        self.refresh_in_process_controller_if_enabled(ctrl, true)
                            .await;
                    }
                    let (has_hid, has_ble) = ctrl.transport_status().await;
                    let source = if has_ble {
                        if ctrl.needs_capability_probe() {
                            let _ = ctrl.probe_capabilities().await;
                        }
                        ctrl.read_device_snapshot("1.2.5")
                            .await
                            .map_or(fallback_source, |s| s.source)
                    } else {
                        fallback_source
                    };
                    (has_ble, !has_hid, has_ble, false, source)
                } else {
                    (false, true, false, false, fallback_source)
                }
            }
        };

        let in_bluetooth_mode = current_source == InputSource::Bluetooth;
        let ble_link_ready = ble_connected && in_bluetooth_mode;
        let battery_or_ac_stable = ble_connected && !daemon_unreachable;
        let ready = !daemon_unreachable
            && ble_link_ready
            && usb_disconnected
            && gaia_core_verified
            && battery_or_ac_stable
            && fot_verified;

        let blocking_reason = if !fot_verified {
            Some("fot_not_verified".to_owned())
        } else if daemon_unreachable {
            Some("daemon_unavailable".to_owned())
        } else if !ble_connected {
            Some("ble_not_connected".to_owned())
        } else if !usb_disconnected {
            Some("usb_still_connected".to_owned())
        } else if !in_bluetooth_mode {
            Some("not_in_bluetooth_mode".to_owned())
        } else if !gaia_core_verified {
            Some("gaia_core_unverified".to_owned())
        } else {
            None
        };

        let checks = vec![
            OtaPreflightCheckItemDto {
                id: "ble_link".to_owned(),
                passed: ble_link_ready,
                detail: if daemon_unreachable {
                    "Local device service is unreachable; cannot verify Bluetooth upgrade link"
                        .to_owned()
                } else if ble_link_ready {
                    "Wireless Bluetooth upgrade link ready".to_owned()
                } else if ble_connected {
                    format!(
                        "当前音箱处于{}输入源，无线固件升级仅支持蓝牙模式，请先切回蓝牙模式后再试",
                        input_source_zh_label(current_source)
                    )
                } else {
                    "Bluetooth upgrade link not connected".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "usb_unplugged".to_owned(),
                passed: usb_disconnected,
                detail: if daemon_unreachable {
                    "Local device service is unreachable; cannot verify USB-C cable status"
                        .to_owned()
                } else if usb_disconnected {
                    "USB-C data cable physically disconnected".to_owned()
                } else {
                    "USB-C cable still connected; unplug USB-C before wireless upgrade".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "gaia_core".to_owned(),
                passed: gaia_core_verified,
                detail: if daemon_unreachable {
                    "Local device service is unreachable; cannot verify speaker identity".to_owned()
                } else if gaia_core_verified {
                    "Speaker identity verified over Bluetooth (MOONDROP MM3A)".to_owned()
                } else {
                    "Speaker identity not yet verified over Bluetooth".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "ac_power".to_owned(),
                passed: battery_or_ac_stable,
                detail: if battery_or_ac_stable {
                    "AC mains supply ready (manual confirmation still required in checklist)"
                        .to_owned()
                } else {
                    "Connect MM3A over Bluetooth and confirm stable AC mains supply".to_owned()
                },
            },
            OtaPreflightCheckItemDto {
                id: "fot_gate".to_owned(),
                passed: fot_verified,
                detail: fot_detail,
            },
        ];

        tracing::info!(
            ready,
            fot_verified,
            ble_connected,
            usb_disconnected,
            blocking_reason = ?blocking_reason,
            "完成 BLE FF15 OTA 预检"
        );

        Ok(OtaPreflightDto {
            ready,
            fot_path: fot_path.to_owned(),
            ble_connected,
            usb_disconnected,
            gaia_core_verified,
            battery_or_ac_stable,
            fot_verified,
            checks,
            blocking_reason,
        })
    }

    #[cfg(test)]
    pub async fn start_ble_ff15_ota(
        &self,
        req: &StartBleOtaRequest,
    ) -> Result<(Option<StudioSnapshotDto>, OtaStatusDto), CommandError> {
        self.start_ble_ff15_ota_with_notifier(req, None).await
    }

    #[allow(clippy::too_many_lines)]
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
                Some(json!({
                    "reason": "invalid_size",
                    "actualBytes": 0,
                    "expectedBytes": FOT_SIZE,
                })),
            ));
        }

        let expected_profile = req.target_profile.as_str().to_owned();
        let path_for_read = trimmed_path.clone();
        // 将 857 KB .fot 磁盘读取、全量 E-10/CRC-16/XRES 门禁与档位交叉核验卸载至阻塞线程池。
        let fot_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, CommandError> {
            let bytes = fs::read(&path_for_read).map_err(|err| {
                CommandError::fot_validation_failed(
                    format!("无法读取待刷写固件 `{path_for_read}`：{err}"),
                    Some(json!({ "reason": "fot_io_error" })),
                )
            })?;
            let _ = inspect_fot(&bytes)?;
            let (detected_profile, _) = detect_fot_profile_from_bytes(&bytes)?;
            if let Some(detected) = detected_profile
                && detected != expected_profile
            {
                return Err(CommandError::fot_validation_failed(
                    format!(
                        "目标刷机档位（{expected_profile}）与实测 .fot 镜像档位（{detected}）冲突，已拦截以防误刷"
                    ),
                    Some(json!({
                        "reason": "ota_target_profile_mismatch",
                        "targetProfile": expected_profile,
                        "detectedProfile": detected,
                    })),
                ));
            }
            Ok(bytes)
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步读取与校验 OTA 固件任务异常：{err}")))??;

        // 刷机启动前对桌面守护进程做一次低频状态确认，确保最新可用通道参与路由。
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
                let preflight = self.run_ota_preflight(&trimmed_path).await?;
                if preflight.blocking_reason.as_deref() == Some("daemon_unavailable") {
                    return Err(CommandError::daemon_unavailable(
                        "本地 mm3a-daemon 守护进程不可达，无法启动 BLE FF15 OTA 刷机",
                        Some(json!({ "reason": "daemon_unavailable" })),
                    ));
                }
                if !preflight.ble_connected {
                    return Err(CommandError::ota_preflight_failed(
                        "未建立 BLE 连接，无法启动 BLE FF15 OTA 刷机",
                        Some(json!({ "reason": "ble_not_connected" })),
                    ));
                }
                if !preflight.usb_disconnected {
                    return Err(CommandError::ota_preflight_failed(
                        "检测到 USB-C HID 线缆仍处于连接状态，请先拔掉 USB-C 线缆后再进行 BLE FF15 OTA 刷机（ADR-005）",
                        Some(json!({ "reason": "usb_still_connected" })),
                    ));
                }
                if preflight.blocking_reason.as_deref() == Some("not_in_bluetooth_mode") {
                    return Err(CommandError::ota_preflight_failed(
                        "当前音箱未处于蓝牙模式，请先切回蓝牙模式后再启动无线固件升级",
                        Some(json!({ "reason": "not_in_bluetooth_mode" })),
                    ));
                }
                if !preflight.ready {
                    return Err(CommandError::ota_preflight_failed(
                        "BLE FF15 OTA 刷前安全预检未通过",
                        Some(json!({
                            "reason": preflight
                                .blocking_reason
                                .as_deref()
                                .unwrap_or("ota_preflight_failed"),
                        })),
                    ));
                }

                let current_source = daemon
                    .snapshot()
                    .await
                    .map_or_else(|_| InputSource::Bluetooth, |(_, s)| s.source);
                let receipt_path = self
                    .offline_builds_dir
                    .join(format!("ota-receipt-{}.json", std::process::id()));
                if let Err(err) = daemon
                    .call_value(
                        RpcMethod::OtaStart,
                        json!({
                            "fotPath": trimmed_path,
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
                let status = OtaStatusDto {
                    phase: "handshaking".to_owned(),
                    blocks_sent: 0,
                    total_blocks: FOT_BLOCKS,
                    min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                    hold_remaining_ms: 0,
                    last_error: None,
                };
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
            ActiveBackend::Controller(ctrl) => {
                if self.native_discovery_enabled() && !self.is_ota_active() {
                    let _guard = self.discovery_lock.lock().await;
                    #[cfg(all(desktop, not(test)))]
                    {
                        let source = NativeDiscoverySource::default();
                        let _ = refresh_native_transports(&ctrl, &source, false).await;
                    }
                }
                let (has_hid, has_ble) = ctrl.transport_status().await;
                if !has_ble {
                    return Err(CommandError::device_not_found(
                        "未建立 BLE 连接，无法启动 BLE FF15 OTA 刷机",
                        Some(json!({ "reason": "ble_not_connected" })),
                    ));
                }
                let current_source = self.lock()?.input_source;
                let receipt_path = self
                    .offline_builds_dir
                    .join(format!("ota-receipt-{}.json", std::process::id()));
                let ctx = OtaPreFlightContext {
                    current_source,
                    usb_cable_disconnected: !has_hid,
                    ac_power_stable: true,
                    receipt_path: Some(receipt_path),
                };
                let cfg = OtaConfig {
                    post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                    ..OtaConfig::default()
                };
                let (progress_tx, mut progress_rx) =
                    tokio::sync::watch::channel(OtaProgress::default());
                let inner_for_watch = Arc::clone(&self.inner);
                let notifier_for_watch = on_snapshot_updated.clone();
                let watch_task = tokio::spawn(async move {
                    while progress_rx.changed().await.is_ok() {
                        let latest = progress_rx.borrow().clone();
                        let dto = map_ota_progress_to_dto(&latest);
                        apply_ota_status_and_notify(
                            &inner_for_watch,
                            notifier_for_watch.as_ref(),
                            dto,
                        );
                    }
                });
                let flash_res = ctrl
                    .flash_fot_ble(&fot_bytes, ctx, &cfg, Some(progress_tx))
                    .await;
                let _ = watch_task.await;
                let report = match flash_res {
                    Ok(report) => report,
                    Err(err) => {
                        // 刷写中途任意失败必须显式推进至 failed 终态，避免 snap.ota 滞留
                        // handshaking/streaming 导致主窗退出拦截与 UI 控件永久锁死。
                        let prev = self.inner.lock().map_or_default(|g| g.ota.clone());
                        let failed = OtaStatusDto {
                            phase: "failed".to_owned(),
                            blocks_sent: prev.blocks_sent,
                            total_blocks: prev.total_blocks.max(1),
                            min_post_commit_hold_ms: prev
                                .min_post_commit_hold_ms
                                .max(OTA_MIN_POST_COMMIT_HOLD_MS),
                            hold_remaining_ms: 0,
                            last_error: Some(err.to_string()),
                        };
                        apply_ota_status_and_notify(
                            &self.inner,
                            on_snapshot_updated.as_ref(),
                            failed,
                        );
                        return Err(err.into());
                    }
                };
                let status = OtaStatusDto {
                    phase: "completed".to_owned(),
                    blocks_sent: report.blocks_written,
                    total_blocks: FOT_BLOCKS,
                    min_post_commit_hold_ms: report
                        .post_commit_hold_ms
                        .max(OTA_MIN_POST_COMMIT_HOLD_MS),
                    hold_remaining_ms: 0,
                    last_error: None,
                };
                let updated = self.mutate(|snap| {
                    snap.ota = status.clone();
                    Ok(())
                })?;
                Ok((Some(updated), status))
            }
            ActiveBackend::Preview => {
                // 仅开发预览模式边界：绝不伪造真实硬件已完成 1674/1674 刷写或提前切换固件轨道。
                let status = OtaStatusDto {
                    phase: "preview_simulated".to_owned(),
                    blocks_sent: 0,
                    total_blocks: FOT_BLOCKS,
                    min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                    hold_remaining_ms: 0,
                    last_error: Some(
                        "开发预览模式仅用于界面流程校验，未向真实 MM3A 硬件写入任何固件数据"
                            .to_owned(),
                    ),
                };
                let updated = self.mutate(|snap| {
                    snap.ota = status.clone();
                    Ok(())
                })?;
                Ok((Some(updated), status))
            }
            ActiveBackend::None => Err(CommandError::device_not_found(
                "未检测到已连接的 MM3A BLE 设备，生产模式拒绝伪造 OTA 刷机",
                Some(json!({ "reason": "ble_not_connected" })),
            )),
        }
    }
}

fn map_ota_progress_to_dto(progress: &OtaProgress) -> OtaStatusDto {
    let total_blocks = progress.total_blocks.max(1);
    match progress.state {
        OtaState::PreFlightValidated
        | OtaState::VerifyingGaiaCore
        | OtaState::ReceiptSynced
        | OtaState::Authenticating
        | OtaState::Handshaking => OtaStatusDto {
            phase: "handshaking".to_owned(),
            blocks_sent: progress.blocks_sent,
            total_blocks,
            min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            hold_remaining_ms: 0,
            last_error: None,
        },
        OtaState::StreamingBlocks { sent, total } => OtaStatusDto {
            phase: "streaming".to_owned(),
            blocks_sent: sent.max(progress.blocks_sent),
            total_blocks: total.max(total_blocks),
            min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            hold_remaining_ms: 0,
            last_error: None,
        },
        OtaState::HoldingPostCommit { hold_ms } => OtaStatusDto {
            phase: "post_commit_hold".to_owned(),
            blocks_sent: progress.blocks_sent,
            total_blocks,
            min_post_commit_hold_ms: hold_ms.max(OTA_MIN_POST_COMMIT_HOLD_MS),
            hold_remaining_ms: progress.hold_remaining_ms,
            last_error: None,
        },
        OtaState::Completed { blocks_written } => OtaStatusDto {
            phase: "completed".to_owned(),
            blocks_sent: blocks_written.max(progress.blocks_sent),
            total_blocks,
            min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            hold_remaining_ms: 0,
            last_error: None,
        },
    }
}

#[cfg(desktop)]
fn map_daemon_ota_session_to_dto(session: &OtaSessionStatus) -> (OtaStatusDto, bool) {
    if session.in_progress {
        if let Some(progress) = &session.progress {
            return (map_ota_progress_to_dto(progress), false);
        }
        return (
            OtaStatusDto {
                phase: "handshaking".to_owned(),
                blocks_sent: 0,
                total_blocks: FOT_BLOCKS,
                min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                hold_remaining_ms: 0,
                last_error: None,
            },
            false,
        );
    }

    if let Some(err) = &session.last_error {
        let (blocks_sent, total_blocks) = session
            .progress
            .as_ref()
            .map_or((0, FOT_BLOCKS), |p| (p.blocks_sent, p.total_blocks.max(1)));
        return (
            OtaStatusDto {
                phase: "failed".to_owned(),
                blocks_sent,
                total_blocks,
                min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                hold_remaining_ms: 0,
                last_error: Some(err.message.clone()),
            },
            true,
        );
    }

    if let Some(report) = &session.last_report {
        return (
            OtaStatusDto {
                phase: "completed".to_owned(),
                blocks_sent: report.blocks_written,
                total_blocks: FOT_BLOCKS,
                min_post_commit_hold_ms: report
                    .post_commit_hold_ms
                    .max(OTA_MIN_POST_COMMIT_HOLD_MS),
                hold_remaining_ms: 0,
                last_error: None,
            },
            true,
        );
    }

    if let Some(progress) = &session.progress
        && matches!(progress.state, OtaState::Completed { .. })
    {
        return (map_ota_progress_to_dto(progress), true);
    }

    (OtaStatusDto::default(), true)
}

fn apply_ota_status_and_notify(
    inner: &Arc<Mutex<StudioSnapshotDto>>,
    notifier: Option<&SnapshotNotifier>,
    next_status: OtaStatusDto,
) {
    let updated = {
        let Ok(mut guard) = inner.lock() else {
            return;
        };
        if guard.ota == next_status {
            return;
        }
        guard.ota = next_status;
        guard.revision = guard.revision.saturating_add(1);
        guard.clone()
    };
    if let Some(cb) = notifier {
        cb(&updated);
    }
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
                                OtaStatusDto {
                                    phase: "failed".to_owned(),
                                    blocks_sent: prev.blocks_sent,
                                    total_blocks: prev.total_blocks,
                                    min_post_commit_hold_ms: prev.min_post_commit_hold_ms,
                                    hold_remaining_ms: 0,
                                    last_error: Some(format!(
                                        "与本地 mm3a-daemon 失去连接，无法继续追踪 OTA 进度：{err}"
                                    )),
                                }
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
