//! 设备快照刷新：直连控制器发现与遥测聚合、`mm3a-daemon` 同步与广播通知。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mm3a_core::{CoreError, Mm3aController};
#[cfg(all(desktop, not(test)))]
use mm3a_daemon::NativeDiscoverySource;
#[cfg(all(desktop, not(test)))]
use mm3a_daemon::discovery::refresh_native_transports_with_settle;
use mm3a_protocol::{
    DeviceCapabilities, DeviceSnapshot, FirmwareTrack, PeqBand, StereoVuTelemetry,
};

use super::{RefreshedSnapshot, apply_refreshed_metadata_only, apply_refreshed_snapshot};
use crate::error::CommandError;
#[cfg(desktop)]
use crate::error::ErrorCode;
#[cfg(desktop)]
use crate::services::backend_router::is_daemon_transport_failure;
use crate::services::discovery_loop::{
    clear_input_switch_handoff_reattach, clear_proactive_ble_discovery,
    request_input_switch_handoff_reattach, reset_disconnected_ble_scan_backoff,
};
use crate::snapshot::{
    SnapshotNotifier, StudioSnapshotDto, StudioState, firmware_version_for_track,
    normalize_display_peq_bands,
};

/// 首帧快照遇到后台在途快速 USB 探测时的最大有界等待窗口（慢速 BLE 扫描期直接 0 ms 跳过）。
const INITIAL_USB_DISCOVERY_WAIT_MS: u64 = 250;

struct BleScanFlagGuard<'a>(&'a AtomicBool);

impl Drop for BleScanFlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Clone, Copy)]
struct ControllerRefreshOptions {
    allow_native_discovery: bool,
    allow_ble_scan: bool,
    respect_input_switch_quiet: bool,
    bypass_usb_settle: bool,
}

impl StudioState {
    /// 异步刷新真实后端状态（优先运行中的 `mm3a-daemon`，不可达时自动回退进程内 `Mm3aController`；失败保持 Fail-Closed 离线态）。
    #[cfg(test)]
    pub async fn refresh_snapshot_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_ble_scan(false).await
    }

    async fn run_native_discovery_if_available(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_ble_scan: bool,
        bypass_usb_settle: bool,
    ) {
        if self.is_ota_active() {
            return;
        }
        let (cur_hid, cur_ble) = ctrl.transport_status().await;
        // 已有任一物理链路在线时严禁发起主动 BLE 广播扫描（消除 USB/BLE 在线期间的射频干扰）。
        let effective_allow_ble_scan = allow_ble_scan && !cur_hid && !cur_ble;
        // 仅在慢速 BLE 扫描占用发现锁时立即跳过；若仅是启动瞬间的快速 USB 探测在途，
        // 短时有界等待其完成可避免首帧快照抢跑返回假离线并在数十毫秒后触发整页重排。
        let acquired_guard =
            if !effective_allow_ble_scan && !self.ble_scan_in_progress.load(Ordering::Acquire) {
                tokio::time::timeout(
                    std::time::Duration::from_millis(INITIAL_USB_DISCOVERY_WAIT_MS),
                    self.discovery_lock.lock(),
                )
                .await
                .ok()
            } else {
                self.discovery_lock.try_lock().ok()
            };

        if let Some(_guard) = acquired_guard {
            // 获取发现锁后二次复核 OTA 锁与实时传输状态，消除排队期间启动 OTA 的 TOCTOU 竞态。
            if self.is_ota_active() {
                return;
            }
            let (cur_hid, cur_ble) = ctrl.transport_status().await;
            let effective_allow_ble_scan = allow_ble_scan && !cur_hid && !cur_ble;
            let _ble_guard = if effective_allow_ble_scan {
                self.ble_scan_in_progress.store(true, Ordering::Release);
                Some(BleScanFlagGuard(&self.ble_scan_in_progress))
            } else {
                None
            };
            #[cfg(all(desktop, not(test)))]
            {
                let source = NativeDiscoverySource::default();
                let _ = refresh_native_transports_with_settle(
                    ctrl,
                    &source,
                    effective_allow_ble_scan,
                    bypass_usb_settle,
                )
                .await;
            }
            #[cfg(all(target_os = "ios", not(test)))]
            {
                let _ = bypass_usb_settle;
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
                let _ = (ctrl, effective_allow_ble_scan, bypass_usb_settle);
            }
        }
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
        let Some(caps) = self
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
        let (post_has_hid, post_has_ble) = ctrl.transport_status().await;
        if !post_has_hid && !post_has_ble {
            return self.handle_empty_controller_transports();
        }
        let post_transport_mode = Self::transport_mode_label(post_has_hid, post_has_ble);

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
        self.refresh_snapshot_with_ble_scan_internal(allow_ble_scan, false)
            .await
    }

    async fn refresh_snapshot_with_ble_scan_internal(
        &self,
        allow_ble_scan: bool,
        bypass_usb_settle: bool,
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
                        allow_ble_scan,
                        respect_input_switch_quiet: true,
                        bypass_usb_settle,
                    },
                )
                .await;
        }
        #[cfg(desktop)]
        if let Some(daemon) = &self.daemon_backend {
            let was_daemon_reachable = self.daemon_reachable.load(Ordering::Acquire);
            if self.probe_daemon_reachable(daemon).await {
                return self.refresh_from_daemon(daemon).await;
            }
            if was_daemon_reachable {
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
                        allow_ble_scan,
                        respect_input_switch_quiet: true,
                        bypass_usb_settle,
                    },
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
        self.refresh_snapshot_with_notifier_internal(on_snapshot_updated, allow_ble_scan, false)
            .await
    }

    async fn refresh_snapshot_with_notifier_internal(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
        allow_ble_scan: bool,
        bypass_usb_settle: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let prev_revision = self.lock()?.revision;
        let updated = self
            .refresh_snapshot_with_ble_scan_internal(allow_ble_scan, bypass_usb_settle)
            .await?;
        if updated.revision != prev_revision
            && let Some(cb) = on_snapshot_updated
        {
            cb(&updated);
        }
        Ok(updated)
    }

    /// 面向前端主动拉取或点击「立即重试连接 / 刷新设备」：
    /// 若存在真实后端，先清除手动预览覆写、失效纯 BLE 静态配置缓存并重置断连 BLE 扫描退避；
    /// 仅执行快速非阻塞的 daemon/USB HID 探测（绕过后台避让等待）并立即返回权威快照。
    pub async fn refresh_snapshot_for_user_request(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if (self.has_daemon_backend()
            || self.controller.is_some()
            || self.has_dev_mock_controller())
            && self.is_preview_active()
            && let Ok(mut flag) = self.preview_active.lock()
        {
            *flag = false;
            self.set_peq_bands_hydrated(false);
        }
        reset_disconnected_ble_scan_backoff();
        if let Some(ctrl) = &self.controller {
            ctrl.invalidate_ble_static_cache().await;
        }
        #[cfg(feature = "dev-debug")]
        if let Some(mock_ctrl) = self.dev_debug.mock_controller() {
            mock_ctrl.invalidate_ble_static_cache().await;
        }
        self.refresh_snapshot_with_notifier_internal(on_snapshot_updated, false, true)
            .await
    }
}
