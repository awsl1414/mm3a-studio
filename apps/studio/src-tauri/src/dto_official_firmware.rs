//! 官方固件自动下载、本地基线缓存状态与合成结果 DTO（全 5 端共享）。

use serde::{Deserialize, Serialize};

use crate::dto::{OtaTargetProfile, PatchFotInspectDto};

/// `get_official_firmware_cache_status` 响应 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OfficialFirmwareCacheStatusDto {
    pub has_cached_baseline: bool,
    pub baseline_version: String,
    pub cached_baseline_path: Option<String>,
    pub cached_baseline_size_bytes: Option<u64>,
    pub cached_baseline_sha256: Option<String>,
    pub latest_official_version: Option<String>,
    pub latest_official_desc: Option<String>,
    pub has_newer_official_version: bool,
}

/// `prepare_official_firmware` 请求载荷。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PrepareOfficialFirmwareRequest {
    pub target_profile: OtaTargetProfile,
    #[serde(default)]
    pub xres_silent_pack: bool,
    #[serde(default)]
    pub force_redownload: bool,
    #[serde(default)]
    pub prefer_latest_stock: bool,
}

/// `prepare_official_firmware` 响应 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PreparedOfficialFirmwareDto {
    pub inspect: PatchFotInspectDto,
    pub from_cache: bool,
    pub baseline_path: String,
    pub baseline_version: String,
    pub latest_official_version: Option<String>,
    pub latest_official_desc: Option<String>,
    pub has_newer_official_version: bool,
}
