//! `.fot` 校验、离线补丁构建、文件选择、预检与 BLE `FF15` OTA 刷机 IPC 处理器。

use std::sync::Arc;

use tauri::AppHandle;

#[cfg(desktop)]
use crate::dto::BuildPatchFotRequest;
use crate::dto::{OtaPreflightDto, PatchFotInspectDto, StartBleOtaRequest};
use crate::dto_official_firmware::{
    OfficialFirmwareCacheStatusDto, PrepareOfficialFirmwareRequest, PreparedOfficialFirmwareDto,
};
use crate::error::CommandError;
use crate::state::{OtaStatusDto, SnapshotNotifier, StudioState};

use super::{broadcast_snapshot, trace_clock, trace_generic_command};

pub(super) async fn get_official_firmware_cache_status(
    state: &StudioState,
) -> Result<OfficialFirmwareCacheStatusDto, CommandError> {
    state.get_official_firmware_cache_status().await
}

fn broadcast_if_ota_reset(app: &AppHandle, state: &StudioState, prev_ota_phase: Option<&str>) {
    if matches!(
        prev_ota_phase,
        Some("completed" | "failed" | "preview_simulated")
    ) && let Ok(snapshot) = state.snapshot()
        && snapshot.ota.phase == "idle"
    {
        broadcast_snapshot(app, &snapshot);
    }
}

pub(super) async fn prepare_official_firmware(
    app: &AppHandle,
    state: &StudioState,
    req: PrepareOfficialFirmwareRequest,
) -> Result<PreparedOfficialFirmwareDto, CommandError> {
    let started = trace_clock();
    let prev_ota_phase = state.snapshot().ok().map(|s| s.ota.phase);
    let target_profile = req.target_profile;
    let force_redownload = req.force_redownload;
    let res = state.prepare_official_firmware(req).await;
    broadcast_if_ota_reset(app, state, prev_ota_phase.as_deref());
    trace_generic_command(
        state,
        "prepare_official_firmware",
        started,
        &res,
        serde_json::json!({
            "targetProfile": target_profile,
            "forceRedownload": force_redownload,
            "fromCache": res.as_ref().ok().map(|dto| dto.from_cache),
            "hasNewerOfficialVersion": res.as_ref().ok().map(|dto| dto.has_newer_official_version),
        }),
    );
    res
}

#[cfg(desktop)]
pub(super) async fn build_offline_patch_fot(
    app: &AppHandle,
    state: &StudioState,
    req: BuildPatchFotRequest,
) -> Result<PatchFotInspectDto, CommandError> {
    let prev_ota_phase = state.snapshot().ok().map(|s| s.ota.phase);
    let res = state.build_offline_patch_fot_async(req).await;
    broadcast_if_ota_reset(app, state, prev_ota_phase.as_deref());
    res
}

#[cfg(desktop)]
pub(super) async fn pick_fot_file(
    app: AppHandle,
    title: Option<String>,
) -> Result<Option<String>, CommandError> {
    use tauri_plugin_dialog::DialogExt;

    let picked = tokio::task::spawn_blocking(move || {
        let mut dialog = app
            .dialog()
            .file()
            .add_filter("MOONDROP Firmware (.fot)", &["fot"]);
        if let Some(custom_title) = title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            dialog = dialog.set_title(custom_title);
        }
        dialog.blocking_pick_file()
    })
    .await
    .map_err(|err| CommandError::internal(format!("原生固件文件选择对话框任务异常：{err}")))?;

    match picked {
        None => Ok(None),
        Some(file_path) => {
            let path_buf = file_path.into_path().map_err(|err| {
                CommandError::invalid_args(
                    format!("所选固件路径无法解析为本地文件系统路径：{err}"),
                    Some(serde_json::json!({ "reason": "fot_io_error" })),
                )
            })?;
            Ok(Some(path_buf.to_string_lossy().into_owned()))
        }
    }
}

pub(super) async fn inspect_fot_file(
    app: &AppHandle,
    state: &StudioState,
    path: String,
) -> Result<PatchFotInspectDto, CommandError> {
    let prev_ota_phase = state.snapshot().ok().map(|s| s.ota.phase);
    let res = state.inspect_fot_file_async(path).await;
    broadcast_if_ota_reset(app, state, prev_ota_phase.as_deref());
    res
}

pub(super) async fn run_ota_preflight(
    app: &AppHandle,
    state: &StudioState,
    fot_path: String,
) -> Result<OtaPreflightDto, CommandError> {
    let started = trace_clock();
    let prev_ota_phase = state.snapshot().ok().map(|s| s.ota.phase);
    let res = state.run_ota_preflight(&fot_path).await;
    broadcast_if_ota_reset(app, state, prev_ota_phase.as_deref());
    trace_generic_command(
        state,
        "run_ota_preflight",
        started,
        &res,
        serde_json::json!({
            "ready": res.as_ref().ok().map(|dto| dto.ready),
            "blockingReason": res.as_ref().ok().and_then(|dto| dto.blocking_reason.clone()),
        }),
    );
    res
}

pub(super) async fn start_ble_ff15_ota(
    app: &AppHandle,
    state: &StudioState,
    req: StartBleOtaRequest,
) -> Result<OtaStatusDto, CommandError> {
    let started = trace_clock();
    let target_profile = req.target_profile;
    let app_for_updates = app.clone();
    let notifier: SnapshotNotifier = Arc::new(move |snapshot| {
        broadcast_snapshot(&app_for_updates, snapshot);
    });
    let res = state
        .start_ble_ff15_ota_with_notifier(&req, Some(notifier))
        .await;
    trace_generic_command(
        state,
        "start_ble_ff15_ota",
        started,
        &res,
        serde_json::json!({
            "targetProfile": target_profile,
            "phase": res.as_ref().ok().map(|(_, status)| status.phase.clone()),
        }),
    );
    let (updated_snapshot, status) = res?;
    if let Some(snapshot) = updated_snapshot {
        broadcast_snapshot(app, &snapshot);
    }
    Ok(status)
}
