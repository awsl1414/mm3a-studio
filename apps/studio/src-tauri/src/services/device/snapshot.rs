//! 设备快照刷新：直连控制器发现与遥测聚合、`mm3a-daemon` 同步与广播通知。

use std::sync::Arc;
#[cfg(desktop)]
use std::sync::atomic::Ordering;

use mm3a_core::{CoreError, Mm3aController};
use mm3a_protocol::{
    DeviceCapabilities, DeviceSnapshot, FirmwareTrack, PeqBand, StereoVuTelemetry,
};

use super::{RefreshedSnapshot, apply_refreshed_metadata_only, apply_refreshed_snapshot};
use crate::error::CommandError;
#[cfg(desktop)]
use crate::error::ErrorCode;
#[cfg(desktop)]
use crate::services::backend_router::is_daemon_transport_failure;
#[cfg(desktop)]
use crate::services::discovery_loop::HostRefreshTrigger;
use crate::services::discovery_loop::{
    clear_input_switch_handoff_reattach, clear_proactive_ble_discovery,
    request_input_switch_handoff_reattach,
};
use crate::snapshot::{
    SnapshotNotifier, StudioSnapshotDto, StudioState, firmware_version_for_track,
    normalize_display_peq_bands,
};

#[derive(Clone, Copy)]
pub(super) struct SnapshotRefreshOptions {
    pub(super) allow_ble_scan: bool,
    pub(super) bypass_usb_settle: bool,
    pub(super) skip_daemon_probe: bool,
    pub(super) coalesce_wait: bool,
}

#[derive(Clone, Copy)]
struct ControllerRefreshOptions {
    allow_native_discovery: bool,
    allow_ble_scan: bool,
    respect_input_switch_quiet: bool,
    bypass_usb_settle: bool,
    coalesce_wait: bool,
}

impl StudioState {
    /// 异步刷新真实后端状态（优先运行中的 `mm3a-daemon`，不可达时自动回退进程内 `Mm3aController`；失败保持 Fail-Closed 离线态）。
    #[cfg(test)]
    pub async fn refresh_snapshot_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_ble_scan(false).await
    }

    async fn read_controller_telemetry_and_peq(
        &self,
        ctrl: &Arc<Mm3aController>,
        caps: &DeviceCapabilities,
        transport_mode: &str,
        epoch_before: u64,
    ) -> Result<
        (
            Option<DeviceSnapshot>,
            Option<StereoVuTelemetry>,
            Option<Vec<PeqBand>>,
            bool,
        ),
        CommandError,
    > {
        let fw_ver = firmware_version_for_track(caps.track);
        let can_snap = caps.supports_hid_snapshot || caps.supports_ble_gaia_f31;
        let hw_snap = match ctrl.read_device_snapshot(fw_ver).await {
            Ok(snap) => Some(snap),
            Err(err @ CoreError::HidCommandCollision { .. }) => return Err(err.into()),
            Err(_) => None,
        };
        // 纯 BLE 模式下若主窗口隐藏/不可见，跳过 `read_vu_telemetry()`（F31 op 0x0A），
        // 避免 A2DP 蓝牙播放期间产生无意义的 GATT 轮询流量；非 V2Full 轨道仍须清空旧 VU。
        let skipped_ble_vu_while_hidden =
            can_snap && transport_mode == "ble_gaia" && !self.is_main_window_visible();
        let should_read_vu = can_snap && !skipped_ble_vu_while_hidden;
        let vu = if should_read_vu {
            match ctrl.read_vu_telemetry().await {
                Ok(telemetry) => Some(telemetry),
                Err(err @ CoreError::HidCommandCollision { .. }) => return Err(err.into()),
                Err(_) => None,
            }
        } else {
            None
        };
        if hw_snap.is_some() || vu.is_some() || transport_mode != "ble_gaia" {
            self.reset_consecutive_ble_timeouts();
        }
        if hw_snap.is_some() || vu.is_some() {
            self.reset_consecutive_hid_timeouts();
        }
        let (prev_connected, prev_track) =
            self.lock().map_or((false, FirmwareTrack::Stock125), |s| {
                (s.connected, s.firmware_track)
            });
        // 仅在首次连机、断线重连、固件轨变化或尚未完成水合时回读硬件真实 PEQ，
        // 正常后台/20Hz 轮询直接复用已水合缓存，避免多余 8/18 段 HID/BLE 往返。
        let should_read_peq =
            !prev_connected || prev_track != caps.track || !self.is_peq_bands_hydrated();
        let hydrated_peq = if should_read_peq {
            match ctrl.read_all_peq_bands().await {
                Ok(raw_bands) => {
                    if self.control_write_epoch() == epoch_before {
                        self.set_peq_bands_hydrated(true);
                        Some(normalize_display_peq_bands(raw_bands))
                    } else {
                        None
                    }
                }
                Err(err) => {
                    self.set_peq_bands_hydrated(false);
                    tracing::warn!(
                        error = %err,
                        transport_mode,
                        track = ?caps.track,
                        "直连控制器回读硬件 PEQ 失败，将在下次刷新重试"
                    );
                    None
                }
            }
        } else {
            None
        };
        self.log_refresh_transition(prev_connected, transport_mode, caps);
        Ok((hw_snap, vu, hydrated_peq, !skipped_ble_vu_while_hidden))
    }

    fn log_refresh_transition(
        &self,
        prev_connected: bool,
        transport_mode: &str,
        caps: &DeviceCapabilities,
    ) {
        let _ = self;
        if prev_connected {
            tracing::debug!(transport_mode, track = ?caps.track, "刷新设备快照");
        } else {
            tracing::info!(
                transport_mode,
                track = ?caps.track,
                max_peq_bands = caps.max_peq_bands,
                "已连接 MM3A 设备"
            );
        }
    }

    fn transport_mode_label(has_hid: bool, has_ble: bool) -> &'static str {
        match (has_hid, has_ble) {
            (true, true) => "usb_hid+ble_gaia",
            (true, false) => "usb_hid",
            (false, true) => "ble_gaia",
            (false, false) => "disconnected",
        }
    }

    fn handle_empty_controller_transports(&self) -> Result<StudioSnapshotDto, CommandError> {
        if self.is_in_input_switch_grace_window()
            && let Ok(cached) = self.snapshot()
            && cached.connected
        {
            request_input_switch_handoff_reattach(self.input_switch_grace_remaining_ms());
            return Ok(cached);
        }
        clear_input_switch_handoff_reattach();
        self.transition_disconnected_if_needed()
    }

    async fn refresh_from_controller(
        &self,
        ctrl: &Arc<Mm3aController>,
        opts: ControllerRefreshOptions,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let (initial_has_hid, initial_has_ble) = ctrl.transport_status().await;
        let in_grace = self.is_in_input_switch_grace_window();
        let in_quiet = ctrl.is_in_input_switch_quiet_window() || in_grace;
        if opts.respect_input_switch_quiet
            && !opts.allow_ble_scan
            && (initial_has_hid || initial_has_ble)
            && !ctrl.needs_capability_probe()
            && in_quiet
            && let Ok(cached) = self.snapshot()
            && cached.connected
        {
            return Ok(cached);
        }

        if opts.allow_native_discovery {
            let effective_bypass_usb_settle = opts.bypass_usb_settle && !in_grace;
            self.run_native_discovery_if_available(
                ctrl,
                opts.allow_ble_scan,
                effective_bypass_usb_settle,
                opts.coalesce_wait,
                on_snapshot_updated,
            )
            .await;
        }
        let (has_hid, has_ble) = ctrl.transport_status().await;
        if !has_hid && !has_ble {
            return self.handle_empty_controller_transports();
        }
        clear_input_switch_handoff_reattach();
        if has_ble {
            clear_proactive_ble_discovery();
        }
        let Some(mut caps) = self
            .probe_or_reuse_controller_capabilities(ctrl, opts.allow_native_discovery)
            .await?
        else {
            return self.handle_empty_controller_transports();
        };
        let (has_hid, has_ble) = ctrl.transport_status().await;
        if !has_hid && !has_ble {
            return self.handle_empty_controller_transports();
        }
        let transport_mode = Self::transport_mode_label(has_hid, has_ble);
        let epoch_before = self.control_write_epoch();
        let (hw_snap, vu, hydrated_peq, polled_vu) = self
            .read_controller_telemetry_and_peq(ctrl, &caps, transport_mode, epoch_before)
            .await?;
        // 此前在非蓝牙背景态经纯 BLE 探测跳过 F23 op 0x03 导致 firmware_build_rev == None 时，
        // 一旦恢复 USB HID 或观测到音箱切入蓝牙输入源，立刻单次安全补探构建修订号以解锁真实版本比对。
        if caps.track != FirmwareTrack::Stock125 && caps.firmware_build_rev.is_none() {
            let observed_source = hw_snap.as_ref().map(|s| s.source);
            if has_hid || observed_source == Some(mm3a_protocol::InputSource::Bluetooth) {
                match ctrl
                    .probe_ble_build_rev_if_unverified(observed_source)
                    .await
                {
                    Ok(Some(rev)) => {
                        caps.firmware_build_rev = Some(rev);
                    }
                    Ok(None) => {}
                    Err(err) => {
                        tracing::debug!(
                            error = %err,
                            "蓝牙/USB 延迟补探固件构建修订号未完成，将在下次刷新重试"
                        );
                    }
                }
            }
        }
        let (post_has_hid, post_has_ble) = ctrl.transport_status().await;
        if !post_has_hid && !post_has_ble {
            return self.handle_empty_controller_transports();
        }
        let post_transport_mode = Self::transport_mode_label(post_has_hid, post_has_ble);
        self.mark_initial_discovery_completed();

        self.apply_or_keep_snapshot(|snap| {
            let payload = RefreshedSnapshot {
                hw_snap: hw_snap.as_ref(),
                vu,
                transport_mode: post_transport_mode,
                has_hid: post_has_hid,
                track: caps.track,
                caps: &caps,
                hydrated_peq: hydrated_peq.as_ref(),
                clear_missing_vu: polled_vu,
            };
            if self.control_write_epoch() == epoch_before {
                apply_refreshed_snapshot(snap, &payload);
            } else {
                apply_refreshed_metadata_only(snap, &payload);
            }
        })
    }

    #[cfg(desktop)]
    async fn query_daemon_device_list_state(
        daemon: &mm3a_daemon::DaemonRpcBackend,
    ) -> Result<Option<(bool, &'static str, DeviceCapabilities)>, ErrorCode> {
        let list_val = match daemon
            .call_value(
                mm3a_daemon::RpcMethod::DeviceList,
                serde_json::json!({}),
                None,
            )
            .await
        {
            Ok((_rev, val)) => val,
            Err(err) => return Err(CommandError::from(err).code),
        };
        let Some(first_dev) = list_val
            .get("devices")
            .and_then(serde_json::Value::as_array)
            .and_then(|arr| arr.first())
        else {
            return Ok(None);
        };
        if !first_dev
            .get("connected")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
        {
            return Ok(None);
        }
        let has_hid = first_dev
            .get("hidConnected")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let has_ble = first_dev
            .get("bleConnected")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let transport_mode = match (has_hid, has_ble) {
            (true, true) => "usb_hid+ble_gaia",
            (true, false) => "usb_hid",
            (false, true) => "ble_gaia",
            (false, false) => return Ok(None),
        };
        let Some(caps): Option<DeviceCapabilities> = first_dev
            .get("capabilities")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
        else {
            return Ok(None);
        };
        Ok(Some((has_hid, transport_mode, caps)))
    }

    #[cfg(desktop)]
    async fn read_daemon_telemetry_and_peq(
        &self,
        daemon: &mm3a_daemon::DaemonRpcBackend,
        caps: &DeviceCapabilities,
        transport_mode: &str,
        prev_connected: bool,
        prev_track: FirmwareTrack,
        epoch_before: u64,
    ) -> Result<
        Option<(
            Option<DeviceSnapshot>,
            Option<StereoVuTelemetry>,
            Option<Vec<PeqBand>>,
            bool,
        )>,
        CommandError,
    > {
        let track = caps.track;
        let hw_snap = match daemon.snapshot().await {
            Ok((_, s)) => Some(s),
            Err(err) => {
                if is_daemon_transport_failure(&err) {
                    return Err(err.into());
                }
                if CommandError::from(err).code == ErrorCode::OtaInProgressBlocked {
                    return Ok(None);
                }
                None
            }
        };
        let can_snap = caps.supports_hid_snapshot || caps.supports_ble_gaia_f31;
        let skipped_ble_vu_while_hidden =
            can_snap && transport_mode == "ble_gaia" && !self.is_main_window_visible();
        let should_read_vu = can_snap && !skipped_ble_vu_while_hidden;
        let vu = if should_read_vu {
            match daemon.read_vu_telemetry().await {
                Ok((_, v)) => Some(v),
                Err(err) => {
                    if is_daemon_transport_failure(&err) {
                        return Err(err.into());
                    }
                    if CommandError::from(err).code == ErrorCode::OtaInProgressBlocked {
                        return Ok(None);
                    }
                    None
                }
            }
        } else {
            None
        };
        if hw_snap.is_some() || vu.is_some() || transport_mode != "ble_gaia" {
            self.reset_consecutive_ble_timeouts();
        }
        if hw_snap.is_some() || vu.is_some() {
            self.reset_consecutive_hid_timeouts();
        }
        let should_read_peq =
            !prev_connected || prev_track != track || !self.is_peq_bands_hydrated();
        let hydrated_peq = if should_read_peq {
            match daemon.read_peq_bands().await {
                Ok((_rev, raw_bands)) if self.control_write_epoch() == epoch_before => {
                    self.set_peq_bands_hydrated(true);
                    Some(normalize_display_peq_bands(raw_bands))
                }
                Ok(_) => None,
                Err(err) => {
                    if is_daemon_transport_failure(&err) {
                        return Err(err.into());
                    }
                    let cmd_err = CommandError::from(err);
                    if cmd_err.code == ErrorCode::OtaInProgressBlocked {
                        return Ok(None);
                    }
                    self.set_peq_bands_hydrated(false);
                    tracing::warn!(
                        error = %cmd_err.message,
                        code = ?cmd_err.code,
                        track = ?track,
                        "通过 mm3a-daemon 回读硬件 PEQ 失败，将在下次刷新重试"
                    );
                    None
                }
            }
        } else {
            None
        };
        Ok(Some((
            hw_snap,
            vu,
            hydrated_peq,
            !skipped_ble_vu_while_hidden,
        )))
    }

    #[cfg(desktop)]
    async fn refresh_from_daemon(
        &self,
        daemon: &mm3a_daemon::DaemonRpcBackend,
    ) -> Result<StudioSnapshotDto, CommandError> {
        // 切源交接静默窗内直接返回乐观缓存快照，阻止 DeviceSnapshotUpdated 回环
        // 向守护进程与固件 4 槽 BLE RX 队列补射 DeviceList + DeviceSnapshot + VU 三连发。
        if self.is_in_input_switch_grace_window()
            && let Ok(cached) = self.snapshot()
            && cached.connected
        {
            return Ok(cached);
        }
        let (has_hid, transport_mode, caps) = match Self::query_daemon_device_list_state(daemon)
            .await
        {
            Ok(Some(state)) => {
                clear_input_switch_handoff_reattach();
                state
            }
            Err(ErrorCode::OtaInProgressBlocked) => return self.snapshot(),
            Err(ErrorCode::DaemonUnavailable) => {
                self.clear_input_switch_grace_window();
                clear_input_switch_handoff_reattach();
                return self.transition_disconnected_if_needed();
            }
            Ok(None) | Err(_) => {
                if self.is_in_input_switch_grace_window()
                    && let Ok(cached) = self.snapshot()
                    && cached.connected
                {
                    request_input_switch_handoff_reattach(self.input_switch_grace_remaining_ms());
                    return Ok(cached);
                }
                clear_input_switch_handoff_reattach();
                return self.transition_disconnected_if_needed();
            }
        };
        let track = caps.track;
        let (prev_connected, prev_track) =
            self.lock().map_or((false, FirmwareTrack::Stock125), |s| {
                (s.connected, s.firmware_track)
            });
        self.log_refresh_transition(prev_connected, transport_mode, &caps);
        let epoch_before = self.control_write_epoch();
        let telemetry_res = self
            .read_daemon_telemetry_and_peq(
                daemon,
                &caps,
                transport_mode,
                prev_connected,
                prev_track,
                epoch_before,
            )
            .await;
        let Some((hw_snap, vu, hydrated_peq, polled_vu)) = (match telemetry_res {
            Ok(data) => data,
            Err(err) if err.code == ErrorCode::DaemonUnavailable => {
                self.set_daemon_reachable(false);
                self.clear_input_switch_grace_window();
                clear_input_switch_handoff_reattach();
                return self.transition_disconnected_if_needed();
            }
            Err(err) => return Err(err),
        }) else {
            return self.snapshot();
        };
        self.apply_or_keep_snapshot(|snap| {
            let payload = RefreshedSnapshot {
                hw_snap: hw_snap.as_ref(),
                vu,
                transport_mode,
                has_hid,
                track,
                caps: &caps,
                hydrated_peq: hydrated_peq.as_ref(),
                clear_missing_vu: polled_vu,
            };
            if self.control_write_epoch() == epoch_before {
                apply_refreshed_snapshot(snap, &payload);
            } else {
                apply_refreshed_metadata_only(snap, &payload);
            }
        })
    }

    #[cfg(any(desktop, feature = "dev-debug", test))]
    pub async fn refresh_snapshot_with_ble_scan(
        &self,
        allow_ble_scan: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_ble_scan_internal(
            SnapshotRefreshOptions {
                allow_ble_scan,
                bypass_usb_settle: false,
                skip_daemon_probe: false,
                coalesce_wait: false,
            },
            None,
        )
        .await
    }

    async fn refresh_snapshot_with_ble_scan_internal(
        &self,
        opts: SnapshotRefreshOptions,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if self.is_preview_active() || self.is_ota_active() {
            return self.snapshot();
        }
        #[cfg(feature = "dev-debug")]
        if let Some(mock_ctrl) = self.dev_debug.mock_controller() {
            return self
                .refresh_from_controller(
                    &mock_ctrl,
                    ControllerRefreshOptions {
                        allow_native_discovery: false,
                        allow_ble_scan: opts.allow_ble_scan,
                        respect_input_switch_quiet: true,
                        bypass_usb_settle: opts.bypass_usb_settle,
                        coalesce_wait: opts.coalesce_wait,
                    },
                    on_snapshot_updated,
                )
                .await;
        }
        #[cfg(desktop)]
        if let Some(daemon) = &self.daemon_backend {
            let was_daemon_reachable = self.daemon_reachable.load(Ordering::Acquire);
            if !opts.skip_daemon_probe && self.probe_daemon_reachable(daemon).await {
                return self.refresh_from_daemon(daemon).await;
            }
            if was_daemon_reachable && !opts.skip_daemon_probe {
                // 守护进程自身停止/断连并非硬件切源物理交接，清零宽限期以确保立刻 Fail-Closed 离线收敛。
                self.clear_input_switch_grace_window();
            }
            if self.controller.is_none() {
                return self.transition_disconnected_if_needed();
            }
        }
        if let Some(ctrl) = &self.controller {
            return self
                .refresh_from_controller(
                    ctrl,
                    ControllerRefreshOptions {
                        allow_native_discovery: self.native_discovery_enabled(),
                        allow_ble_scan: opts.allow_ble_scan,
                        respect_input_switch_quiet: true,
                        bypass_usb_settle: opts.bypass_usb_settle,
                        coalesce_wait: opts.coalesce_wait,
                    },
                    on_snapshot_updated,
                )
                .await;
        }
        self.snapshot()
    }

    /// 异步刷新并在 `revision` 发生变化时触发快照广播回调（供后台事件订阅与测试共用）。
    #[cfg(all(unix, test))]
    pub async fn refresh_snapshot_with_notifier(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_notifier_and_ble(on_snapshot_updated, false)
            .await
    }

    pub async fn refresh_snapshot_with_notifier_and_ble(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
        allow_ble_scan: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_notifier_options(
            on_snapshot_updated,
            SnapshotRefreshOptions {
                allow_ble_scan,
                bypass_usb_settle: false,
                skip_daemon_probe: false,
                coalesce_wait: false,
            },
        )
        .await
    }

    /// 供后台连接循环调用：支持显式跳过同轮已判定离线的 `daemon.ping()` 冗余探测与冷启动零避让。
    #[cfg(desktop)]
    pub async fn refresh_snapshot_with_trigger(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
        trigger: HostRefreshTrigger,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_notifier_options(
            on_snapshot_updated,
            SnapshotRefreshOptions {
                allow_ble_scan: trigger.allow_ble_scan,
                bypass_usb_settle: trigger.bypass_usb_settle,
                skip_daemon_probe: trigger.skip_daemon_probe,
                coalesce_wait: false,
            },
        )
        .await
    }

    pub(super) async fn refresh_snapshot_with_notifier_options(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
        opts: SnapshotRefreshOptions,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let prev_revision = self.lock()?.revision;
        let updated = self
            .refresh_snapshot_with_ble_scan_internal(opts, on_snapshot_updated)
            .await?;
        if updated.revision != prev_revision
            && let Some(cb) = on_snapshot_updated
        {
            cb(&updated);
        }
        Ok(updated)
    }
}
