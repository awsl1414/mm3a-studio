//! 传输层发现、能力探测复用、控制错误收敛与开发预览轨道切换。

use std::sync::Arc;
use std::sync::atomic::Ordering;

use mm3a_core::{CoreError, Mm3aController};
#[cfg(all(desktop, not(test)))]
use mm3a_daemon::{NativeDiscoverySource, refresh_native_transports};
use mm3a_protocol::{DeviceCapabilities, FirmwareTrack};
use serde_json::{Value, json};

use crate::error::{CommandError, ErrorCode};
use crate::snapshot::{StudioSnapshotDto, StudioState, firmware_version_for_track};

/// 纯 BLE 模式下允许连续 `ble_timeout` 且轻探活验证失活后才驱逐健康连接句柄的阈值。
const MAX_CONSECUTIVE_BLE_TIMEOUTS_BEFORE_EVICT: u32 = 3;

impl StudioState {
    pub(crate) async fn refresh_in_process_controller_if_enabled(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_ble_scan: bool,
    ) {
        if self.native_discovery_enabled() && !self.is_ota_active() {
            let _guard = self.discovery_lock.lock().await;
            #[cfg(all(desktop, not(test)))]
            {
                let source = NativeDiscoverySource::default();
                let _ = refresh_native_transports(ctrl, &source, allow_ble_scan).await;
            }
            #[cfg(not(all(desktop, not(test))))]
            {
                let _ = (ctrl, allow_ble_scan);
            }
        }
    }

    pub(super) async fn probe_or_reuse_controller_capabilities(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_native_discovery: bool,
    ) -> Result<Option<DeviceCapabilities>, CommandError> {
        // 同一连接代际内已探测确认的能力轨道直接复用，并依赖控制器锁内双重检查消除并发冷启重复探测。
        match ctrl.probe_capabilities_if_needed().await {
            Ok(caps) => Ok(Some(caps)),
            Err(
                CoreError::NoTransportConnected
                | CoreError::HidNotConnected
                | CoreError::BleNotConnected,
            ) => Ok(None),
            Err(err)
                if matches!(err, CoreError::Transport(_))
                    && !err.is_identity_rejected()
                    && allow_native_discovery =>
            {
                self.release_controller_transports().await;
                Ok(None)
            }
            Err(err) => Err(err.into()),
        }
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
            snap.transport_mode = if snap.platform.supports_usb_hid {
                "preview_usb_hid".to_owned()
            } else {
                "preview_ble_gatt".to_owned()
            };
            snap.can_control_off_timer = snap.platform.supports_usb_hid;
            snap.firmware_track = track;
            firmware_version_for_track(track).clone_into(&mut snap.firmware_version);
            snap.capabilities = DeviceCapabilities::for_track(track);
            snap.refresh_stream();
            Ok(())
        })
    }

    async fn reconcile_ble_timeout_on_controller(
        &self,
        ctrl: &Arc<Mm3aController>,
        has_hid: bool,
        has_ble: bool,
        prev_rev: u64,
    ) -> Option<StudioSnapshotDto> {
        // 双链路下若仅 BLE 超时而 USB HID 仍在线，只驱逐 BLE 句柄不误断整机。
        if has_hid {
            if self.native_discovery_enabled() {
                ctrl.detach_ble().await;
            }
            self.reset_consecutive_ble_timeouts();
            return None;
        }
        // 纯 BLE 下底层连接原子位仍为 true：单次超时仅是切源期间固件忙，严禁主动踢断健康连接；
        // 仅当连续 >= 3 次硬超时且轻探活 F31 op 0x07 失败时才驱逐句柄并收敛离线态。
        if has_ble {
            let streak = self.consecutive_ble_timeouts.fetch_add(1, Ordering::AcqRel) + 1;
            if streak < MAX_CONSECUTIVE_BLE_TIMEOUTS_BEFORE_EVICT {
                return None;
            }
            if ctrl.is_ble_responsive().await {
                self.reset_consecutive_ble_timeouts();
                return None;
            }
            self.reset_consecutive_ble_timeouts();
            if self.native_discovery_enabled() {
                self.release_controller_transports().await;
            } else {
                ctrl.detach_ble().await;
            }
            let updated = self.transition_disconnected_if_needed().ok()?;
            return (updated.revision != prev_rev).then_some(updated);
        }
        None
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
        let reason = err
            .details
            .as_ref()
            .and_then(|d| d.get("reason"))
            .and_then(Value::as_str)
            .unwrap_or("");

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
            {
                self.dev_debug
                    .mock_controller()
                    .or_else(|| self.controller.clone())
            }
            #[cfg(not(feature = "dev-debug"))]
            {
                self.controller.clone()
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
            ErrorCode::DaemonUnavailable | ErrorCode::DeviceNotFound => {
                if let Some(ref ctrl) = active_ctrl {
                    let _ = ctrl.prune_disconnected_ble().await;
                }
                let updated = self.transition_disconnected_if_needed().ok()?;
                (updated.revision != prev_rev).then_some(updated)
            }
            ErrorCode::TransportIo => {
                if let Some(ref ctrl) = active_ctrl {
                    let _ = ctrl.prune_disconnected_ble().await;
                    let (has_hid, has_ble) = ctrl.transport_status().await;
                    if !has_hid && !has_ble {
                        self.reset_consecutive_ble_timeouts();
                        let updated = self.transition_disconnected_if_needed().ok()?;
                        return (updated.revision != prev_rev).then_some(updated);
                    }
                    if reason == "ble_timeout" {
                        return self
                            .reconcile_ble_timeout_on_controller(ctrl, has_hid, has_ble, prev_rev)
                            .await;
                    }
                    if self.native_discovery_enabled() {
                        self.release_controller_transports().await;
                        let updated = self.transition_disconnected_if_needed().ok()?;
                        return (updated.revision != prev_rev).then_some(updated);
                    }
                    return None;
                }

                #[cfg(desktop)]
                if self.daemon_backend.is_some() {
                    if reason == "ble_timeout" {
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
                Ok(snap)
            }
            Err(err) => {
                let _ = self.reconcile_after_control_error(&err).await;
                Err(err)
            }
        }
    }
}
