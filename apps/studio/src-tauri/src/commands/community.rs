//! 水月雨官方社区认证、预设检索、收藏评论与白名单外部网页拉起 IPC 处理器。

use crate::bridge::open_community_web_command;
use crate::dto::{
    CommunityCommentDto, CommunityFavoriteResultDto, CommunityLikeResultDto, CommunityLoginRequest,
    CommunityPresetPageDto, CommunityPresetRemoteDto, CommunityRegionDto, CommunityRegisterRequest,
    CommunityRegisterResultDto, CommunitySessionDto, CommunityTagDto, FrPointDto,
    OfficialFrCatalogDto, PublishPresetRequest,
};
use crate::error::CommandError;
use crate::state::StudioState;

use super::{trace_clock, trace_generic_command};

pub(super) async fn get_community_session(
    state: &StudioState,
) -> Result<CommunitySessionDto, CommandError> {
    state.get_community_session().await
}

pub(super) async fn login_community(
    state: &StudioState,
    req: CommunityLoginRequest,
) -> Result<CommunitySessionDto, CommandError> {
    let started = trace_clock();
    let region = req.region;
    let auth_mode = req.auth_mode;
    let res = state.login_community(req).await;
    // 严格脱敏：仅记录区域与认证模式，绝不记录账号明文、密码、验证码或 Token。
    trace_generic_command(
        state,
        "login_community",
        started,
        &res,
        serde_json::json!({ "region": region, "authMode": auth_mode }),
    );
    res
}

pub(super) async fn community_send_email_code(
    state: &StudioState,
    region: CommunityRegionDto,
    email: String,
) -> Result<(), CommandError> {
    let started = trace_clock();
    let res = state.community_send_email_code(region, &email).await;
    trace_generic_command(
        state,
        "community_send_email_code",
        started,
        &res,
        serde_json::json!({ "region": region }),
    );
    res
}

pub(super) async fn community_register(
    state: &StudioState,
    request: CommunityRegisterRequest,
) -> Result<CommunityRegisterResultDto, CommandError> {
    let started = trace_clock();
    let region = request.region;
    let res = state.community_register(request).await;
    trace_generic_command(
        state,
        "community_register",
        started,
        &res,
        serde_json::json!({ "region": region }),
    );
    res
}

pub(super) async fn open_community_web(region: CommunityRegionDto) -> Result<String, CommandError> {
    tokio::task::spawn_blocking(move || open_community_web_command(region))
        .await
        .map_err(|err| CommandError::internal(format!("异步打开社区网页任务异常：{err}")))?
}

pub(super) async fn logout_community(
    state: &StudioState,
) -> Result<CommunitySessionDto, CommandError> {
    state.logout_community().await
}

pub(super) async fn list_community_presets(
    state: &StudioState,
    query: Option<String>,
    tag_id: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
    sort: Option<String>,
    featured_only: Option<bool>,
) -> Result<CommunityPresetPageDto, CommandError> {
    state
        .list_community_presets(query, tag_id, page, page_size, sort, featured_only)
        .await
}

pub(super) async fn record_community_download(
    state: &StudioState,
    preset_id: String,
) -> Result<(), CommandError> {
    state.record_community_download(&preset_id).await
}

pub(super) async fn toggle_community_like(
    state: &StudioState,
    preset_id: String,
) -> Result<CommunityLikeResultDto, CommandError> {
    state.toggle_community_like(&preset_id).await
}

pub(super) async fn toggle_community_favorite(
    state: &StudioState,
    preset_id: String,
) -> Result<CommunityFavoriteResultDto, CommandError> {
    state.toggle_community_favorite(&preset_id).await
}

pub(super) async fn list_community_favorites(
    state: &StudioState,
) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
    state.list_community_favorites().await
}

pub(super) async fn list_my_community_presets(
    state: &StudioState,
) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
    state.list_my_community_presets().await
}

pub(super) async fn delete_community_preset(
    state: &StudioState,
    preset_id: String,
) -> Result<(), CommandError> {
    state.delete_community_preset(&preset_id).await
}

pub(super) async fn list_community_tags(
    state: &StudioState,
) -> Result<Vec<CommunityTagDto>, CommandError> {
    state.list_community_tags().await
}

pub(super) async fn list_community_comments(
    state: &StudioState,
    preset_id: String,
) -> Result<Vec<CommunityCommentDto>, CommandError> {
    state.list_community_comments(&preset_id).await
}

pub(super) async fn post_community_comment(
    state: &StudioState,
    preset_id: String,
    content: String,
) -> Result<CommunityCommentDto, CommandError> {
    state.post_community_comment(&preset_id, &content).await
}

pub(super) async fn fetch_community_avatar(
    state: &StudioState,
    path_or_url: String,
) -> Result<String, CommandError> {
    state.fetch_community_avatar(&path_or_url).await
}

pub(super) async fn fetch_official_fr_catalog(
    state: &StudioState,
) -> Result<OfficialFrCatalogDto, CommandError> {
    state.fetch_official_fr_catalog().await
}

pub(super) async fn fetch_reference_curve_points(
    state: &StudioState,
    file_path: String,
) -> Result<Vec<FrPointDto>, CommandError> {
    state.fetch_reference_curve_points(&file_path).await
}

pub(super) async fn publish_community_preset(
    state: &StudioState,
    req: PublishPresetRequest,
) -> Result<CommunityPresetRemoteDto, CommandError> {
    state.publish_community_preset(req).await
}
