//! API-First MOONDROP Hub (`hub.moondroplab.tech`), public CDN catalog
//! (`cdn-service.moondroplab.tech`), and community PEQ (`mitsukiai.moondroplab.tech`)
//! strong-typed DTOs, endpoint descriptors, client helpers, and JSON Schema exporter.

use std::collections::BTreeMap;

use mm3a_protocol::constants::MM3A_PRODUCT_UUID;
use mm3a_protocol::{FilterType, PeqBand};
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const CDN_SERVICE_BASE_URL: &str = "https://cdn-service.moondroplab.tech";
pub const CDN_STATIC_BASE_URL: &str = "https://cdn.moondroplab.tech";
pub const MITSUKIAI_BASE_URL: &str = "https://mitsukiai.moondroplab.tech";
pub const HUB_WEB_BASE_URL: &str = "https://hub.moondroplab.tech";

/// Errors returned by MOONDROP Hub community API models and client operations.
#[derive(Debug, Error)]
pub enum CommunityError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("failed to parse frequency response curve at line {line}: {reason}")]
    InvalidFrequencyResponse { line: usize, reason: String },

    #[error("authentication token required for endpoint `{endpoint}`")]
    AuthRequired { endpoint: &'static str },
}

/// Machine-readable descriptor of a MOONDROP Hub / CDN / `MitsukiAI` API endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EndpointDescriptor {
    pub id: String,
    pub method: String,
    pub base_url: String,
    pub path: String,
    pub auth_required: bool,
    pub description: String,
}

/// Returns the complete catalog of verified MOONDROP Hub & Community API endpoints.
#[allow(clippy::too_many_lines)]
pub fn endpoint_catalog() -> Vec<EndpointDescriptor> {
    vec![
        EndpointDescriptor {
            id: "catalog_products_all".to_owned(),
            method: "GET".to_owned(),
            base_url: CDN_SERVICE_BASE_URL.to_owned(),
            path: "/api/v1/products/all".to_owned(),
            auth_required: false,
            description: "List all MOONDROP products including MM3A metadata.".to_owned(),
        },
        EndpointDescriptor {
            id: "catalog_product_detail".to_owned(),
            method: "GET".to_owned(),
            base_url: CDN_SERVICE_BASE_URL.to_owned(),
            path: format!("/api/v1/products/{MM3A_PRODUCT_UUID}"),
            auth_required: false,
            description: "Fetch detailed MOONDROP MM3A product record.".to_owned(),
        },
        EndpointDescriptor {
            id: "catalog_related_product_ota".to_owned(),
            method: "GET".to_owned(),
            base_url: CDN_SERVICE_BASE_URL.to_owned(),
            path: format!("/api/v1/related-product-ota/search?productUuid={MM3A_PRODUCT_UUID}"),
            auth_required: false,
            description:
                "Search active official OTA releases for MM3A (apply 1.2.2 mislabel filter)."
                    .to_owned(),
        },
        EndpointDescriptor {
            id: "catalog_ota_configs_all".to_owned(),
            method: "GET".to_owned(),
            base_url: CDN_SERVICE_BASE_URL.to_owned(),
            path: "/api/v1/ota-configs/all".to_owned(),
            auth_required: false,
            description:
                "List all OTA firmware packages across products (contains mislabeled 1.2.2 .bin)."
                    .to_owned(),
        },
        EndpointDescriptor {
            id: "community_configs_all".to_owned(),
            method: "GET".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/configs/all".to_owned(),
            auth_required: false,
            description: "Browse shared community PEQ configurations.".to_owned(),
        },
        EndpointDescriptor {
            id: "community_config_detail".to_owned(),
            method: "GET".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/configs/{id}".to_owned(),
            auth_required: false,
            description: "Fetch a single community PEQ configuration by ID.".to_owned(),
        },
        EndpointDescriptor {
            id: "community_configs_mine".to_owned(),
            method: "GET".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/configs/mine".to_owned(),
            auth_required: true,
            description: "List PEQ configurations authored by the authenticated account."
                .to_owned(),
        },
        EndpointDescriptor {
            id: "community_config_tags".to_owned(),
            method: "GET".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/config-tags/list".to_owned(),
            auth_required: false,
            description: "List curated community tuning tags.".to_owned(),
        },
        EndpointDescriptor {
            id: "community_config_like".to_owned(),
            method: "POST".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/configs/{id}/like".to_owned(),
            auth_required: true,
            description: "Toggle like on a community PEQ configuration.".to_owned(),
        },
        EndpointDescriptor {
            id: "community_config_favorite".to_owned(),
            method: "POST".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/configs/{id}/favorite".to_owned(),
            auth_required: true,
            description: "Toggle favorite/bookmark on a community PEQ configuration.".to_owned(),
        },
        EndpointDescriptor {
            id: "community_config_comments".to_owned(),
            method: "GET/POST".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/configs/{id}/comments".to_owned(),
            auth_required: false,
            description:
                "Read or post comments on a community PEQ configuration (POST requires auth)."
                    .to_owned(),
        },
        EndpointDescriptor {
            id: "fr_curves_list".to_owned(),
            method: "GET".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/freq-response".to_owned(),
            auth_required: false,
            description: "Fetch product frequency response measurement curves.".to_owned(),
        },
        EndpointDescriptor {
            id: "ref_response_list".to_owned(),
            method: "GET".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/refresponse/list".to_owned(),
            auth_required: false,
            description: "Fetch reference target curves (Harman, Diffuse Field, etc.).".to_owned(),
        },
        EndpointDescriptor {
            id: "account_login".to_owned(),
            method: "POST".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/account/login".to_owned(),
            auth_required: false,
            description: "Optional MOONDROP account login returning access/refresh tokens."
                .to_owned(),
        },
        EndpointDescriptor {
            id: "account_refresh".to_owned(),
            method: "POST".to_owned(),
            base_url: MITSUKIAI_BASE_URL.to_owned(),
            path: "/account/refresh".to_owned(),
            auth_required: true,
            description: "Refresh an expired MOONDROP account session token.".to_owned(),
        },
    ]
}

/// Public product metadata entry from `cdn-service.moondroplab.tech/api/v1/products/...`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProductCatalogEntry {
    pub uuid: String,
    pub model: String,
    pub name: String,
    #[serde(default)]
    pub is_speaker: bool,
    #[serde(default)]
    pub hasotaconfig: bool,
    #[serde(default)]
    pub eq_bands: Option<u8>,
    #[serde(default)]
    pub freq_response: Option<String>,
    #[serde(default)]
    pub chip_type: Option<String>,
}

/// Official OTA firmware catalog entry returned by `related-product-ota/search` or `ota-configs/all`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OtaReleaseEntry {
    pub uuid: String,
    pub name: String,
    pub version: String,
    pub file: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub status: Option<i32>,
}

impl OtaReleaseEntry {
    /// Returns the full downloadable CDN URL for this OTA artifact.
    pub fn download_url(&self) -> String {
        if self.file.starts_with("http://") || self.file.starts_with("https://") {
            self.file.clone()
        } else {
            format!(
                "{CDN_STATIC_BASE_URL}/{}",
                self.file.trim_start_matches('/')
            )
        }
    }

    /// Rejects the mislabeled official `MM3A 1.2.2` Qualcomm `APPUHDR5` `.bin` entry (Errata E-10).
    ///
    /// Genuine MM3A Bluetrum releases always have `.fot` extension and are not the mislabeled `1.2.2` file.
    pub fn is_valid_mm3a_fot_release(&self) -> bool {
        if !std::path::Path::new(&self.file)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("fot"))
        {
            return false;
        }
        let file_lower = self.file.to_ascii_lowercase();
        self.version.trim() != "1.2.2" && !file_lower.contains("jkya4194v462druyi36f6")
    }
}

/// Result of filtering an official OTA catalog list through the Errata E-10 safety gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OtaCatalogFilterReport {
    pub accepted: Vec<OtaReleaseEntry>,
    pub rejected_mislabeled: Vec<OtaReleaseEntry>,
}

/// Separates valid MM3A `.fot` OTA releases from mislabeled non-Bluetrum entries (e.g. `1.2.2.bin`).
pub fn filter_mm3a_ota_releases(entries: Vec<OtaReleaseEntry>) -> OtaCatalogFilterReport {
    let mut accepted = Vec::new();
    let mut rejected_mislabeled = Vec::new();
    for entry in entries {
        if entry.is_valid_mm3a_fot_release() {
            accepted.push(entry);
        } else {
            rejected_mislabeled.push(entry);
        }
    }
    OtaCatalogFilterReport {
        accepted,
        rejected_mislabeled,
    }
}

/// Single PEQ band inside a community-shared MOONDROP Hub configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommunityPeqBand {
    pub freq_hz: u16,
    pub q: f32,
    pub gain_db: f32,
    pub filter_type: FilterType,
}

impl CommunityPeqBand {
    pub const fn to_protocol_band(&self, index: u8) -> PeqBand {
        PeqBand {
            index,
            freq_hz: self.freq_hz,
            q: self.q,
            gain_db: self.gain_db,
            filter_type: self.filter_type,
        }
    }
}

/// Shared community PEQ configuration (`mitsukiai.moondroplab.tech/configs/...`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommunityPeqConfig {
    pub id: String,
    pub product_uuid: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub pre_gain_db: f32,
    pub bands: Vec<CommunityPeqBand>,
    #[serde(default)]
    pub likes_count: u64,
    #[serde(default)]
    pub favorites_count: u64,
    #[serde(default)]
    pub comments_count: u64,
}

/// Curated tuning tag returned by `/config-tags/list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommunityConfigTag {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: Option<String>,
}

/// Comment attached to a community PEQ configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommunityComment {
    pub id: String,
    pub config_id: String,
    pub author_name: String,
    pub content: String,
    pub created_at_ms: i64,
}

/// Engagement mutation payload (like / favorite / comment).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CommunityEngagementAction {
    ToggleLike { config_id: String, liked: bool },
    ToggleFavorite { config_id: String, favorited: bool },
    PostComment { config_id: String, content: String },
}

/// Single `(frequency_hz, spl_db)` measurement sample.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FrequencyResponsePoint {
    pub freq_hz: f64,
    pub db: f64,
}

/// Frequency response curve (`/freq-response` or official `MM3A-freq-response.txt`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FrequencyResponseCurve {
    pub name: String,
    pub product_uuid: Option<String>,
    pub points: Vec<FrequencyResponsePoint>,
}

impl FrequencyResponseCurve {
    /// Parses official whitespace/tab-separated MOONDROP FR text files (`freq_hz  db` per line).
    pub fn parse_tsv(
        name: impl Into<String>,
        product_uuid: Option<String>,
        text: &str,
    ) -> Result<Self, CommunityError> {
        let mut points = Vec::new();
        for (idx, raw_line) in text.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('*') {
                continue;
            }
            let mut cols = line.split_whitespace();
            let Some(f_str) = cols.next() else {
                continue;
            };
            let Some(db_str) = cols.next() else {
                return Err(CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: "expected `<freq_hz> <db>` columns".to_owned(),
                });
            };
            let freq_hz: f64 =
                f_str
                    .parse()
                    .map_err(|_| CommunityError::InvalidFrequencyResponse {
                        line: idx + 1,
                        reason: format!("invalid frequency `{f_str}`"),
                    })?;
            let db: f64 = db_str
                .parse()
                .map_err(|_| CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: format!("invalid dB value `{db_str}`"),
                })?;
            points.push(FrequencyResponsePoint { freq_hz, db });
        }
        Ok(Self {
            name: name.into(),
            product_uuid,
            points,
        })
    }
}

/// Reference target curve metadata returned by `/refresponse/list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReferenceResponseEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub curve: FrequencyResponseCurve,
}

/// Optional account login payload (`POST /account/login`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountLoginRequest {
    pub identifier: String,
    pub password: String,
}

/// Optional token refresh payload (`POST /account/refresh`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountRefreshRequest {
    pub refresh_token: String,
}

/// Authenticated session token bundle returned by MOONDROP Hub auth endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountSessionTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in_secs: u64,
}

/// API-First HTTP client targeting MOONDROP CDN catalog & `MitsukiAI` community endpoints.
#[derive(Debug, Clone)]
pub struct CommunityClient {
    http: reqwest::Client,
    cdn_service_base: String,
    mitsukiai_base: String,
}

impl Default for CommunityClient {
    fn default() -> Self {
        Self::new()
    }
}

impl CommunityClient {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::new(),
            cdn_service_base: CDN_SERVICE_BASE_URL.to_owned(),
            mitsukiai_base: MITSUKIAI_BASE_URL.to_owned(),
        }
    }

    pub fn with_base_urls(
        cdn_service_base: impl Into<String>,
        mitsukiai_base: impl Into<String>,
    ) -> Self {
        Self {
            http: reqwest::Client::new(),
            cdn_service_base: cdn_service_base.into(),
            mitsukiai_base: mitsukiai_base.into(),
        }
    }

    pub fn mm3a_product_url(&self) -> String {
        format!(
            "{}/api/v1/products/{MM3A_PRODUCT_UUID}",
            self.cdn_service_base.trim_end_matches('/')
        )
    }

    pub fn mm3a_ota_search_url(&self) -> String {
        format!(
            "{}/api/v1/related-product-ota/search?productUuid={MM3A_PRODUCT_UUID}",
            self.cdn_service_base.trim_end_matches('/')
        )
    }

    pub fn community_configs_all_url(&self) -> String {
        format!("{}/configs/all", self.mitsukiai_base.trim_end_matches('/'))
    }

    pub fn community_config_detail_url(&self, id: &str) -> String {
        format!("{}/configs/{id}", self.mitsukiai_base.trim_end_matches('/'))
    }

    pub fn community_tags_url(&self) -> String {
        format!(
            "{}/config-tags/list",
            self.mitsukiai_base.trim_end_matches('/')
        )
    }

    /// Fetches the MM3A product catalog record.
    pub async fn fetch_mm3a_product(&self) -> Result<ProductCatalogEntry, CommunityError> {
        let resp = self.http.get(self.mm3a_product_url()).send().await?;
        let resp = resp.error_for_status()?;
        Ok(resp.json::<ProductCatalogEntry>().await?)
    }

    /// Fetches and filters MM3A OTA releases, automatically discarding mislabeled `1.2.2.bin`.
    pub async fn fetch_mm3a_ota_releases(&self) -> Result<OtaCatalogFilterReport, CommunityError> {
        let resp = self.http.get(self.mm3a_ota_search_url()).send().await?;
        let resp = resp.error_for_status()?;
        let entries = resp.json::<Vec<OtaReleaseEntry>>().await?;
        Ok(filter_mm3a_ota_releases(entries))
    }
}

/// Exports JSON Schema (draft 2020-12 via `schemars` 1.x) for every public community API DTO.
pub fn export_schemas() -> BTreeMap<String, serde_json::Value> {
    let mut map = BTreeMap::new();
    let entries: [(&str, serde_json::Value); 12] = [
        (
            "EndpointDescriptor",
            serde_json::to_value(schema_for!(EndpointDescriptor)).expect("schema serializes"),
        ),
        (
            "ProductCatalogEntry",
            serde_json::to_value(schema_for!(ProductCatalogEntry)).expect("schema serializes"),
        ),
        (
            "OtaReleaseEntry",
            serde_json::to_value(schema_for!(OtaReleaseEntry)).expect("schema serializes"),
        ),
        (
            "OtaCatalogFilterReport",
            serde_json::to_value(schema_for!(OtaCatalogFilterReport)).expect("schema serializes"),
        ),
        (
            "CommunityPeqConfig",
            serde_json::to_value(schema_for!(CommunityPeqConfig)).expect("schema serializes"),
        ),
        (
            "CommunityConfigTag",
            serde_json::to_value(schema_for!(CommunityConfigTag)).expect("schema serializes"),
        ),
        (
            "CommunityComment",
            serde_json::to_value(schema_for!(CommunityComment)).expect("schema serializes"),
        ),
        (
            "CommunityEngagementAction",
            serde_json::to_value(schema_for!(CommunityEngagementAction))
                .expect("schema serializes"),
        ),
        (
            "FrequencyResponseCurve",
            serde_json::to_value(schema_for!(FrequencyResponseCurve)).expect("schema serializes"),
        ),
        (
            "ReferenceResponseEntry",
            serde_json::to_value(schema_for!(ReferenceResponseEntry)).expect("schema serializes"),
        ),
        (
            "AccountLoginRequest",
            serde_json::to_value(schema_for!(AccountLoginRequest)).expect("schema serializes"),
        ),
        (
            "AccountSessionTokens",
            serde_json::to_value(schema_for!(AccountSessionTokens)).expect("schema serializes"),
        ),
    ];
    for (name, schema) in entries {
        map.insert(name.to_owned(), schema);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_out_mislabeled_122_qualcomm_ota_entry() {
        let raw = vec![
            OtaReleaseEntry {
                uuid: "1ce5db76-aa13-4e9f-a9b6-00b756142dcb".to_owned(),
                name: "MM3A 1.2.5".to_owned(),
                version: "1.2.5".to_owned(),
                file: "ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot".to_owned(),
                desc: "Dim LED + +3dB".to_owned(),
                status: Some(1),
            },
            OtaReleaseEntry {
                uuid: "f671071c-2104-4352-86e4-96ced6f3a8f7".to_owned(),
                name: "MM3A".to_owned(),
                version: "1.2.2".to_owned(),
                file: "ota-config-file/JKyA4194V462DruyI36F6.bin".to_owned(),
                desc: String::new(),
                status: Some(1),
            },
        ];

        let report = filter_mm3a_ota_releases(raw);
        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.accepted[0].version, "1.2.5");
        assert_eq!(
            report.accepted[0].download_url(),
            "https://cdn.moondroplab.tech/ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot"
        );
        assert_eq!(report.rejected_mislabeled.len(), 1);
        assert_eq!(report.rejected_mislabeled[0].version, "1.2.2");
    }

    #[test]
    fn parses_official_freq_response_tsv_format() {
        let sample =
            "# MOONDROP MM3A\n20.000000\t-34.424\n1000.000000\t0.125\n20000.000000\t-2.500\n";
        let curve = FrequencyResponseCurve::parse_tsv(
            "MM3A Official",
            Some(MM3A_PRODUCT_UUID.to_owned()),
            sample,
        )
        .unwrap();
        assert_eq!(curve.points.len(), 3);
        assert!((curve.points[0].freq_hz - 20.0).abs() < 1e-6);
        assert!((curve.points[1].db - 0.125).abs() < 1e-6);
    }

    #[test]
    fn export_schemas_returns_non_empty_json_schemas() {
        let schemas = export_schemas();
        assert!(schemas.len() >= 12);
        for (name, val) in &schemas {
            assert!(val.is_object(), "schema for {name} must be a JSON object");
            assert!(
                val.get("title").is_some()
                    || val.get("properties").is_some()
                    || val.get("oneOf").is_some(),
                "schema for {name} missing expected JSON Schema fields"
            );
        }
    }
}
