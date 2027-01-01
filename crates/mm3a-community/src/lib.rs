//! API-First 水月雨 Hub（`hub.moondroplab.tech`）、社区 PEQ / 账号 / 产品 OTA 服务
//! （`cdn-service.moondroplab.tech`）与静态 CDN（`cdn.moondroplab.tech`）的
//! 强类型 DTO、多区域配置、鉴权刷新管理器、PEQ 安全钳位器与异步 HTTP 客户端。

pub mod auth;
#[cfg(feature = "client")]
pub mod client;
pub mod credentials;
pub mod error;
pub mod models;
pub mod region;
pub mod sanitizer;

#[cfg(feature = "client")]
pub use auth::AuthSessionManager;
pub use auth::{
    AccountEmailRegisterRequest, AccountLoginRequest, AccountLoginResponse, AccountRefreshRequest,
    AccountSessionTokens, BindPhoneRequest, DEFAULT_TOKEN_TTL_SECS, ForgotPasswordRequest,
    REDACTED_MARKER, REGISTER_EMAIL_MAX_CHARS, REGISTER_PASSWORD_MAX_CHARS,
    REGISTER_PASSWORD_MIN_CHARS, REGISTER_USERNAME_MAX_CHARS, REGISTER_USERNAME_MIN_CHARS,
    TOKEN_REFRESH_LEAD_SECS, VerificationCodeRequest, WireLoginPayload, is_email_address,
    is_mainland_cn_phone, validate_email_for_code,
};
#[cfg(feature = "client")]
pub use client::{
    CommunityClient, CommunityClientConfig, DEFAULT_CONNECT_TIMEOUT, DEFAULT_TIMEOUT,
    DEFAULT_USER_AGENT,
};
pub use credentials::{
    CREDENTIALS_FILE_NAME, CREDENTIALS_FILE_SCHEMA_VERSION, CredentialStore,
    InMemoryCredentialStore, IsolatedFileCredentialStore, KEYRING_SERVICE_NAME, KeyringBackend,
    LayeredCredentialStore, StoredRegionCredentials, SystemKeyringBridge,
    UnavailableKeyringBackend, mask_account_hint,
};
pub use error::CommunityError;
#[cfg(feature = "schemars")]
pub use models::try_export_schemas;
pub use models::{
    ApiEnvelopeResponse, CommunityComment, CommunityCommentCreateRequest,
    CommunityCommentItemPayload, CommunityConfigTag, CommunityEngagementAction, CommunityFileType,
    CommunityPeqBand, CommunityPeqConfig, EXPECTED_MM3A_FOT_SIZE_BYTES, EndpointDescriptor,
    FrequencyResponseCurve, FrequencyResponsePoint, MISLABELED_122_FILE_MARKER,
    MISLABELED_122_SIZE_BYTES, MISLABELED_122_UUID, MM3A_OFFICIAL_125_UUID,
    OFFICIAL_SPEAKER_TARGET_CURVES, OtaCatalogFilterReport, OtaReleaseEntry, PeqConfigPageResponse,
    PeqConfigType, PeqListQuery, PeqOrderType, ProductCatalogEntry, ReferenceResponseEntry,
    SpeakerTargetCurveId, SpeakerTargetCurveMeta, endpoint_catalog, filter_mm3a_ota_releases,
    official_speaker_target_curves, parse_peq_file_json, select_mm3a_official_release,
};
pub use region::{
    CDN_OVERSEAS_STATIC_BASE_URL, CDN_SERVICE_BASE_URL, CDN_STATIC_BASE_URL, CommunityRegion,
    HUB_WEB_BASE_URL, HUB_WEB_GLOBAL_BASE_URL, HUB_WEB_JP_BASE_URL, build_api_url, resolve_cdn_url,
};
pub use sanitizer::{
    PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PEQ_GAIN_MAX_DB, PEQ_GAIN_MIN_DB, PEQ_Q_MAX, PEQ_Q_MIN,
    SanitizedPeq, sanitize_community_peq_for_mm3a, sanitize_community_peq_strict,
};
