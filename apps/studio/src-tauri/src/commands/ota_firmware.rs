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

fn sanitize_export_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let cleaned: String = base
        .chars()
        .filter(|ch| {
            !ch.is_control() && !matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "mm3a-studio-export.json".to_owned()
    } else {
        cleaned
    }
}

pub(super) async fn import_fot_bytes(
    app: &AppHandle,
    state: &StudioState,
    file_name: String,
    bytes: Vec<u8>,
) -> Result<PatchFotInspectDto, CommandError> {
    let started = trace_clock();
    let prev_ota_phase = state.snapshot().ok().map(|s| s.ota.phase);
    let res = state.import_fot_bytes_async(file_name, bytes).await;
    broadcast_if_ota_reset(app, state, prev_ota_phase.as_deref());
    trace_generic_command(
        state,
        "import_fot_bytes",
        started,
        &res,
        serde_json::json!({
            "valid": res.as_ref().ok().map(|dto| dto.valid),
        }),
    );
    res
}

pub(super) async fn save_text_export_file(
    app: AppHandle,
    file_name: String,
    content: String,
) -> Result<Option<String>, CommandError> {
    let safe_name = sanitize_export_file_name(&file_name);
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt;

        let picked = tokio::task::spawn_blocking(move || {
            let mut dialog = app.dialog().file().set_file_name(&safe_name);
            if let Some(ext) = std::path::Path::new(&safe_name)
                .extension()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
            {
                let ext_lower = ext.to_ascii_lowercase();
                dialog = dialog.add_filter(ext_lower.to_ascii_uppercase(), &[ext_lower.as_str()]);
            }
            dialog.blocking_save_file()
        })
        .await
        .map_err(|err| CommandError::internal(format!("原生导出保存对话框任务异常：{err}")))?;

        let Some(file_path) = picked else {
            return Ok(None);
        };
        let path_buf = file_path.into_path().map_err(|err| {
            CommandError::invalid_args(
                format!("所选导出路径无法解析为本地文件系统路径：{err}"),
                Some(serde_json::json!({ "reason": "export_path_invalid" })),
            )
        })?;
        let path_display = path_buf.display().to_string();
        let data = content.into_bytes();
        tokio::task::spawn_blocking(move || {
            crate::bridge::write_bytes_atomically(&path_buf, &data)
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步写入导出文件任务异常：{err}")))??;
        Ok(Some(path_display))
    }
    #[cfg(not(desktop))]
    {
        use tauri::Manager;

        let base_dir = app
            .path()
            .document_dir()
            .or_else(|_| app.path().app_data_dir())
            .map_err(|err| CommandError::internal(format!("无法定位应用导出目录：{err}")))?;
        let dest_path = base_dir.join("exports").join(&safe_name);
        let path_display = dest_path.display().to_string();
        let data = content.into_bytes();
        tokio::task::spawn_blocking(move || {
            crate::bridge::write_bytes_atomically(&dest_path, &data)
        })
        .await
        .map_err(|err| {
            CommandError::internal(format!("异步写入移动端导出文件任务异常：{err}"))
        })??;
        Ok(Some(path_display))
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
