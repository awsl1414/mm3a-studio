//! 传输层发现、能力探测复用、控制错误收敛与开发预览轨道切换。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mm3a_core::{CoreError, Mm3aController};
#[cfg(all(desktop, not(test)))]
use mm3a_daemon::{NativeDiscoverySource, refresh_native_transports};
use mm3a_protocol::{DeviceCapabilities, FirmwareTrack};
use serde_json::json;

use super::switch::INPUT_SWITCH_PROACTIVE_BLE_DELAY_MS;
use crate::error::{CommandError, ErrorCode, TransportErrorChannel};
use crate::services::discovery_loop::{
    request_input_switch_handoff_reattach, schedule_proactive_ble_discovery_after,
};
use crate::snapshot::{StudioSnapshotDto, StudioState, firmware_version_for_track};

/// 纯 BLE 模式下允许连续 `ble_timeout` 且轻探活验证失活后才驱逐健康连接句柄的阈值。
const MAX_CONSECUTIVE_BLE_TIMEOUTS_BEFORE_EVICT: u32 = 3;
/// 单链路 USB HID 连续瞬态超时驱逐阈值（防单次 250 ms 固件忙超时误判断连）。
const MAX_CONSECUTIVE_HID_TIMEOUTS_BEFORE_EVICT: u32 = 2;
/// 能力探测遇单次 `TransportError::Timeout` 后的短退避复探延迟（覆盖 USB 切入与 ACM 重载窗）。
const PROBE_TRANSIENT_TIMEOUT_RETRY_DELAY_MS: u64 = 180;

struct ConnectionBleScanGuard<'a>(&'a AtomicBool);

impl Drop for ConnectionBleScanGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl StudioState {
    pub(crate) async fn refresh_in_process_controller_if_enabled(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_ble_scan: bool,
    ) {
        if self.native_discovery_enabled() && !self.is_ota_active() {
            let _guard = self.discovery_lock.lock().await;
            // 获取发现锁后二次复核 OTA 锁与实时传输状态，消除排队期间启动 OTA 的 TOCTOU 竞态。
            if self.is_ota_active() {
                return;
            }
            let (cur_hid, cur_ble) = ctrl.transport_status().await;
            let effective_allow_ble_scan = allow_ble_scan && !cur_hid && !cur_ble;
            let _ble_guard = if effective_allow_ble_scan {
                self.ble_scan_in_progress.store(true, Ordering::Release);
                Some(ConnectionBleScanGuard(&self.ble_scan_in_progress))
            } else {
                None
            };
            #[cfg(all(desktop, not(test)))]
            {
                let source = NativeDiscoverySource::default();
                let _ = refresh_native_transports(ctrl, &source, effective_allow_ble_scan).await;
            }
            #[cfg(all(target_os = "ios", not(test)))]
            {
                if effective_allow_ble_scan {
                    let _ =
                        crate::services::mobile_discovery::refresh_mobile_ble_transports_locked(
                            ctrl,
                            self,
                            crate::services::mobile_discovery::DEFAULT_MOBILE_BLE_SCAN_TIMEOUT,
                        )
                        .await;
                }
            }
            #[cfg(not(any(all(desktop, not(test)), all(target_os = "ios", not(test)))))]
            {
                let _ = (ctrl, effective_allow_ble_scan);
            }
        }
    }

    pub(super) async fn probe_or_reuse_controller_capabilities(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_native_discovery: bool,
    ) -> Result<Option<DeviceCapabilities>, CommandError> {
        // 同一连接代际内已探测确认的能力轨道直接复用，并依赖控制器锁内双重检查消除并发冷启重复探测。
        let first_err = match ctrl.probe_capabilities_if_needed().await {
            Ok(caps) => {
                self.reset_consecutive_hid_timeouts();
                return Ok(Some(caps));
            }
            Err(
                CoreError::NoTransportConnected
                | CoreError::HidNotConnected
                | CoreError::BleNotConnected,
            ) => return Ok(None),
            Err(err) => err,
        };

        // 单次瞬态 Timeout（例如固件切入 USB 400 ms / ACM 重载 300 ms 短忙窗口）：
        // 退避 180 ms 复探一次再决定是否驱逐，彻底消除单次超时导致的「时连得上，时连不上」。
        let final_err = if matches!(
            first_err,
            CoreError::Transport(mm3a_transport::TransportError::Timeout { .. })
        ) {
            tokio::time::sleep(std::time::Duration::from_millis(
                PROBE_TRANSIENT_TIMEOUT_RETRY_DELAY_MS,
            ))
            .await;
            match ctrl.probe_capabilities_if_needed().await {
                Ok(caps) => {
                    self.reset_consecutive_hid_timeouts();
                    return Ok(Some(caps));
                }
                Err(
                    CoreError::NoTransportConnected
                    | CoreError::HidNotConnected
                    | CoreError::BleNotConnected,
                ) => return Ok(None),
                Err(retry_err) => retry_err,
            }
        } else {
            first_err
        };

        if matches!(final_err, CoreError::Transport(_))
            && !final_err.is_identity_rejected()
            && allow_native_discovery
        {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            let cmd_err = CommandError::from(final_err);
            let channel = cmd_err.transport_channel();
            // 双链路下仅驱逐失败单通道并在健康对端链路重试能力探测，严禁连杀健康 BLE/HID；
            // 重试时若触发 ADR-007 身份拒绝错误必须如实透传，严禁静默吞掉。
            if has_hid && has_ble && channel != Some(TransportErrorChannel::Ble) {
                ctrl.detach_hid().await;
                self.reset_consecutive_hid_timeouts();
                return match ctrl.probe_capabilities_if_needed().await {
                    Ok(caps) => Ok(Some(caps)),
                    Err(retry_err) if retry_err.is_identity_rejected() => Err(retry_err.into()),
                    Err(_) => Ok(None),
                };
            }
            if has_hid && has_ble && channel == Some(TransportErrorChannel::Ble) {
                ctrl.detach_ble().await;
                self.reset_consecutive_ble_timeouts();
                return match ctrl.probe_capabilities_if_needed().await {
                    Ok(caps) => Ok(Some(caps)),
                    Err(retry_err) if retry_err.is_identity_rejected() => Err(retry_err.into()),
                    Err(_) => Ok(None),
                };
            }
            if !self.is_in_input_switch_grace_window() {
                if has_hid && !has_ble {
                    ctrl.detach_hid().await;
                    self.reset_consecutive_hid_timeouts();
                } else if has_ble && !has_hid {
                    ctrl.detach_ble().await;
                    self.reset_consecutive_ble_timeouts();
                } else {
                    self.release_controller_transports().await;
                }
            }
            return Ok(None);
        }

        Err(final_err.into())
    }

    /// 显式开发预览轨道切换：仅当 `allow_preview == true`（Debug 构建或测试显式开启）时生效，生产构建硬拒绝。
    pub fn set_firmware_track_preview(
        &self,
        track: FirmwareTrack,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if !self.allow_preview {
            return Err(CommandError::invalid_args(
                "生产构建已禁用固件轨道预览模拟（请连接真实 MM3A 硬件）",
                Some(json!({ "reason": "preview_disabled_in_production" })),
            ));
        }
        if let Ok(mut flag) = self.preview_active.lock() {
            *flag = true;
        }
        self.set_peq_bands_hydrated(false);
        self.mutate(|snap| {
            snap.connected = true;
            snap.connection_phase = crate::snapshot::ConnectionPhase::Connected;
            snap.discovery_hint = None;
            snap.transport_mode = if snap.platform.supports_usb_hid {
                "preview_usb_hid".to_owned()
            } else {
                "preview_ble_gatt".to_owned()
            };
            snap.can_control_off_timer = snap.platform.supports_usb_hid;
            snap.firmware_track = track;
            firmware_version_for_track(track).clone_into(&mut snap.firmware_version);
            let mut caps = DeviceCapabilities::for_track(track);
            if track != FirmwareTrack::Stock125 {
                caps.firmware_build_rev = Some(mm3a_fot::bundled_v2_build_revision());
            }
            snap.capabilities = caps;
            snap.refresh_firmware_update();
            snap.refresh_stream();
            Ok(())
        })
    }

    fn downgrade_snapshot_after_channel_eviction(
        &self,
        remaining_mode: &str,
        has_hid: bool,
        prev_rev: u64,
    ) -> Option<StudioSnapshotDto> {
        let updated = self
            .apply_or_keep_snapshot(|snap| {
                snap.connected = true;
                remaining_mode.clone_into(&mut snap.transport_mode);
                snap.can_control_off_timer = has_hid;
            })
            .ok()?;
        (updated.revision != prev_rev).then_some(updated)
    }

    async fn reconcile_ble_timeout_on_controller(
        &self,
        ctrl: &Arc<Mm3aController>,
        has_hid: bool,
        has_ble: bool,
        prev_rev: u64,
    ) -> Option<StudioSnapshotDto> {
        // 主动切源宽限期内允许固件短时忙无响应，不累计驱逐计数也不广播离线或降级。
        if self.is_in_input_switch_grace_window() {
            return None;
        }
        if !has_ble {
            return None;
        }
        // 单次超时仅可能是固件短暂忙（无论纯 BLE 还是双链路），必须连续 >= 3 次硬超时且轻探活失败后才驱逐 BLE。
        let streak = self.consecutive_ble_timeouts.fetch_add(1, Ordering::AcqRel) + 1;
        if streak < MAX_CONSECUTIVE_BLE_TIMEOUTS_BEFORE_EVICT {
            return None;
        }
        if ctrl.is_ble_responsive().await {
            self.reset_consecutive_ble_timeouts();
            return None;
        }
        self.reset_consecutive_ble_timeouts();
        if has_hid {
            // 双链路下确认 BLE 失活后仅驱逐 BLE 句柄并平滑降级为 usb_hid，不误断整机。
            ctrl.detach_ble().await;
            return self.downgrade_snapshot_after_channel_eviction("usb_hid", true, prev_rev);
        }
        if self.native_discovery_enabled() {
            self.release_controller_transports().await;
        } else {
            ctrl.detach_ble().await;
        }
        let updated = self.transition_disconnected_if_needed().ok()?;
        (updated.revision != prev_rev).then_some(updated)
    }

    async fn reconcile_controller_transport_io(
        &self,
        ctrl: &Arc<Mm3aController>,
        err: &CommandError,
        prev_rev: u64,
    ) -> Option<StudioSnapshotDto> {
        let _ = ctrl.prune_disconnected_ble().await;
        let (has_hid, has_ble) = ctrl.transport_status().await;
        let in_grace = self.is_in_input_switch_grace_window();

        if !has_hid && !has_ble {
            if in_grace {
                request_input_switch_handoff_reattach(self.input_switch_grace_remaining_ms());
                return None;
            }
            self.reset_consecutive_ble_timeouts();
            let updated = self.transition_disconnected_if_needed().ok()?;
            return (updated.revision != prev_rev).then_some(updated);
        }
        if err.is_ble_timeout() {
            return self
                .reconcile_ble_timeout_on_controller(ctrl, has_hid, has_ble, prev_rev)
                .await;
        }

        let failed_channel = err.transport_channel();
        // 单通道精准驱逐：有健康对端链路时仅卸故障通道并平滑降级 transport_mode，严禁连杀健康链路或闪断。
        if failed_channel == Some(TransportErrorChannel::Hid) && has_ble {
            ctrl.detach_hid().await;
            return self.downgrade_snapshot_after_channel_eviction("ble_gaia", false, prev_rev);
        }
        if failed_channel == Some(TransportErrorChannel::Ble) && has_hid {
            ctrl.detach_ble().await;
            self.reset_consecutive_ble_timeouts();
            return self.downgrade_snapshot_after_channel_eviction("usb_hid", true, prev_rev);
        }
        // 双链路但错误未标明通道：先探活 BLE，健康则仅卸 HID 避免误杀双链。
        if has_hid && has_ble && (in_grace || ctrl.is_ble_responsive().await) {
            ctrl.detach_hid().await;
            return self.downgrade_snapshot_after_channel_eviction("ble_gaia", false, prev_rev);
        }

        // 无可用对端链路：若仍在主动切源宽限期内，卸掉死通道并抑制假离线，交由 300 ms 快速重挂循环收敛。
        if in_grace {
            if failed_channel == Some(TransportErrorChannel::Hid) && has_hid {
                ctrl.detach_hid().await;
                schedule_proactive_ble_discovery_after(INPUT_SWITCH_PROACTIVE_BLE_DELAY_MS);
            } else if failed_channel == Some(TransportErrorChannel::Ble) && has_ble {
                ctrl.detach_ble().await;
            }
            request_input_switch_handoff_reattach(self.input_switch_grace_remaining_ms());
            return None;
        }

        // 单链路 USB HID 瞬态超时防抖：若未确认物理拔出，要求连续 >= 2 次超时才卸载句柄并收敛离线，
        // 避免固件短忙引起的单次 250 ms 超时导致前端瞬间闪断。
        if has_hid
            && !has_ble
            && !in_grace
            && err.is_transient_timeout()
            && failed_channel != Some(TransportErrorChannel::Ble)
        {
            #[cfg(all(desktop, not(test)))]
            let physically_absent =
                mm3a_daemon::discovery::is_any_mm3a_hid_present().await == Some(false);
            #[cfg(not(all(desktop, not(test))))]
            let physically_absent = false;

            if !physically_absent {
                let streak = self.consecutive_hid_timeouts.fetch_add(1, Ordering::AcqRel) + 1;
                if streak < MAX_CONSECUTIVE_HID_TIMEOUTS_BEFORE_EVICT {
                    return None;
                }
            }
            self.reset_consecutive_hid_timeouts();
        }

        // 无论是否启用自动原生发现，单链路发生不可恢复 TransportIo 时均应卸载死句柄并收敛离线态，防止僵尸在线。
        self.release_controller_transports().await;
        let updated = self.transition_disconnected_if_needed().ok()?;
        (updated.revision != prev_rev).then_some(updated)
    }

    async fn has_other_live_link_for_missing_channel(
        &self,
        reason: &str,
        active_ctrl: Option<&Arc<Mm3aController>>,
    ) -> bool {
        if let Some(ctrl) = active_ctrl {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            return (reason == "hid_not_connected" && has_ble)
                || (reason == "ble_not_connected" && has_hid);
        }
        self.snapshot().is_ok_and(|snap| {
            snap.connected
                && ((reason == "hid_not_connected"
                    && (snap.transport_mode == "ble_gaia" || !snap.can_control_off_timer))
                    || (reason == "ble_not_connected"
                        && (snap.transport_mode == "usb_hid"
                            || snap.transport_mode == "usb_hid+ble_gaia"
                            || snap.can_control_off_timer)))
        })
    }

    /// 实时硬件控制失败后核对传输链路是否已真实断连并立刻收敛离线态，
    /// 避免缓存滞留 `connected = true` 造成前端“顶栏绿灯 + 按钮无效”僵尸态。
    pub(crate) async fn reconcile_after_control_error(
        &self,
        err: &CommandError,
    ) -> Option<StudioSnapshotDto> {
        if self.is_preview_active() || self.is_ota_active() {
            return None;
        }
        let reason = err.detail_reason().unwrap_or("");

        // 非断连类硬件/社区/OTA 保护错误绝不误判为设备离线。
        if matches!(
            reason,
            "ble_guard_non_bt_rejected"
                | "acm8625s_i2c_nack"
                | "ota_in_progress_blocked"
                | "community_network_error"
                | "community_rate_limited"
                | "community_server_error"
        ) || !matches!(
            err.code,
            ErrorCode::TransportIo | ErrorCode::DeviceNotFound | ErrorCode::DaemonUnavailable
        ) {
            return None;
        }

        let active_ctrl: Option<Arc<Mm3aController>> = {
            #[cfg(feature = "dev-debug")]
            let dev_mock = self.dev_debug.mock_controller();
            #[cfg(not(feature = "dev-debug"))]
            let dev_mock: Option<Arc<Mm3aController>> = None;

            if let Some(mock) = dev_mock {
                Some(mock)
            } else {
                #[cfg(desktop)]
                let daemon_owns_transport =
                    self.daemon_backend.is_some() && self.daemon_reachable.load(Ordering::Acquire);
                #[cfg(not(desktop))]
                let daemon_owns_transport = false;

                if daemon_owns_transport {
                    None
                } else {
                    self.controller.clone()
                }
            }
        };

        // 仅缺单条通道时（例如纯 BLE 下误触仅 USB 指令报 hid_not_connected），另一条链路仍在线则保持在线。
        if (reason == "hid_not_connected" || reason == "ble_not_connected")
            && self
                .has_other_live_link_for_missing_channel(reason, active_ctrl.as_ref())
                .await
        {
            return None;
        }

        let prev_rev = self.snapshot_revision();
        match err.code {
            ErrorCode::DaemonUnavailable => {
                self.clear_input_switch_grace_window();
                if let Some(ref ctrl) = active_ctrl {
                    let _ = ctrl.prune_disconnected_ble().await;
                }
                let updated = self.transition_disconnected_if_needed().ok()?;
                (updated.revision != prev_rev).then_some(updated)
            }
            ErrorCode::DeviceNotFound => {
                if let Some(ref ctrl) = active_ctrl {
                    let _ = ctrl.prune_disconnected_ble().await;
                }
                if self.is_in_input_switch_grace_window()
                    && self.snapshot().is_ok_and(|snap| snap.connected)
                {
                    request_input_switch_handoff_reattach(self.input_switch_grace_remaining_ms());
                    return None;
                }
                let updated = self.transition_disconnected_if_needed().ok()?;
                (updated.revision != prev_rev).then_some(updated)
            }
            ErrorCode::TransportIo => {
                if let Some(ref ctrl) = active_ctrl {
                    return self
                        .reconcile_controller_transport_io(ctrl, err, prev_rev)
                        .await;
                }

                #[cfg(desktop)]
                if self.daemon_backend.is_some() {
                    if self.is_in_input_switch_grace_window() {
                        request_input_switch_handoff_reattach(
                            self.input_switch_grace_remaining_ms(),
                        );
                        return None;
                    }
                    if err.is_ble_timeout() {
                        let streak =
                            self.consecutive_ble_timeouts.fetch_add(1, Ordering::AcqRel) + 1;
                        if streak < MAX_CONSECUTIVE_BLE_TIMEOUTS_BEFORE_EVICT {
                            return None;
                        }
                        self.reset_consecutive_ble_timeouts();
                    }
                    let updated = self.refresh_snapshot_with_ble_scan(false).await.ok()?;
                    return (updated.revision != prev_rev).then_some(updated);
                }
                None
            }
            _ => None,
        }
    }

    #[cfg(any(desktop, test))]
    pub(super) async fn finalize_control_result(
        &self,
        res: Result<StudioSnapshotDto, CommandError>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        match res {
            Ok(snap) => {
                self.reset_consecutive_ble_timeouts();
                self.reset_consecutive_hid_timeouts();
                Ok(snap)
            }
            Err(err) => {
                let _ = self.reconcile_after_control_error(&err).await;
                Err(err)
            }
        }
    }
}
