//! `dev-debug` 特性专用进程内 Mock 场景、诊断转储与合成 `.fot` 生成。

use mm3a_protocol::FirmwareTrack;
use serde_json::{Value, json};

use crate::error::CommandError;
use crate::services::backend_router::ActiveBackend;
use crate::snapshot::{StudioSnapshotDto, StudioState, is_ota_phase_active};

impl StudioState {
    pub fn dev_debug(&self) -> &crate::dev_debug::DevDebugState {
        &self.dev_debug
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_dev_trace(
        &self,
        kind: impl Into<String>,
        name: impl Into<String>,
        ok: bool,
        duration_ms: Option<u64>,
        revision: Option<u64>,
        error_code: Option<String>,
        detail: Value,
    ) {
        self.dev_debug
            .record_trace(kind, name, ok, duration_ms, revision, error_code, detail);
    }

    fn clear_preview_and_vu(&self) {
        self.set_peq_bands_hydrated(false);
        *self
            .preview_active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = false;
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .vu = None;
    }

    fn record_fot_result(&self, res: &Result<crate::dev_debug::DevSyntheticFotDto, CommandError>) {
        match res {
            Ok(dto) => self.record_dev_trace(
                "dev",
                "dev_build_synthetic_fot",
                true,
                None,
                None,
                None,
                json!({
                    "sizeBytes": dto.size_bytes,
                    "sha256Prefix": &dto.sha256[..dto.sha256.len().min(12)],
                }),
            ),
            Err(err) => self.record_dev_trace(
                "dev",
                "dev_build_synthetic_fot",
                false,
                None,
                None,
                Some(format!("{:?}", err.code)),
                json!({ "details": err.details }),
            ),
        }
    }

    /// 同步安装初始进程内 Mock 轨道（供 `lib.rs` `setup` 读取 `MM3A_MOCK_TRACK` 时使用）。
    pub fn install_dev_mock_track_sync(&self, track: FirmwareTrack) {
        let _ = self.dev_debug.install_mock_track(track);
        self.set_peq_bands_hydrated(false);
        *self
            .preview_active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = false;
        self.record_dev_trace(
            "dev",
            "install_dev_mock_track",
            true,
            None,
            None,
            None,
            json!({ "track": track }),
        );
    }

    /// 在进程内动态切换/启用 `InMemoryMockTransport` 到目标固件轨道，刷新真实 `Mm3aController` 并返回最新快照。
    pub async fn dev_switch_mock_track_async(
        &self,
        track: FirmwareTrack,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let started = std::time::Instant::now();
        let _ = self.dev_debug.install_mock_track(track);
        self.clear_preview_and_vu();
        let refreshed = self.refresh_snapshot_with_ble_scan(false).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match &refreshed {
            Ok(snap) => self.record_dev_trace(
                "dev",
                "dev_switch_mock_track",
                true,
                Some(duration_ms),
                Some(snap.revision),
                None,
                json!({
                    "track": track,
                    "detectedTrack": snap.firmware_track,
                    "transportMode": snap.transport_mode,
                }),
            ),
            Err(err) => self.record_dev_trace(
                "dev",
                "dev_switch_mock_track",
                false,
                Some(duration_ms),
                None,
                Some(format!("{:?}", err.code)),
                json!({ "track": track, "details": err.details }),
            ),
        }
        refreshed
    }

    /// 一次性应用复合开发测试场景（固件轨道 + 传输模式 + 在线态），返回最新脱敏快照。
    pub async fn dev_apply_scenario_async(
        &self,
        request: crate::dev_debug::DevApplyScenarioRequest,
    ) -> Result<crate::dev_debug::DevApplyScenarioResultDto, CommandError> {
        let started = std::time::Instant::now();
        let _ = self.dev_debug.install_mock_scenario(
            request.track,
            request.transport_mode,
            request.online,
        );
        self.clear_preview_and_vu();
        let refreshed = self.refresh_snapshot_with_ble_scan(false).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match &refreshed {
            Ok(snap) => self.record_dev_trace(
                "dev",
                "dev_apply_scenario",
                true,
                Some(duration_ms),
                Some(snap.revision),
                None,
                json!({
                    "track": request.track,
                    "transportMode": request.transport_mode,
                    "online": request.online,
                    "connected": snap.connected,
                    "resolvedTransportMode": snap.transport_mode,
                }),
            ),
            Err(err) => self.record_dev_trace(
                "dev",
                "dev_apply_scenario",
                false,
                Some(duration_ms),
                None,
                Some(format!("{:?}", err.code)),
                json!({
                    "track": request.track,
                    "transportMode": request.transport_mode,
                    "online": request.online,
                    "details": err.details,
                }),
            ),
        }
        Ok(crate::dev_debug::DevApplyScenarioResultDto {
            track: request.track,
            transport_mode: request.transport_mode,
            online: request.online,
            snapshot: refreshed?,
        })
    }

    /// 返回单次全量开发诊断快照。
    pub async fn dev_dump_diagnostics_async(
        &self,
        windows: Vec<crate::dev_debug::DevWindowStateDto>,
    ) -> Result<crate::dev_debug::DevDiagnosticsDumpDto, CommandError> {
        let active_backend = match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(_) => "daemon",
            ActiveBackend::Controller(_) => "controller",
            ActiveBackend::Preview => "preview",
            ActiveBackend::None => "none",
        }
        .to_owned();
        let snapshot = self.snapshot()?;
        #[cfg(desktop)]
        let daemon_endpoint = self
            .daemon_backend
            .as_ref()
            .map(|d| d.endpoint().display().to_string());
        #[cfg(not(desktop))]
        let daemon_endpoint: Option<String> = None;

        Ok(crate::dev_debug::DevDiagnosticsDumpDto {
            active_backend,
            mock_track: self.dev_debug.mock_track(),
            is_ota_active: is_ota_phase_active(&snapshot.ota.phase),
            snapshot,
            preview_active: self.is_preview_active(),
            allow_preview: self.allow_preview,
            enable_native_discovery: self.native_discovery_enabled(),
            daemon_endpoint,
            controller_session_generation: self
                .dev_debug
                .mock_controller()
                .or_else(|| self.controller.clone())
                .map(|ctrl| ctrl.session_generation().0),
            windows,
            mock_tx_counts: self.dev_debug.mock_tx_counts(),
            trace_count: self.dev_debug.trace_count(),
        })
    }

    /// 异步在 `offline_builds_dir` 中生成合法合成 `.fot` 容器（`spawn_blocking` 卸载写盘，防路径穿越）。
    pub async fn dev_build_synthetic_fot_async(
        &self,
        file_name: Option<String>,
    ) -> Result<crate::dev_debug::DevSyntheticFotDto, CommandError> {
        let out_dir = self.offline_builds_dir.clone();
        let res = tokio::task::spawn_blocking(move || {
            crate::dev_debug::build_synthetic_fot_in_dir(&out_dir, file_name.as_deref())
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步生成合成固件任务异常：{err}")))?;
        self.record_fot_result(&res);
        res
    }

    /// 同步生成合法合成 `.fot` 容器（仅供单测直接断言路径穿越校验）。
    #[cfg(test)]
    pub fn dev_build_synthetic_fot(
        &self,
        file_name: Option<&str>,
    ) -> Result<crate::dev_debug::DevSyntheticFotDto, CommandError> {
        let res = crate::dev_debug::build_synthetic_fot_in_dir(&self.offline_builds_dir, file_name);
        self.record_fot_result(&res);
        res
    }

    /// 在进程内状态快照上设置模拟 OTA 阶段，供验证 OTA 防误退守卫与 UI 展示。
    pub fn set_dev_mock_ota_phase(&self, phase: &str, hold_remaining_ms: u64) -> StudioSnapshotDto {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        phase.clone_into(&mut guard.ota.phase);
        guard.ota.hold_remaining_ms = hold_remaining_ms;
        guard.revision = guard.revision.saturating_add(1);
        guard.clone()
    }
}
