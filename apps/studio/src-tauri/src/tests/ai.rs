#![allow(unused_imports)]
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mm3a_core::{
    AmbientEffectIntensity, AmbientVisualEffect, CoreError, NotificationCategoryPreferences,
    NotificationPreferences, OtaError, StudioLocale, StudioTheme,
};
use mm3a_fot::FotError;
use mm3a_protocol::{
    DebugRingLog, DeviceCapabilities, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig,
    LedMode, PeqBand, ProtocolError, SleepConfig,
};
use serde::{Deserialize, Serialize};

use super::fixtures::*;
use super::harness::*;
use crate::dto::{
    AiStatusDto, CommunityRegionDto, CommunityRegisterResultDto, DebugRamSnapshotDto,
    DebugRingEventDto, MaintenanceReportDto, NotificationCategoryDto, NotificationPermissionDto,
    NotificationSkipReasonDto, PlatformCapabilities, PlatformFormFactor,
    SendSystemNotificationRequest,
};
use crate::error::{CommandError, ErrorCode};
use crate::notifications::{
    DEVICE_CONNECTION_COOLDOWN_MS, NotificationRuntimeState, TRAY_MINIMIZE_HINT_DEDUPE_KEY,
    evaluate_dispatch_gate,
};
use crate::prefs_store::FilePreferenceStore;
use crate::state::{
    StorageMaintenanceState, StudioSnapshotDto, StudioState, VisualPreferencesDto,
    default_peq_bands, require_daemon_rpc_bool, require_daemon_rpc_u8, require_daemon_rpc_u16,
    volume_step_to_db,
};
use crate::switch_policy::{SwitchPolicyEntry, switch_policy_table_for_track};
#[cfg(desktop)]
use crate::tray::{
    CloseOrQuitDecision, POPOVER_BLUR_DEBOUNCE, POPOVER_BLUR_DEBOUNCE_WAYLAND, POPOVER_WINDOW_SIZE,
    PopoverAction, PopoverToggleTracker, decide_close_or_quit, popover_blur_debounce, tray_strings,
};

async fn assert_ai_offline_contracts(reloaded: &crate::ai::AiRuntimeState) {
    use crate::dto::SaveAiConfigRequest;
    use mm3a_ai::{
        AiAcousticContext, AiDiagnosticRequest, AiFeatureBindings, AiMascotInteractionKind,
        AiMascotRequest, AiPeqRequest, AiProviderKind, AiReplySource,
    };

    let offline_status = reloaded
        .save_config(SaveAiConfigRequest {
            enabled: false,
            active_profile_id: None,
            feature_bindings: AiFeatureBindings::default(),
            enable_mascot_chat: true,
            enable_peq_assistant: true,
            enable_diagnostics: true,
        })
        .expect("switch offline via save_config");
    assert!(!offline_status.enabled);
    assert_eq!(
        offline_status.active_provider_kind,
        AiProviderKind::OfflineRule
    );

    assert!(
        reloaded
            .test_connection(None)
            .await
            .expect("offline test")
            .0
            .ok
    );
    let mascot = reloaded
        .mascot_interact(&AiMascotRequest {
            interaction: AiMascotInteractionKind::Pat,
            user_message: None,
            recent_lines: Vec::new(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("offline mascot");
    assert_eq!(mascot.source, AiReplySource::LocalRuleFallback);
    assert!(!mascot.text.contains('!') && !mascot.text.contains('！'));

    let peq = reloaded
        .suggest_peq(&AiPeqRequest {
            prompt: "低频收敛、人声更靠前、柔和耐听".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("offline peq");
    assert!(peq.bands.len() == 8 && peq.recommended_pre_gain_db <= 0.0);

    let diag = reloaded
        .diagnose_issue(&AiDiagnosticRequest {
            symptom: "蓝牙没有声音".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("offline diag");
    assert_ne!(diag.steps.len(), 0);
}

fn assert_ai_profile_redacted_and_persisted(
    storage: &mm3a_storage::StorageEngine,
    paths: &mm3a_storage::StoragePaths,
    secrets_path: &std::path::Path,
) {
    use crate::ai::{AI_PROVIDERS_KV_KEY, AiRuntimeState};
    use mm3a_ai::{AiProviderKind, DEFAULT_AI_TIMEOUT_MS, UpsertAiProfileRequest};

    let kv_json =
        serde_json::to_string(&storage.get_kv(AI_PROVIDERS_KV_KEY).unwrap().unwrap().value)
            .unwrap();
    assert!(!kv_json.contains("sk-studio-secret") && !kv_json.contains("apiKey"));
    let bundle_json = storage
        .export_bundle_json("0.1.0", "2026-12-30T00:00:00Z", None)
        .unwrap();
    assert!(!bundle_json.contains("sk-studio-secret"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(secrets_path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }

    let reloaded = AiRuntimeState::new(
        Arc::new(mm3a_storage::StorageEngine::open(paths.clone()).unwrap()),
        Some(secrets_path.to_path_buf()),
    );
    assert_eq!(
        reloaded.status().profiles[0].api_key_mask.as_deref(),
        Some("****abcd")
    );
    assert_eq!(
        reloaded
            .activate_profile(Some("openai-main"), Some("gpt-4.1-mini"))
            .unwrap()
            .active_model,
        "gpt-4.1-mini"
    );
    assert_eq!(
        reloaded
            .duplicate_profile("openai-main")
            .unwrap()
            .profiles
            .len(),
        2
    );

    let exported = reloaded.export_profiles_json().unwrap();
    assert!(!exported.contains("sk-studio-secret") && !exported.contains("abcd"));
    let reimport = reloaded.import_profiles_json(&exported).unwrap();
    assert_eq!((reimport.imported_count, reimport.skipped_count), (0, 2));

    let cleared = reloaded
        .upsert_profile(UpsertAiProfileRequest {
            id: Some("openai-main".to_owned()),
            name: "OpenAI Main".to_owned(),
            provider_kind: AiProviderKind::OpenAiResponses,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4.1-mini".to_owned(),
            available_models: vec!["gpt-4.1-mini".to_owned()],
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            api_key: None,
            clear_api_key: true,
            set_active: false,
        })
        .unwrap();
    assert!(!cleared.profiles[0].has_api_key && cleared.profiles[0].api_key_mask.is_none());
}

#[tokio::test]
async fn ai_runtime_config_persistence_redaction_and_offline_contract() {
    use crate::ai::{AI_SECRETS_FILE_NAME, AiRuntimeState};
    use mm3a_ai::{
        AI_CONFIG_SCHEMA_VERSION, AiProviderKind, REDACTED_API_KEY, UpsertAiProfileRequest,
    };
    use mm3a_storage::{StorageEngine, StoragePaths};

    let tmp_dir = unique_temp_dir("ai-test");
    let paths = StoragePaths::under_root(&tmp_dir);
    let secrets_path = paths.config_dir.join(AI_SECRETS_FILE_NAME);
    let storage = Arc::new(StorageEngine::open(paths.clone()).expect("open storage engine"));

    let upsert_req = UpsertAiProfileRequest {
        id: Some("openai-main".to_owned()),
        name: "OpenAI Main".to_owned(),
        provider_kind: AiProviderKind::OpenAiResponses,
        base_url: "https://api.openai.com/v1".to_owned(),
        model: "gpt-5-mini".to_owned(),
        available_models: vec!["gpt-5-mini".to_owned(), "gpt-4.1-mini".to_owned()],
        timeout_ms: 12_000,
        api_key: Some("sk-studio-secret-abcd".to_owned()),
        clear_api_key: false,
        set_active: true,
    };
    let req_debug = format!("{upsert_req:?}");
    assert!(req_debug.contains(REDACTED_API_KEY) && !req_debug.contains("sk-studio-secret"));

    let runtime = AiRuntimeState::new(Arc::clone(&storage), Some(secrets_path.clone()));
    let saved = runtime
        .upsert_profile(upsert_req)
        .expect("upsert ai profile");
    assert_eq!(saved.schema_version, AI_CONFIG_SCHEMA_VERSION);
    assert!(saved.enabled && saved.active_profile_id.as_deref() == Some("openai-main"));
    assert_eq!(saved.profiles[0].api_key_mask.as_deref(), Some("****abcd"));
    assert_eq!(saved.provider_presets.len(), 9);
    assert!(
        !serde_json::to_string(&saved)
            .unwrap()
            .contains("sk-studio-secret")
    );

    assert_ai_profile_redacted_and_persisted(&storage, &paths, &secrets_path);
    let reloaded = AiRuntimeState::new(
        Arc::new(StorageEngine::open(paths).unwrap()),
        Some(secrets_path),
    );
    assert_ai_offline_contracts(&reloaded).await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

struct MockKeyringBackend {
    available: std::sync::atomic::AtomicBool,
    fail_writes: std::sync::atomic::AtomicBool,
    entries: std::sync::Mutex<BTreeMap<(String, String), String>>,
}

impl MockKeyringBackend {
    fn new() -> Self {
        Self {
            available: std::sync::atomic::AtomicBool::new(true),
            fail_writes: std::sync::atomic::AtomicBool::new(false),
            entries: std::sync::Mutex::new(BTreeMap::new()),
        }
    }

    fn entry_value(&self, service: &str, account: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap()
            .get(&(service.to_owned(), account.to_owned()))
            .cloned()
    }
}

impl mm3a_community::KeyringBackend for MockKeyringBackend {
    fn name(&self) -> &'static str {
        "mock-os-keyring"
    }

    fn is_available(&self) -> bool {
        self.available.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn get_secret(
        &self,
        service: &str,
        account: &str,
    ) -> Result<Option<String>, mm3a_community::CommunityError> {
        Ok(self.entry_value(service, account))
    }

    fn set_secret(
        &self,
        service: &str,
        account: &str,
        secret: &str,
    ) -> Result<(), mm3a_community::CommunityError> {
        if self.fail_writes.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(mm3a_community::CommunityError::CredentialStore {
                operation: "mock_set",
                message: "simulated keyring write denied".to_owned(),
            });
        }
        self.entries
            .lock()
            .unwrap()
            .insert((service.to_owned(), account.to_owned()), secret.to_owned());
        Ok(())
    }

    fn delete_secret(
        &self,
        service: &str,
        account: &str,
    ) -> Result<(), mm3a_community::CommunityError> {
        self.entries
            .lock()
            .unwrap()
            .remove(&(service.to_owned(), account.to_owned()));
        Ok(())
    }
}

fn assert_zero_canary_on_disk(
    paths: &mm3a_storage::StoragePaths,
    storage: &mm3a_storage::StorageEngine,
    status_dto: &AiStatusDto,
    canary: &str,
) {
    let needle = canary.as_bytes();
    let has = |buf: &[u8]| !needle.is_empty() && buf.windows(needle.len()).any(|w| w == needle);
    assert!(!has(&std::fs::read(paths.db_path()).unwrap()));
    for suffix in ["-wal", "-shm"] {
        let wal = std::path::PathBuf::from(format!("{}{suffix}", paths.db_path().display()));
        if wal.exists() {
            assert!(!has(&std::fs::read(&wal).unwrap()));
        }
    }
    assert!(!has(&std::fs::read(paths.preferences_path()).unwrap()));
    assert!(
        !storage
            .export_bundle_json("0.1.0", "2026-12-30T15:10:00Z", None)
            .unwrap()
            .contains(canary)
    );
    assert!(!serde_json::to_string(status_dto).unwrap().contains(canary));
}

#[test]
fn ai_l4_os_keyring_priority_fallback_and_zero_canary_leak_across_all_disk_artifacts() {
    use crate::ai::{
        AI_KEYRING_ACCOUNT_NAME, AI_KEYRING_SERVICE_NAME, AI_SECRETS_FILE_NAME, AiRuntimeState,
    };
    use mm3a_ai::{
        AiProviderKind, AiSecretStorageBackend, DEFAULT_AI_TIMEOUT_MS, UpsertAiProfileRequest,
    };
    use mm3a_community::KeyringBackend;
    use mm3a_core::{PreferenceStore, StudioPreferences};
    use mm3a_storage::{StorageEngine, StoragePaths};
    use std::sync::atomic::Ordering;

    const CANARY: &str = "sk-test-secret-canary-9876543210";
    let tmp_dir = unique_temp_dir("ai-l4-canary-security");
    let paths = StoragePaths::under_root(&tmp_dir);
    let storage = Arc::new(StorageEngine::open(paths.clone()).unwrap());
    FilePreferenceStore::new(paths.preferences_path())
        .save(&StudioPreferences::default())
        .unwrap();
    let secrets_path = paths.config_dir.join(AI_SECRETS_FILE_NAME);
    let mock_keyring = Arc::new(MockKeyringBackend::new());
    let keyring_dyn: Arc<dyn KeyringBackend> = mock_keyring.clone();
    let mk_req = |id| UpsertAiProfileRequest {
        id,
        name: "Canary Cloud".to_owned(),
        provider_kind: AiProviderKind::OpenAiResponses,
        base_url: "https://api.openai.com/v1".to_owned(),
        model: "gpt-5-mini".to_owned(),
        available_models: vec!["gpt-5-mini".to_owned()],
        timeout_ms: DEFAULT_AI_TIMEOUT_MS,
        api_key: Some(CANARY.to_owned()),
        clear_api_key: false,
        set_active: true,
    };

    let runtime = AiRuntimeState::new_with_keyring(
        Arc::clone(&storage),
        Arc::clone(&keyring_dyn),
        Some(secrets_path.clone()),
    );
    let saved = runtime.upsert_profile(mk_req(None)).unwrap();
    assert_eq!(
        saved.secret_storage_backend,
        AiSecretStorageBackend::OsKeyring
    );
    assert!(!secrets_path.exists());
    assert!(
        mock_keyring
            .entry_value(AI_KEYRING_SERVICE_NAME, AI_KEYRING_ACCOUNT_NAME)
            .unwrap()
            .contains(CANARY)
    );
    assert_zero_canary_on_disk(&paths, &storage, &saved, CANARY);

    let restarted = AiRuntimeState::new_with_keyring(
        Arc::clone(&storage),
        Arc::clone(&keyring_dyn),
        Some(secrets_path.clone()),
    );
    let rs = restarted.status();
    assert_eq!(rs.secret_storage_backend, AiSecretStorageBackend::OsKeyring);
    assert_eq!(rs.profiles[0].api_key_mask.as_deref(), Some("****3210"));

    mock_keyring.fail_writes.store(true, Ordering::SeqCst);
    let pid = rs.profiles[0].id.clone();
    let fallback = restarted.upsert_profile(mk_req(Some(pid.clone()))).unwrap();
    assert_eq!(
        fallback.secret_storage_backend,
        AiSecretStorageBackend::IsolatedFile
    );
    assert!(secrets_path.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&secrets_path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    assert_zero_canary_on_disk(&paths, &storage, &fallback, CANARY);

    mock_keyring.fail_writes.store(false, Ordering::SeqCst);
    assert_eq!(
        restarted
            .activate_profile(Some(&pid), None)
            .unwrap()
            .secret_storage_backend,
        AiSecretStorageBackend::OsKeyring
    );
    assert!(!secrets_path.exists());
    assert_eq!(restarted.delete_profile(&pid).unwrap().profiles.len(), 0);
    assert!(
        mock_keyring
            .entry_value(AI_KEYRING_SERVICE_NAME, AI_KEYRING_ACCOUNT_NAME)
            .is_none()
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
