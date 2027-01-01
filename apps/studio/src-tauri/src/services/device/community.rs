//! 社区桥接薄委托层（直调 `self.community`）。

use crate::dto::{
    CommunityCommentDto, CommunityFavoriteResultDto, CommunityLikeResultDto, CommunityLoginRequest,
    CommunityPresetPageDto, CommunityPresetRemoteDto, CommunityRegionDto, CommunityRegisterRequest,
    CommunityRegisterResultDto, CommunitySessionDto, CommunityTagDto, FrPointDto,
    OfficialFrCatalogDto, PublishPresetRequest,
};
use crate::error::CommandError;
use crate::snapshot::StudioState;

impl StudioState {
    pub async fn get_community_session(&self) -> Result<CommunitySessionDto, CommandError> {
        self.community.get_session().await
    }

    pub async fn login_community(
        &self,
        req: CommunityLoginRequest,
    ) -> Result<CommunitySessionDto, CommandError> {
        self.community.login(req).await
    }

    pub async fn community_send_email_code(
        &self,
        region: CommunityRegionDto,
        email: &str,
    ) -> Result<(), CommandError> {
        self.community.send_email_code(region, email).await
    }

    pub async fn community_register(
        &self,
        request: CommunityRegisterRequest,
    ) -> Result<CommunityRegisterResultDto, CommandError> {
        self.community.register(request).await
    }

    pub async fn logout_community(&self) -> Result<CommunitySessionDto, CommandError> {
        self.community.logout().await
    }

    pub async fn list_community_presets(
        &self,
        query: Option<String>,
        tag_id: Option<String>,
        page: Option<u32>,
        page_size: Option<u32>,
        sort: Option<String>,
        featured_only: Option<bool>,
    ) -> Result<CommunityPresetPageDto, CommandError> {
        self.community
            .list_presets(query, tag_id, page, page_size, sort, featured_only)
            .await
    }

    pub async fn record_community_download(&self, preset_id: &str) -> Result<(), CommandError> {
        self.community.record_download(preset_id).await
    }

    pub async fn toggle_community_like(
        &self,
        preset_id: &str,
    ) -> Result<CommunityLikeResultDto, CommandError> {
        self.community.toggle_like(preset_id).await
    }

    pub async fn toggle_community_favorite(
        &self,
        preset_id: &str,
    ) -> Result<CommunityFavoriteResultDto, CommandError> {
        self.community.toggle_favorite(preset_id).await
    }

    pub async fn list_community_favorites(
        &self,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        self.community.list_favorites().await
    }

    pub async fn list_my_community_presets(
        &self,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        self.community.list_my_presets().await
    }

    pub async fn delete_community_preset(&self, preset_id: &str) -> Result<(), CommandError> {
        self.community.delete_preset(preset_id).await
    }

    pub async fn list_community_tags(&self) -> Result<Vec<CommunityTagDto>, CommandError> {
        self.community.list_tags().await
    }

    pub async fn list_community_comments(
        &self,
        preset_id: &str,
    ) -> Result<Vec<CommunityCommentDto>, CommandError> {
        self.community.list_comments(preset_id).await
    }

    pub async fn post_community_comment(
        &self,
        preset_id: &str,
        content: &str,
    ) -> Result<CommunityCommentDto, CommandError> {
        self.community.post_comment(preset_id, content).await
    }

    #[cfg(test)]
    pub(crate) fn cached_preset_comments_count(&self, preset_id: &str) -> Option<u32> {
        self.community.cached_preset_comments_count(preset_id)
    }

    pub async fn fetch_community_avatar(&self, path_or_url: &str) -> Result<String, CommandError> {
        self.community.fetch_avatar_data_url(path_or_url).await
    }

    pub async fn fetch_official_fr_catalog(&self) -> Result<OfficialFrCatalogDto, CommandError> {
        self.community.fetch_official_fr_catalog().await
    }

    pub async fn fetch_reference_curve_points(
        &self,
        file_path: &str,
    ) -> Result<Vec<FrPointDto>, CommandError> {
        self.community.fetch_reference_curve_points(file_path).await
    }

    pub async fn publish_community_preset(
        &self,
        req: PublishPresetRequest,
    ) -> Result<CommunityPresetRemoteDto, CommandError> {
        self.community.publish_preset(req).await
    }
}
