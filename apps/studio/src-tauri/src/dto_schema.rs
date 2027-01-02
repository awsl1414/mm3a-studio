//! 确定性 JSON Schema 导出注册表（仅在启用 `dto-schema` feature 时编译）。

use std::collections::{BTreeMap, BTreeSet};

use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
use serde_json::{Value, json};

use crate::dto::{
    ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult, AutoEqTargetCurve, CommunityAuthMode,
    CommunityCommentDto, CommunityFavoriteResultDto, CommunityLikeResultDto, CommunityLoginRequest,
    CommunityPresetPageDto, CommunityPresetRemoteDto, CommunityRegionDto, CommunityRegisterRequest,
    CommunityRegisterResultDto, CommunitySessionDto, CommunityTagDto, DetectedFotProfile,
    FrPointDto, NotificationCategoryDto, NotificationDispatchResultDto, NotificationPermissionDto,
    NotificationSkipReasonDto, OfficialFrCatalogDto, OtaPreflightCheckItemDto, OtaPreflightDto,
    OtaTargetProfile, PatchFotInspectDto, PlatformCapabilities, PlatformFormFactor,
    PublishPresetRequest, ReferenceCurveCatalogItemDto, SendSystemNotificationRequest,
    StartBleOtaRequest, StorageChangedDomainDto, StorageChangedEventDto, SwitchActionPayload,
    SwitchPersistenceRequest,
};

struct SchemaRegistry {
    ser_gen: SchemaGenerator,
    de_gen: SchemaGenerator,
    exports: BTreeMap<String, Value>,
    de_def_names: BTreeSet<String>,
}

impl SchemaRegistry {
    fn new() -> Self {
        Self {
            ser_gen: SchemaSettings::default().for_serialize().into_generator(),
            de_gen: SchemaSettings::default().for_deserialize().into_generator(),
            exports: BTreeMap::new(),
            de_def_names: BTreeSet::new(),
        }
    }

    /// 注册 Rust → TS 输出/状态/事件 DTO（`Contract::Serialize`：所有必然序列化的字段均为必填）。
    fn register_out<T: JsonSchema>(&mut self, ts_name: &str) {
        let subschema = self.ser_gen.subschema_for::<T>();
        if let Ok(val) = serde_json::to_value(subschema) {
            self.exports.insert(ts_name.to_owned(), val);
        }
    }

    /// 注册 TS → Rust 请求/输入 DTO（`Contract::Deserialize`：带 `#[serde(default)]` 或 `Option` 的字段可选）。
    fn register_in<T: JsonSchema>(&mut self, ts_name: &str) {
        let subschema = self.de_gen.subschema_for::<T>();
        if let Ok(val) = serde_json::to_value(subschema) {
            if let Some(def_name) = val
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|s| s.strip_prefix("#/$defs/"))
            {
                self.de_def_names.insert(def_name.to_owned());
            }
            self.exports.insert(ts_name.to_owned(), val);
        }
    }

    fn into_json(self) -> Result<String, serde_json::Error> {
        let mut defs: BTreeMap<String, Value> = self
            .ser_gen
            .definitions()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        for (k, v) in self.de_gen.definitions() {
            if self.de_def_names.contains(k) || !defs.contains_key(k) {
                defs.insert(k.clone(), v.clone());
            }
        }

        serde_json::to_string_pretty(&json!({
            "schemaVersion": 1,
            "exports": self.exports,
            "$defs": defs,
        }))
    }
}

fn register_protocol_and_core_dtos(reg: &mut SchemaRegistry) {
    reg.register_out::<mm3a_protocol::InputSource>("InputSource");
    reg.register_out::<mm3a_protocol::EqPreset>("EqPreset");
    reg.register_out::<mm3a_protocol::FilterType>("FilterType");
    reg.register_out::<mm3a_protocol::FirmwareTrack>("FirmwareTrack");
    reg.register_out::<mm3a_protocol::DeviceCapabilities>("DeviceCapabilities");
    reg.register_out::<mm3a_protocol::PeqBand>("PeqBand");
    reg.register_out::<mm3a_protocol::LedMode>("LedMode");
    reg.register_out::<mm3a_protocol::LedConfig>("LedConfig");
    reg.register_out::<mm3a_protocol::SleepConfig>("SleepConfig");
    reg.register_out::<mm3a_protocol::BootConfig>("BootConfig");
    reg.register_out::<mm3a_protocol::StereoVuTelemetry>("StereoVuTelemetry");

    reg.register_out::<mm3a_core::StudioTheme>("StudioThemeId");
    reg.register_out::<mm3a_core::StudioLocale>("StudioLocale");
    reg.register_out::<mm3a_core::AmbientVisualEffect>("AmbientVisualEffect");
    reg.register_out::<mm3a_core::AmbientEffectIntensity>("AmbientEffectIntensity");
    reg.register_out::<mm3a_core::ThemeBaseScheme>("ThemeBaseScheme");
    reg.register_out::<mm3a_core::AppearanceMode>("AppearanceMode");
    reg.register_out::<mm3a_core::CustomThemeTokens>("CustomThemeTokens");
    reg.register_out::<mm3a_core::CustomThemeVariants>("CustomThemeVariants");
    reg.register_out::<mm3a_core::CustomThemeDefinition>("CustomThemeDefinition");
    reg.register_out::<mm3a_core::GlassSurfaceMode>("GlassSurfaceMode");
    reg.register_out::<mm3a_core::GlassIntensity>("GlassIntensity");
    reg.register_out::<mm3a_core::NotificationCategoryPreferences>(
        "NotificationCategoryPreferencesDto",
    );
    reg.register_out::<mm3a_core::NotificationPreferences>("NotificationPreferencesDto");
    reg.register_out::<mm3a_core::AppUpdatePreferences>("AppUpdatePreferencesDto");
}

fn register_ai_dtos(reg: &mut SchemaRegistry) {
    reg.register_out::<mm3a_ai::AiProviderKind>("AiProviderKind");
    reg.register_out::<mm3a_ai::AiFeatureKind>("AiFeatureKind");
    reg.register_out::<mm3a_ai::AiReplySource>("AiReplySource");
    reg.register_out::<mm3a_ai::AiMascotMood>("AiMascotMood");
    reg.register_out::<mm3a_ai::AiMascotPose>("AiMascotPose");
    reg.register_out::<mm3a_ai::AiMascotInteractionKind>("AiMascotInteractionKind");
    reg.register_out::<mm3a_ai::AiFeatureBindings>("AiFeatureBindingsDto");
    reg.register_out::<mm3a_ai::AiProviderPreset>("AiProviderPresetDto");
    reg.register_out::<mm3a_ai::AiModelProfileSummary>("AiModelProfileSummaryDto");
    reg.register_out::<mm3a_ai::AiSecretStorageBackend>("AiSecretStorageBackend");
    reg.register_out::<mm3a_ai::AiConfigStatus>("AiStatusDto");
    reg.register_in::<mm3a_ai::SaveAiConfigRequest>("SaveAiConfigRequest");
    reg.register_in::<mm3a_ai::UpsertAiProfileRequest>("UpsertAiProfileRequest");
    reg.register_in::<mm3a_ai::AiProfileDraft>("AiProfileDraftDto");
    reg.register_in::<mm3a_ai::TestAiConnectionRequest>("TestAiConnectionRequest");
    reg.register_in::<mm3a_ai::FetchAiModelsRequest>("FetchAiModelsRequest");
    reg.register_out::<mm3a_ai::AiDiscoveredModel>("AiDiscoveredModelDto");
    reg.register_out::<mm3a_ai::AiModelDiscoveryResult>("AiModelDiscoveryResultDto");
    reg.register_out::<mm3a_ai::AiImportProfilesResult>("AiImportProfilesResultDto");
    reg.register_in::<mm3a_ai::AiAcousticContext>("AiAcousticContextDto");
    reg.register_in::<mm3a_ai::AiMascotRequest>("AiMascotRequestDto");
    reg.register_out::<mm3a_ai::AiMascotReply>("AiMascotReplyDto");
    reg.register_out::<mm3a_ai::AiPeqBandProposal>("AiPeqBandProposalDto");
    reg.register_in::<mm3a_ai::AiPeqRequest>("AiPeqRequestDto");
    reg.register_out::<mm3a_ai::AiPeqSuggestion>("AiPeqSuggestionDto");
    reg.register_in::<mm3a_ai::AiDiagnosticRequest>("AiDiagnosticRequestDto");
    reg.register_out::<mm3a_ai::AiDiagnosticAdvice>("AiDiagnosticAdviceDto");
    reg.register_out::<mm3a_ai::AiConnectionTestResult>("AiConnectionTestResultDto");
}

fn register_storage_dtos(reg: &mut SchemaRegistry) {
    reg.register_out::<mm3a_storage::PeqProfileKind>("StoragePeqProfileKind");
    reg.register_out::<mm3a_storage::PeqSourceKind>("StoragePeqSourceKind");
    reg.register_out::<mm3a_storage::StoredPeqBand>("StoredPeqBandDto");
    reg.register_out::<mm3a_storage::PeqProfile>("StoragePeqProfileDto");
    reg.register_out::<mm3a_storage::CustomTargetCurve>("StorageCustomTargetCurveDto");
    reg.register_out::<mm3a_storage::MeasurementChannelMode>("StorageMeasurementChannelMode");
    reg.register_out::<mm3a_storage::RoomMeasurement>("StorageRoomMeasurementDto");
    reg.register_out::<mm3a_storage::CommunityFavoriteCacheEntry>(
        "StorageCommunityFavoriteEntryDto",
    );
    reg.register_out::<mm3a_storage::AiScene>("StorageAiScene");
    reg.register_out::<mm3a_storage::AiMessageRole>("StorageAiMessageRole");
    reg.register_out::<mm3a_storage::AiMessageSource>("StorageAiMessageSource");
    reg.register_out::<mm3a_storage::AiConversation>("StorageAiConversationDto");
    reg.register_out::<mm3a_storage::AiMessage>("StorageAiMessageDto");
    reg.register_out::<mm3a_storage::KvNamespace>("StorageKvNamespace");
    reg.register_out::<mm3a_storage::KvEntry>("StorageKvEntryDto");
    reg.register_out::<mm3a_storage::BlobPurpose>("StorageBlobPurpose");
    reg.register_out::<mm3a_storage::AssetBlobMeta>("StorageAssetBlobMetaDto");
    reg.register_out::<mm3a_storage::ImportMode>("StorageImportMode");
    reg.register_out::<mm3a_storage::ImportReport>("StorageImportReportDto");
    reg.register_out::<mm3a_storage::StorageStats>("StorageStatsDto");
    reg.register_out::<mm3a_storage::MaintenanceReport>("MaintenanceReportDto");
}

fn register_studio_shared_dtos(reg: &mut SchemaRegistry) {
    reg.register_out::<crate::error::ErrorCode>("ErrorCode");
    reg.register_out::<crate::error::CommandError>("CommandError");
    reg.register_out::<PlatformFormFactor>("PlatformFormFactor");
    reg.register_out::<PlatformCapabilities>("PlatformCapabilities");
    reg.register_out::<AutoEqTargetCurve>("AutoEqTargetCurve");
    reg.register_out::<FrPointDto>("FrPointDto");
    reg.register_in::<AutoEqSolveRequest>("AutoEqSolveRequest");
    reg.register_out::<AutoEqSolveResult>("AutoEqSolveResult");
    reg.register_out::<ApoImportResult>("ApoImportResult");
    reg.register_out::<CommunityRegionDto>("CommunityRegion");
    reg.register_out::<CommunityAuthMode>("CommunityAuthMode");
    reg.register_out::<CommunitySessionDto>("CommunitySessionDto");
    reg.register_in::<CommunityLoginRequest>("CommunityLoginRequest");
    reg.register_in::<CommunityRegisterRequest>("CommunityRegisterRequest");
    reg.register_out::<CommunityRegisterResultDto>("CommunityRegisterResultDto");
    reg.register_out::<CommunityPresetRemoteDto>("CommunityPresetRemoteDto");
    reg.register_out::<CommunityPresetPageDto>("CommunityPresetPageDto");
    reg.register_out::<CommunityLikeResultDto>("CommunityLikeResultDto");
    reg.register_out::<CommunityFavoriteResultDto>("CommunityFavoriteResultDto");
    reg.register_out::<CommunityCommentDto>("CommunityCommentDto");
    reg.register_out::<CommunityTagDto>("CommunityTagDto");
    reg.register_out::<ReferenceCurveCatalogItemDto>("ReferenceCurveCatalogItemDto");
    reg.register_out::<OfficialFrCatalogDto>("OfficialFrCatalogDto");
    reg.register_in::<PublishPresetRequest>("PublishPresetRequest");
    reg.register_out::<OtaTargetProfile>("OtaTargetProfile");
    reg.register_out::<DetectedFotProfile>("DetectedFotProfile");
    reg.register_out::<PatchFotInspectDto>("PatchFotInspectDto");
    reg.register_out::<crate::dto_official_firmware::OfficialFirmwareCacheStatusDto>(
        "OfficialFirmwareCacheStatusDto",
    );
    reg.register_in::<crate::dto_official_firmware::PrepareOfficialFirmwareRequest>(
        "PrepareOfficialFirmwareRequest",
    );
    reg.register_out::<crate::dto_official_firmware::PreparedOfficialFirmwareDto>(
        "PreparedOfficialFirmwareDto",
    );
    reg.register_out::<OtaPreflightCheckItemDto>("OtaPreflightCheckItemDto");
    reg.register_out::<OtaPreflightDto>("OtaPreflightDto");
    reg.register_in::<StartBleOtaRequest>("StartBleOtaRequest");
    reg.register_out::<crate::switch_policy::SwitchPersistenceMode>("SwitchPersistenceMode");
    reg.register_out::<crate::switch_policy::SwitchPersistencePolicy>("SwitchPersistencePolicy");
    reg.register_out::<crate::switch_policy::SwitchControlId>("SwitchControlId");
    reg.register_out::<crate::switch_policy::SwitchPolicyEntry>("SwitchPolicyEntry");
    reg.register_in::<SwitchActionPayload>("SwitchActionPayload");
    reg.register_in::<SwitchPersistenceRequest>("SwitchPersistenceRequest");
    reg.register_out::<NotificationCategoryDto>("NotificationCategory");
    reg.register_out::<NotificationPermissionDto>("NotificationPermission");
    reg.register_out::<NotificationSkipReasonDto>("NotificationSkipReason");
    reg.register_in::<SendSystemNotificationRequest>("SendSystemNotificationRequest");
    reg.register_out::<NotificationDispatchResultDto>("NotificationDispatchResultDto");
    reg.register_out::<StorageChangedDomainDto>("StorageChangedDomain");
    reg.register_out::<StorageChangedEventDto>("StorageChangedEventDto");
    reg.register_out::<crate::snapshot::ConnectionPhase>("ConnectionPhase");
    reg.register_out::<crate::snapshot::FirmwareUpdateState>("FirmwareUpdateState");
    reg.register_out::<crate::snapshot::FirmwareUpdateStatusDto>("FirmwareUpdateStatusDto");
    reg.register_out::<crate::snapshot::model::AudioStreamInfoDto>("AudioStreamInfoDto");
    reg.register_out::<crate::snapshot::OtaStatusDto>("OtaStatusDto");
    reg.register_out::<crate::snapshot::model::DiagnosticSummaryDto>("DiagnosticSummaryDto");
    reg.register_out::<crate::snapshot::VisualPreferencesDto>("VisualPreferencesDto");
    reg.register_out::<crate::snapshot::StudioSnapshotDto>("StudioSnapshotDto");
    reg.register_out::<crate::liquid_glass::LiquidGlassCapabilitiesDto>(
        "LiquidGlassCapabilitiesDto",
    );
    reg.register_in::<crate::liquid_glass::LiquidGlassApplyRequest>("LiquidGlassApplyRequest");
    reg.register_out::<crate::updater_source::AppUpdateInstallSource>("AppUpdateInstallSource");
    reg.register_out::<crate::updater::AppUpdateProgressStage>("AppUpdateProgressStage");
    reg.register_out::<crate::updater::AppUpdateCheckResult>("AppUpdateCheckResultDto");
    reg.register_out::<crate::updater::AppUpdateProgressEvent>("AppUpdateProgressEventDto");
    reg.register_out::<crate::updater::AppUpdateInstallResult>("AppUpdateInstallResultDto");
    reg.register_out::<crate::power_events::PowerEventKind>("PowerEventKind");
    reg.register_out::<crate::power_events::PowerEventSource>("PowerEventSource");
    reg.register_out::<crate::power_events::PowerLifecycleStatusDto>("PowerLifecycleStatusDto");
}

#[cfg(desktop)]
fn register_studio_desktop_dtos(reg: &mut SchemaRegistry) {
    use crate::dto::{
        BuildPatchFotRequest, DebugRamSnapshotDto, DebugRingEventDto, EvaluateForegroundAppRequest,
        I2cRegisterSnapshotDto, PatchProfileId, SyncAutomationConfigRequest,
    };

    reg.register_out::<PatchProfileId>("PatchProfileId");
    reg.register_in::<BuildPatchFotRequest>("BuildPatchFotRequest");
    reg.register_out::<I2cRegisterSnapshotDto>("I2cRegisterSnapshot");
    reg.register_out::<DebugRingEventDto>("DebugRingEventDto");
    reg.register_out::<DebugRamSnapshotDto>("DebugRamSnapshotDto");
    reg.register_in::<SyncAutomationConfigRequest>("SyncAutomationConfigRequest");
    reg.register_in::<EvaluateForegroundAppRequest>("EvaluateForegroundAppRequest");
    reg.register_out::<crate::linux_udev::LinuxUsbPermissionState>("LinuxUsbPermissionState");
    reg.register_out::<crate::linux_udev::LinuxUsbPermissionStatusDto>(
        "LinuxUsbPermissionStatusDto",
    );
    reg.register_out::<crate::linux_udev::LinuxUsbAuthResultDto>("LinuxUsbAuthResultDto");
    reg.register_out::<crate::mascot::MascotDockEdge>("MascotDockEdge");
    reg.register_out::<crate::mascot::MascotLogicalRectDto>("MascotLogicalRectDto");
    reg.register_in::<crate::mascot::MascotSpawnAnchorDto>("MascotSpawnAnchorDto");
    reg.register_out::<crate::mascot::MascotHitRectDto>("MascotHitRectDto");
    reg.register_out::<crate::mascot::WindowAnchorRectDto>("WindowAnchorRectDto");
    reg.register_out::<crate::mascot::PopoverDockPoseDto>("PopoverDockPoseDto");
    reg.register_out::<crate::mascot::MascotAnchorReason>("MascotAnchorReason");
    reg.register_out::<crate::mascot::MascotAnchorEventDto>("MascotAnchorEventDto");
    reg.register_out::<crate::mascot::MascotCommandEventDto>("MascotCommandEventDto");
    reg.register_out::<crate::mascot::MascotDesktopStateDto>("MascotDesktopStateDto");
    reg.register_out::<crate::automation_runtime::HotkeyAction>("HotkeyActionKey");
    reg.register_out::<crate::automation_runtime::HotkeyBindingDto>("HotkeyBinding");
    reg.register_in::<crate::automation_runtime::SceneRuleDto>("AppSceneRule");
    reg.register_out::<crate::automation_runtime::ShortcutBackendMode>("ShortcutBackendMode");
    reg.register_out::<crate::automation_runtime::ForegroundMonitorMode>("ForegroundMonitorMode");
    reg.register_out::<crate::automation_runtime::HotkeyCliMappingDto>("HotkeyCliMappingDto");
    reg.register_out::<crate::automation_runtime::AutomationRuntimeStatusDto>(
        "AutomationRuntimeStatusDto",
    );
    reg.register_out::<crate::automation_runtime::AutomationStateDto>("AutomationStateDto");
}

pub fn export_json() -> Result<String, serde_json::Error> {
    let mut reg = SchemaRegistry::new();
    register_protocol_and_core_dtos(&mut reg);
    register_ai_dtos(&mut reg);
    register_storage_dtos(&mut reg);
    register_studio_shared_dtos(&mut reg);
    #[cfg(desktop)]
    register_studio_desktop_dtos(&mut reg);
    reg.into_json()
}
