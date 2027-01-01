//! AI 多模型中心配置、OS Keyring 隔离存取与受控只读建议 IPC 处理器（全量非阻塞异步）。

use mm3a_ai::{
    AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiMascotReply,
    AiMascotRequest, AiPeqRequest, AiPeqSuggestion,
};
use tauri::{AppHandle, Emitter};

use crate::ai::AiRuntimeState;
use crate::dto::{
    AiImportProfilesResultDto, AiModelDiscoveryResultDto, AiStatusDto, FetchAiModelsRequestDto,
    SaveAiConfigRequest, TestAiConnectionRequestDto, UpsertAiProfileRequestDto,
};
use crate::error::CommandError;
use crate::state::StudioState;

use super::{AI_STATUS_EVENT, trace_clock, trace_generic_command};

fn emit_ai_status_event(app: &AppHandle, status: &AiStatusDto) {
    let _ = app.emit(AI_STATUS_EVENT, status);
}

pub(super) async fn get_ai_status(ai: &AiRuntimeState) -> AiStatusDto {
    ai.status_async().await
}

pub(super) async fn save_ai_config(
    app: &AppHandle,
    state: &StudioState,
    ai: &AiRuntimeState,
    req: SaveAiConfigRequest,
) -> Result<AiStatusDto, CommandError> {
    let started = trace_clock();
    let enabled = req.enabled;
    let active_profile_id = req.active_profile_id.clone();
    let res = ai.save_config_async(req).await;
    if let Ok(ref status) = res {
        emit_ai_status_event(app, status);
    }
    trace_generic_command(
        state,
        "save_ai_config",
        started,
        &res,
        serde_json::json!({
            "enabled": enabled,
            "activeProfileId": active_profile_id,
        }),
    );
    res
}

pub(super) async fn upsert_ai_profile(
    app: &AppHandle,
    state: &StudioState,
    ai: &AiRuntimeState,
    req: UpsertAiProfileRequestDto,
) -> Result<AiStatusDto, CommandError> {
    let started = trace_clock();
    let provider_kind = req.provider_kind;
    let clear_api_key = req.clear_api_key;
    let has_new_key = req
        .api_key
        .as_deref()
        .is_some_and(|raw| !raw.trim().is_empty());
    let set_active = req.set_active;
    let res = ai.upsert_profile_async(req).await;
    if let Ok(ref status) = res {
        emit_ai_status_event(app, status);
    }
    trace_generic_command(
        state,
        "upsert_ai_profile",
        started,
        &res,
        serde_json::json!({
            "providerKind": provider_kind,
            "updatedApiKey": has_new_key,
            "clearedApiKey": clear_api_key,
            "setActive": set_active,
        }),
    );
    res
}

pub(super) async fn delete_ai_profile(
    app: &AppHandle,
    state: &StudioState,
    ai: &AiRuntimeState,
    profile_id: String,
) -> Result<AiStatusDto, CommandError> {
    let started = trace_clock();
    let res = ai.delete_profile_async(&profile_id).await;
    if let Ok(ref status) = res {
        emit_ai_status_event(app, status);
    }
    trace_generic_command(
        state,
        "delete_ai_profile",
        started,
        &res,
        serde_json::json!({ "profileId": profile_id }),
    );
    res
}

pub(super) async fn duplicate_ai_profile(
    app: &AppHandle,
    state: &StudioState,
    ai: &AiRuntimeState,
    profile_id: String,
) -> Result<AiStatusDto, CommandError> {
    let started = trace_clock();
    let res = ai.duplicate_profile_async(&profile_id).await;
    if let Ok(ref status) = res {
        emit_ai_status_event(app, status);
    }
    trace_generic_command(
        state,
        "duplicate_ai_profile",
        started,
        &res,
        serde_json::json!({ "profileId": profile_id }),
    );
    res
}

pub(super) async fn activate_ai_profile(
    app: &AppHandle,
    state: &StudioState,
    ai: &AiRuntimeState,
    profile_id: Option<String>,
    model: Option<String>,
) -> Result<AiStatusDto, CommandError> {
    let started = trace_clock();
    let res = ai
        .activate_profile_async(profile_id.as_deref(), model.as_deref())
        .await;
    if let Ok(ref status) = res {
        emit_ai_status_event(app, status);
    }
    trace_generic_command(
        state,
        "activate_ai_profile",
        started,
        &res,
        serde_json::json!({
            "profileId": profile_id,
            "model": model,
        }),
    );
    res
}

pub(super) async fn test_ai_connection(
    app: &AppHandle,
    state: &StudioState,
    ai: &AiRuntimeState,
    req: Option<TestAiConnectionRequestDto>,
) -> Result<AiConnectionTestResult, CommandError> {
    let started = trace_clock();
    let is_draft = req.as_ref().and_then(|r| r.draft.as_ref()).is_some();
    let res = match ai.test_connection(req.as_ref()).await {
        Ok((conn_res, updated_status)) => {
            if let Some(status) = updated_status {
                emit_ai_status_event(app, &status);
            }
            Ok(conn_res)
        }
        Err(err) => {
            if !is_draft {
                emit_ai_status_event(app, &ai.status());
            }
            Err(err)
        }
    };
    trace_generic_command(
        state,
        "test_ai_connection",
        started,
        &res,
        serde_json::json!({
            "ok": res.as_ref().is_ok_and(|r| r.ok),
            "isDraft": is_draft,
        }),
    );
    res
}

pub(super) async fn fetch_ai_provider_models(
    state: &StudioState,
    ai: &AiRuntimeState,
    req: FetchAiModelsRequestDto,
) -> Result<AiModelDiscoveryResultDto, CommandError> {
    let started = trace_clock();
    let res = ai.fetch_provider_models(&req).await;
    trace_generic_command(
        state,
        "fetch_ai_provider_models",
        started,
        &res,
        serde_json::json!({
            "modelCount": res.as_ref().ok().map(|r| r.models.len()),
        }),
    );
    res
}

pub(super) async fn export_ai_profiles(
    state: &StudioState,
    ai: &AiRuntimeState,
) -> Result<String, CommandError> {
    let started = trace_clock();
    let res = ai.export_profiles_json_async().await;
    trace_generic_command(
        state,
        "export_ai_profiles",
        started,
        &res,
        serde_json::json!({ "ok": res.is_ok() }),
    );
    res
}

pub(super) async fn import_ai_profiles(
    app: &AppHandle,
    state: &StudioState,
    ai: &AiRuntimeState,
    json_text: String,
) -> Result<AiImportProfilesResultDto, CommandError> {
    let started = trace_clock();
    let res = ai.import_profiles_json_async(&json_text).await;
    if let Ok(ref imported) = res {
        emit_ai_status_event(app, &imported.status);
    }
    trace_generic_command(
        state,
        "import_ai_profiles",
        started,
        &res,
        serde_json::json!({
            "importedCount": res.as_ref().ok().map(|r| r.imported_count),
            "skippedCount": res.as_ref().ok().map(|r| r.skipped_count),
        }),
    );
    res
}

fn hydrate_ai_context_master_vol_max(state: &StudioState, ctx: &mut mm3a_ai::AiAcousticContext) {
    if ctx.master_volume_max.is_none()
        && let Ok(snap) = state.snapshot()
        && snap.master_volume_max > 0
    {
        ctx.master_volume_max = Some(snap.master_volume_max);
    }
}

pub(super) async fn ai_mascot_interact(
    state: &StudioState,
    ai: &AiRuntimeState,
    mut req: AiMascotRequest,
) -> Result<AiMascotReply, CommandError> {
    let started = trace_clock();
    hydrate_ai_context_master_vol_max(state, &mut req.context);
    let interaction = req.interaction;
    let res = ai.mascot_interact(&req).await;
    trace_generic_command(
        state,
        "ai_mascot_interact",
        started,
        &res,
        serde_json::json!({
            "interaction": interaction,
            "source": res.as_ref().ok().map(|r| r.source),
        }),
    );
    res
}

pub(super) async fn ai_suggest_peq(
    state: &StudioState,
    ai: &AiRuntimeState,
    mut req: AiPeqRequest,
) -> Result<AiPeqSuggestion, CommandError> {
    let started = trace_clock();
    hydrate_ai_context_master_vol_max(state, &mut req.context);
    let res = ai.suggest_peq(&req).await;
    trace_generic_command(
        state,
        "ai_suggest_peq",
        started,
        &res,
        serde_json::json!({
            "source": res.as_ref().ok().map(|r| r.source),
            "bandCount": res.as_ref().ok().map(|r| r.bands.len()),
        }),
    );
    res
}

pub(super) async fn ai_diagnose_issue(
    state: &StudioState,
    ai: &AiRuntimeState,
    mut req: AiDiagnosticRequest,
) -> Result<AiDiagnosticAdvice, CommandError> {
    let started = trace_clock();
    hydrate_ai_context_master_vol_max(state, &mut req.context);
    let res = ai.diagnose_issue(&req).await;
    trace_generic_command(
        state,
        "ai_diagnose_issue",
        started,
        &res,
        serde_json::json!({
            "source": res.as_ref().ok().map(|r| r.source),
            "stepCount": res.as_ref().ok().map(|r| r.steps.len()),
        }),
    );
    res
}
