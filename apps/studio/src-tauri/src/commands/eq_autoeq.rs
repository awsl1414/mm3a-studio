//! PEQ 写入、AutoEQ 求解与 Equalizer APO / REW 文本导入导出 IPC 处理器（重计算全量 `spawn_blocking`）。

use mm3a_protocol::PeqBand;
use tauri::AppHandle;

use crate::dto::{ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult};
use crate::error::CommandError;
use crate::state::{StudioSnapshotDto, StudioState};

use super::{broadcast_snapshot, trace_clock, trace_snapshot_command};

pub(super) async fn set_peq_band(
    app: &AppHandle,
    state: &StudioState,
    band: PeqBand,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_peq_band_async(band).await;
    trace_snapshot_command(state, "set_peq_band", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn apply_peq_bands(
    app: &AppHandle,
    state: &StudioState,
    bands: Vec<PeqBand>,
    pre_gain_db: f32,
    persist: bool,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state
        .apply_peq_bands_async(bands, pre_gain_db, persist)
        .await;
    trace_snapshot_command(state, "apply_peq_bands", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn set_pre_gain_db(
    app: &AppHandle,
    state: &StudioState,
    pre_gain_db: f32,
) -> Result<StudioSnapshotDto, CommandError> {
    let started = trace_clock();
    let res = state.set_pre_gain_db_async(pre_gain_db).await;
    trace_snapshot_command(state, "set_pre_gain_db", started, &res);
    let snapshot = res?;
    broadcast_snapshot(app, &snapshot);
    Ok(snapshot)
}

pub(super) async fn solve_autoeq(
    state: &StudioState,
    req: AutoEqSolveRequest,
) -> Result<AutoEqSolveResult, CommandError> {
    state.solve_autoeq_async(req).await
}

pub(super) async fn import_apo_text(
    state: &StudioState,
    text: String,
    max_bands: Option<usize>,
) -> Result<ApoImportResult, CommandError> {
    state.import_apo_text_async(text, max_bands).await
}

pub(super) async fn export_apo_text(
    state: &StudioState,
    bands: Vec<PeqBand>,
    pre_gain_db: f32,
) -> Result<String, CommandError> {
    state.export_apo_text_async(bands, pre_gain_db).await
}
