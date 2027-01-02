//! 会话快照读回、写后状态聚合与设备发现/遥测只读处理器。

use mm3a_core::CoreError;
use mm3a_protocol::{DeviceSnapshot, EqPreset, FirmwareTrack, InputSource};
use serde_json::json;

use crate::protocol::{EventTopic, RequestId, RpcResponse};

use super::DaemonRuntime;
use super::errors::map_core_error;
use super::helpers::{conservative_stock_snapshot, firmware_label, serialize_ok};

impl DaemonRuntime {
    pub(super) async fn read_snapshot_best_effort(&self) -> Result<DeviceSnapshot, CoreError> {
        let caps = self.controller.capabilities();
        let fw = firmware_label(caps.track);
        let snap = self.controller.read_device_snapshot(fw).await?;
        *self
            .last_snapshot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(snap.clone());
        Ok(snap)
    }

    pub(super) async fn fallback_snapshot_for_track(&self, track: FirmwareTrack) -> DeviceSnapshot {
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
        if !has_hid && !has_ble {
            self.clear_last_snapshot();
        }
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

    pub(super) async fn read_post_mutation_snapshot_with_patch<F>(
        &self,
        expected_eq_preset: Option<EqPreset>,
        apply_optimistic: F,
    ) -> (DeviceSnapshot, bool)
    where
        F: FnOnce(&mut DeviceSnapshot),
    {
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

        let (mut snapshot, snapshot_stale) = if needs_retry {
            if settle_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(settle_ms)).await;
            }
            if let Ok(s) = self.read_snapshot_best_effort().await {
                (s, false)
            } else if let Ok(s) = first {
                (s, false)
            } else {
                let mut fb = self.fallback_snapshot_for_track(track).await;
                apply_optimistic(&mut fb);
                *self
                    .last_snapshot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(fb.clone());
                (fb, true)
            }
        } else if let Ok(s) = first {
            (s, false)
        } else {
            let mut fb = self.fallback_snapshot_for_track(track).await;
            apply_optimistic(&mut fb);
            *self
                .last_snapshot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(fb.clone());
            (fb, true)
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
                *self
                    .last_snapshot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(snapshot.clone());
            }
        }
        (snapshot, snapshot_stale)
    }

    pub(super) async fn build_mutation_response_with_patch<F>(
        &self,
        id: RequestId,
        action: &str,
        frame_hex: String,
        expected_eq_preset: Option<EqPreset>,
        apply_optimistic: F,
    ) -> RpcResponse
    where
        F: FnOnce(&mut DeviceSnapshot),
    {
        let rev = self.bump_revision();
        let track = self.controller.track();
        let (snapshot, snapshot_stale) = self
            .read_post_mutation_snapshot_with_patch(expected_eq_preset, apply_optimistic)
            .await;
        if let Ok(mut snap_val) = serde_json::to_value(&snapshot) {
            if snapshot_stale && let Some(obj) = snap_val.as_object_mut() {
                obj.insert("snapshotStale".to_owned(), json!(true));
            }
            self.publish_event(EventTopic::DeviceSnapshotUpdated, rev, snap_val);
        }
        let mut result = json!({
            "backend": "daemon",
            "track": track,
            "action": action,
            "applied": true,
            "transportFrameHex": frame_hex,
            "snapshot": snapshot,
        });
        if snapshot_stale && let Some(obj) = result.as_object_mut() {
            obj.insert("snapshotStale".to_owned(), json!(true));
        }
        RpcResponse::ok(id, rev, result)
    }

    /// 针对不走 `build_mutation_response` 的写操作，刷新并广播 `DeviceSnapshotUpdated`；
    /// 若瞬时读回失败，则对缓存快照应用乐观变更并标记 `snapshotStale: true`，避免 UI 停留在旧态。
    pub(super) async fn sync_and_broadcast_snapshot<F>(&self, rev: u64, apply_optimistic: F)
    where
        F: FnOnce(&mut DeviceSnapshot),
    {
        let (snapshot, snapshot_stale) = if let Ok(snap) = self.read_snapshot_best_effort().await {
            (snap, false)
        } else {
            let track = self.controller.track();
            let mut fb = self.fallback_snapshot_for_track(track).await;
            apply_optimistic(&mut fb);
            *self
                .last_snapshot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(fb.clone());
            (fb, true)
        };
        if let Ok(mut snap_val) = serde_json::to_value(&snapshot) {
            if snapshot_stale && let Some(obj) = snap_val.as_object_mut() {
                obj.insert("snapshotStale".to_owned(), json!(true));
            }
            self.publish_event(EventTopic::DeviceSnapshotUpdated, rev, snap_val);
        }
    }

    pub(super) async fn build_mutation_response_with_expected_preset(
        &self,
        id: RequestId,
        action: &str,
        frame_hex: String,
        expected_eq_preset: Option<EqPreset>,
    ) -> RpcResponse {
        self.build_mutation_response_with_patch(id, action, frame_hex, expected_eq_preset, |_| {})
            .await
    }

    /// 切源成功后的无盲读乐观响应构造：严禁在 BT8961B 400–1,600 ms 切模黑洞内立刻发快照读，
    /// 改为基于缓存快照原地更新 `source`/`internal_mode`（及纯 BLE 切 USB 时的 `usb_keepalive_enabled`），
    /// 并附带 `reason: "input_switch_optimistic"` 广播事件，留待 2.2 s 静默窗结束后自然对账。
    pub(super) async fn build_optimistic_input_switch_response(
        &self,
        id: RequestId,
        target: InputSource,
        frame_hex: String,
        sync_usb_keepalive_enabled: bool,
    ) -> RpcResponse {
        let rev = self.bump_revision();
        let track = self.controller.track();
        let mut snapshot = self.fallback_snapshot_for_track(track).await;
        snapshot.source = target;
        snapshot.internal_mode = target.internal_mode();
        if sync_usb_keepalive_enabled {
            snapshot.usb_keepalive_enabled = true;
        }
        *self
            .last_snapshot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(snapshot.clone());

        if let Ok(mut snap_val) = serde_json::to_value(&snapshot) {
            if let Some(obj) = snap_val.as_object_mut() {
                obj.insert("reason".to_owned(), json!("input_switch_optimistic"));
            }
            self.publish_event(EventTopic::DeviceSnapshotUpdated, rev, snap_val);
        }

        RpcResponse::ok(
            id,
            rev,
            json!({
                "backend": "daemon",
                "track": track,
                "action": "set_input_source",
                "applied": true,
                "optimistic": true,
                "transportFrameHex": frame_hex,
                "snapshot": snapshot,
            }),
        )
    }

    pub(super) async fn handle_device_list(&self, id: RequestId, rev: u64) -> RpcResponse {
        if !self.is_ota_in_progress() {
            let _ = self.controller.prune_disconnected_ble().await;
        }
        let (has_hid, has_ble) = self.controller.transport_status().await;
        if !has_hid && !has_ble {
            self.clear_last_snapshot();
        }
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

    pub(super) async fn handle_device_probe(&self, id: RequestId) -> RpcResponse {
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

    pub(super) async fn handle_device_snapshot(&self, id: RequestId, rev: u64) -> RpcResponse {
        match self.read_snapshot_best_effort().await {
            Ok(snap) => serialize_ok(id, rev, snap),
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }

    pub(super) async fn handle_read_vu(&self, id: RequestId, rev: u64) -> RpcResponse {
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

    pub(super) async fn handle_read_peq_bands(&self, id: RequestId, rev: u64) -> RpcResponse {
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
}
