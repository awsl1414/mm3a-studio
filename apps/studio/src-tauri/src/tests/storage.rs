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

#[test]
fn visual_preferences_and_minimize_to_tray_sync_cleanly() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    assert!(state.minimize_to_tray());
    assert_eq!(state.locale(), StudioLocale::ZhCn);

    let (snap1, prefs1) = state.set_minimize_to_tray(false).unwrap();
    assert!(!state.minimize_to_tray());
    assert!(!prefs1.minimize_to_tray);
    assert_eq!(snap1.revision, 2);

    let (snap2, prefs2) = state
        .set_visual_preferences(VisualPreferencesDto {
            theme: StudioTheme::VdsfOverdrive,
            locale: StudioLocale::EnUs,
            overdrive_unlocked: false,
            pure_monitor_mode: true,
            minimize_to_tray: true,
            launch_at_login: true,
            auto_reconnect_on_wake: true,
            ..VisualPreferencesDto::default()
        })
        .unwrap();
    assert_eq!(prefs2.theme, StudioTheme::VdsfOverdrive);
    assert_eq!(prefs2.locale, StudioLocale::EnUs);
    assert_eq!(state.locale(), StudioLocale::EnUs);
    assert!(prefs2.overdrive_unlocked);
    assert!(prefs2.pure_monitor_mode);
    assert!(state.minimize_to_tray());
    assert_eq!(snap2.revision, 3);
}

#[test]
fn file_preference_store_persists_locale_and_theme_across_restart() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "mm3a-studio-prefs-test-{}-{nanos}",
        std::process::id()
    ));
    let prefs_path = dir.join("preferences.json");

    {
        let store = Arc::new(FilePreferenceStore::new(prefs_path.clone()));
        let state = StudioState::with_track_and_store(FirmwareTrack::V2Full, store);
        assert_eq!(state.locale(), StudioLocale::ZhCn);

        let (_, saved) = state
            .set_visual_preferences(VisualPreferencesDto {
                theme: StudioTheme::StarlightMonitor,
                appearance_mode: mm3a_core::AppearanceMode::Dark,
                locale: StudioLocale::EnUs,
                overdrive_unlocked: false,
                pure_monitor_mode: true,
                minimize_to_tray: false,
                launch_at_login: true,
                auto_reconnect_on_wake: false,
                ambient_effect: AmbientVisualEffect::StarlightAurora,
                ambient_effect_intensity: AmbientEffectIntensity::Vivid,
                festive_easter_eggs_enabled: false,
                ..VisualPreferencesDto::default()
            })
            .unwrap();
        assert_eq!(saved.locale, StudioLocale::EnUs);
        assert_eq!(saved.theme, StudioTheme::StarlightMonitor);
        assert_eq!(saved.appearance_mode, mm3a_core::AppearanceMode::Dark);
        assert_eq!(saved.ambient_effect, AmbientVisualEffect::StarlightAurora);
        assert_eq!(
            saved.ambient_effect_intensity,
            AmbientEffectIntensity::Vivid
        );
        assert!(!saved.festive_easter_eggs_enabled);
    }

    // 模拟应用重启：新建 StudioState 挂载同一磁盘文件，应恢复 en-US 与 StarlightMonitor，而非被默认值覆盖。
    {
        let store = Arc::new(FilePreferenceStore::new(prefs_path.clone()));
        let reloaded = StudioState::with_track_and_store(FirmwareTrack::V2Full, store);
        let snap = reloaded.snapshot().unwrap();
        assert_eq!(reloaded.locale(), StudioLocale::EnUs);
        assert_eq!(snap.preferences.locale, StudioLocale::EnUs);
        assert_eq!(snap.preferences.theme, StudioTheme::StarlightMonitor);
        assert_eq!(
            snap.preferences.appearance_mode,
            mm3a_core::AppearanceMode::Dark
        );
        assert!(snap.preferences.pure_monitor_mode);
        assert!(!snap.preferences.minimize_to_tray);
        assert!(snap.preferences.launch_at_login);
        assert!(!snap.preferences.auto_reconnect_on_wake);
        assert_eq!(
            snap.preferences.ambient_effect,
            AmbientVisualEffect::StarlightAurora
        );
        assert_eq!(
            snap.preferences.ambient_effect_intensity,
            AmbientEffectIntensity::Vivid
        );
        assert!(!snap.preferences.festive_easter_eggs_enabled);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn visual_preferences_dto_defaults_locale_for_legacy_json() {
    let legacy = r#"{
        "theme": "sakura-sky",
        "overdriveUnlocked": false,
        "pureMonitorMode": true,
        "minimizeToTray": true,
        "launchAtLogin": false,
        "autoReconnectOnWake": true
    }"#;
    let parsed: VisualPreferencesDto = serde_json::from_str(legacy).unwrap();
    assert_eq!(parsed.locale, StudioLocale::ZhCn);
    assert_eq!(parsed.theme, StudioTheme::SakuraSky);
    assert_eq!(parsed.appearance_mode, mm3a_core::AppearanceMode::System);
    assert_eq!(parsed.notifications, NotificationPreferences::default());
    assert!(parsed.notifications.enabled);
    assert!(parsed.notifications.categories.care_greetings);
    assert!(!parsed.notifications.tray_minimize_hint_shown);
    assert_eq!(parsed.notifications.last_greeting_notice_key, None);
    assert_eq!(parsed.ambient_effect, AmbientVisualEffect::Off);
    assert_eq!(
        parsed.ambient_effect_intensity,
        AmbientEffectIntensity::Balanced
    );
    assert!(parsed.festive_easter_eggs_enabled);
}

#[test]
fn storage_asset_data_url_decoder_and_l1_l2_l3_isolation_contract() {
    use mm3a_core::{GlassIntensity, GlassSurfaceMode, PreferenceStore, StudioPreferences};
    use mm3a_storage::{
        BlobPurpose, ImportMode, KvNamespace, StorageEngine, StoragePaths, now_unix_ms,
    };

    use crate::commands::decode_asset_data_url_bytes;
    use crate::liquid_glass::LiquidGlassApplyRequest;
    use crate::prefs_store::{FilePreferenceStore, MAX_PREFERENCES_JSON_BYTES};

    // 1. L1 preferences.json 保持轻薄（< 3 KB）且冷启直接还原 glass_mode / glass_intensity
    let tmp_dir = unique_temp_dir("storage-l1-l2-l3");
    let paths = StoragePaths::under_root(&tmp_dir);
    let pref_store = FilePreferenceStore::new(paths.preferences_path());
    let custom_prefs = StudioPreferences {
        glass_mode: GlassSurfaceMode::Frosted,
        glass_intensity: GlassIntensity::Vivid,
        ..StudioPreferences::default()
    };
    pref_store.save(&custom_prefs).expect("save L1 prefs");
    let raw_len = std::fs::metadata(paths.preferences_path())
        .expect("stat preferences.json")
        .len();
    assert!(
        raw_len <= u64::try_from(MAX_PREFERENCES_JSON_BYTES).unwrap(),
        "L1 preferences.json 必须严格保持 < 3 KB，实际 {raw_len} B"
    );

    let loaded = pref_store.load().expect("reload L1 prefs");
    assert_eq!(loaded.glass_mode, GlassSurfaceMode::Frosted);
    assert_eq!(loaded.glass_intensity, GlassIntensity::Vivid);

    let glass_req =
        LiquidGlassApplyRequest::from_persisted_preferences_with_system_scheme(&loaded, "light");
    assert!(glass_req.enabled);
    assert_eq!(glass_req.mode, "frosted");
    assert_eq!(glass_req.intensity.as_deref(), Some("vivid"));

    // 2. L3 offline-builds 目录位于 cache_dir 下，绝不污染 config_dir
    assert!(paths.offline_builds_dir().starts_with(&paths.cache_dir));
    assert!(!paths.offline_builds_dir().starts_with(&paths.config_dir));

    // 3. Base64 Data URL 解码 + L3 blobs/ 落盘与脱敏备份往返
    let tiny_png_data_url = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let decoded_png = decode_asset_data_url_bytes(tiny_png_data_url).expect("decode png data url");
    assert_eq!(&decoded_png[..8], b"\x89PNG\r\n\x1a\n");

    let bad_url = decode_asset_data_url_bytes("data:image/png;utf8,not-base64");
    assert!(bad_url.is_err());

    let engine = StorageEngine::open(paths.clone()).expect("open storage");
    let meta = engine
        .put_blob(
            "assistant-avatar",
            BlobPurpose::AssistantAvatar,
            &decoded_png,
            now_unix_ms(),
        )
        .expect("put avatar blob");
    assert_eq!(meta.mime_type, "image/png");
    let roundtrip_url = engine
        .read_blob_data_url_by_purpose(BlobPurpose::AssistantAvatar)
        .expect("read avatar data url")
        .expect("avatar should exist");
    assert!(roundtrip_url.starts_with("data:image/png;base64,"));

    engine
        .set_kv(
            "console.volume_control_mode",
            KvNamespace::Console,
            &serde_json::json!("relative"),
            now_unix_ms(),
        )
        .expect("set kv");
    let exported = engine
        .export_bundle_json("0.1.0", "2026-12-30T12:00:00Z", None)
        .expect("export bundle");

    let target = StorageEngine::open_in_memory().expect("open target in-memory");
    let report = target
        .import_bundle_json(&exported, ImportMode::MergeKeepNewer)
        .expect("import bundle");
    assert_eq!(report.kv_entries_applied, 1);
    assert_eq!(
        target
            .get_kv("console.volume_control_mode")
            .unwrap()
            .unwrap()
            .value,
        serde_json::json!("relative")
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn storage_maintenance_state_caches_and_refreshes_report() {
    let engine = mm3a_storage::StorageEngine::open_in_memory().expect("open in-memory storage");
    let initial = engine
        .run_maintenance_now("0.1.0", false)
        .expect("initial maintenance report");
    let holder = StorageMaintenanceState::new(initial.clone());

    let read_back = holder.snapshot().expect("read initial report");
    assert_eq!(read_back, initial);
    assert!(read_back.db_integrity_ok);

    let updated = engine
        .run_maintenance_now("0.1.0", true)
        .expect("manual maintenance report");
    holder
        .update(updated.clone())
        .expect("update cached report");
    assert_eq!(holder.snapshot().expect("read updated report"), updated);
}

struct BlockingGatePreferenceStore {
    saved: std::sync::Mutex<mm3a_core::StudioPreferences>,
    save_count: std::sync::atomic::AtomicUsize,
    gate_enabled: std::sync::atomic::AtomicBool,
    entered: (std::sync::Mutex<bool>, std::sync::Condvar),
    released: (std::sync::Mutex<bool>, std::sync::Condvar),
}

impl BlockingGatePreferenceStore {
    fn new() -> Self {
        use std::sync::atomic::{AtomicBool, AtomicUsize};
        use std::sync::{Condvar, Mutex};
        Self {
            saved: Mutex::new(mm3a_core::StudioPreferences::default()),
            save_count: AtomicUsize::new(0),
            gate_enabled: AtomicBool::new(true),
            entered: (Mutex::new(false), Condvar::new()),
            released: (Mutex::new(false), Condvar::new()),
        }
    }

    fn wait_until_save_entered(&self) {
        let (lock, cvar) = &self.entered;
        let mut started = lock.lock().expect("entered lock");
        while !*started {
            started = cvar.wait(started).expect("entered wait");
        }
    }

    fn release_save(&self) {
        self.gate_enabled
            .store(false, std::sync::atomic::Ordering::Release);
        let (lock, cvar) = &self.released;
        let mut done = lock.lock().expect("released lock");
        *done = true;
        cvar.notify_all();
    }
}

impl mm3a_core::PreferenceStore for BlockingGatePreferenceStore {
    fn load(&self) -> Result<mm3a_core::StudioPreferences, mm3a_core::PreferenceError> {
        Ok(self.saved.lock().expect("saved lock").clone())
    }

    fn save(&self, prefs: &mm3a_core::StudioPreferences) -> Result<(), mm3a_core::PreferenceError> {
        use std::sync::atomic::Ordering;
        if self.gate_enabled.load(Ordering::Acquire) {
            {
                let (lock, cvar) = &self.entered;
                let mut started = lock.lock().expect("entered lock");
                *started = true;
                cvar.notify_all();
            }
            let (lock, cvar) = &self.released;
            let mut done = lock.lock().expect("released lock");
            while !*done {
                done = cvar.wait(done).expect("released wait");
            }
        }
        *self.saved.lock().expect("saved lock") = prefs.clone();
        self.save_count.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}

#[tokio::test]
async fn preference_persistence_never_holds_snapshot_lock_and_serializes_concurrent_writes() {
    use std::sync::atomic::Ordering;

    let store = Arc::new(BlockingGatePreferenceStore::new());
    let state = Arc::new(StudioState::with_preference_store(
        Arc::clone(&store) as Arc<dyn mm3a_core::PreferenceStore>
    ));

    let state_writer = Arc::clone(&state);
    let writer_task =
        tokio::spawn(async move { state_writer.set_minimize_to_tray_async(false).await });

    // 等待阻塞写盘进入 save() 后，验证 snapshot() 纯内存读绝不被阻塞。
    let store_for_wait = Arc::clone(&store);
    tokio::task::spawn_blocking(move || store_for_wait.wait_until_save_entered())
        .await
        .expect("wait entered");

    let read_started = std::time::Instant::now();
    let concurrent_snap = state
        .snapshot()
        .expect("snapshot read must succeed while save() is blocked on disk");
    assert!(
        read_started.elapsed() < std::time::Duration::from_millis(50),
        "持锁落盘回归：snapshot() 在 save() 阻塞期间被卡住 {:?}",
        read_started.elapsed()
    );
    assert!(
        concurrent_snap.preferences.minimize_to_tray,
        "磁盘写未完成前内存快照不应提前翻面"
    );

    // 放行写盘并并发再发第二次偏好写入（走三路差量合并入口），验证 pref_write_lock 串行化且无丢失更新。
    let state_second = Arc::clone(&state);
    let second_task = tokio::spawn(async move {
        let mut next_prefs = state_second.snapshot().expect("snap").preferences;
        next_prefs.pure_monitor_mode = true;
        let out = state_second
            .set_visual_preferences_with_change_async(next_prefs)
            .await?;
        let snap = state_second.snapshot()?;
        Ok::<_, crate::error::CommandError>((snap, out.preferences))
    });

    store.release_save();
    let (snap1, prefs1) = writer_task.await.expect("writer join").expect("writer ok");
    let (snap2, prefs2) = second_task.await.expect("second join").expect("second ok");

    assert!(!prefs1.minimize_to_tray);
    assert!(
        !prefs2.minimize_to_tray,
        "并发第二次偏好写入绝不能覆盖第一次刚落盘的 minimize_to_tray=false"
    );
    assert!(prefs2.pure_monitor_mode);
    assert!(snap2.revision > snap1.revision);
    assert_eq!(store.save_count.load(Ordering::Acquire), 2);
}

#[tokio::test]
async fn identical_visual_preferences_short_circuit_without_disk_write_or_revision_bump() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingPreferenceStore {
        saved: std::sync::Mutex<mm3a_core::StudioPreferences>,
        save_count: AtomicUsize,
    }

    impl mm3a_core::PreferenceStore for CountingPreferenceStore {
        fn load(&self) -> Result<mm3a_core::StudioPreferences, mm3a_core::PreferenceError> {
            Ok(self.saved.lock().expect("saved lock").clone())
        }

        fn save(
            &self,
            prefs: &mm3a_core::StudioPreferences,
        ) -> Result<(), mm3a_core::PreferenceError> {
            *self.saved.lock().expect("saved lock") = prefs.clone();
            self.save_count.fetch_add(1, Ordering::AcqRel);
            Ok(())
        }
    }

    let store = Arc::new(CountingPreferenceStore {
        saved: std::sync::Mutex::new(mm3a_core::StudioPreferences::default()),
        save_count: AtomicUsize::new(0),
    });
    let state = StudioState::with_preference_store(
        Arc::clone(&store) as Arc<dyn mm3a_core::PreferenceStore>
    );
    let initial = state.snapshot().unwrap();

    let noop = state
        .set_visual_preferences_with_change_async(initial.preferences.clone())
        .await
        .unwrap();
    assert!(!noop.changed);
    assert_eq!(state.snapshot().unwrap().revision, initial.revision);
    assert_eq!(store.save_count.load(Ordering::Acquire), 0);

    let noop_tray = state
        .set_minimize_to_tray_with_change_async(initial.preferences.minimize_to_tray)
        .await
        .unwrap();
    assert!(!noop_tray.changed);
    assert_eq!(state.snapshot().unwrap().revision, initial.revision);
    assert_eq!(store.save_count.load(Ordering::Acquire), 0);

    let mut modified = initial.preferences.clone();
    modified.theme = StudioTheme::StarlightMonitor;
    let applied = state
        .set_visual_preferences_with_change_async(modified.clone())
        .await
        .unwrap();
    assert!(applied.changed);
    let applied_rev = state.snapshot().unwrap().revision;
    assert_eq!(applied_rev, initial.revision + 1);
    assert_eq!(store.save_count.load(Ordering::Acquire), 1);

    let second_noop = state
        .set_visual_preferences_with_change_async(modified)
        .await
        .unwrap();
    assert!(!second_noop.changed);
    assert_eq!(state.snapshot().unwrap().revision, applied_rev);
    assert_eq!(store.save_count.load(Ordering::Acquire), 1);
}

#[test]
fn vu_only_snapshot_updates_emit_lightweight_channel_without_revision_bump() {
    use mm3a_protocol::StereoVuTelemetry;

    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let vu_events: Arc<std::sync::Mutex<Vec<Option<StereoVuTelemetry>>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let vu_events_cb = Arc::clone(&vu_events);
    state.set_vu_notifier(Arc::new(move |vu| {
        vu_events_cb.lock().expect("vu events lock").push(vu);
    }));

    let rev0 = state.snapshot().unwrap().revision;
    let vu_a = StereoVuTelemetry {
        left_peak: 1200,
        right_peak: 1400,
        average_peak: 1300,
        sample_rate_hz: Some(96_000),
        clipping: false,
        bt_state: None,
        bt_codec: None,
        bt_latency_ms: None,
        bt_game_mode: None,
        bt_link_count: None,
        max_peq_bands: None,
        ext_cap_bits: None,
    };
    let snap1 = state
        .apply_or_keep_snapshot(|snap| {
            snap.vu = Some(vu_a);
        })
        .unwrap();
    assert_eq!(snap1.revision, rev0, "纯 VU 变化不得递增主快照 revision");
    assert_eq!(snap1.vu, Some(vu_a));
    assert_eq!(state.snapshot().unwrap().vu, Some(vu_a));
    assert_eq!(vu_events.lock().expect("vu events").len(), 1);

    // 重复相同 VU 电平不得产生冗余推送
    let snap2 = state
        .apply_or_keep_snapshot(|snap| {
            snap.vu = Some(vu_a);
        })
        .unwrap();
    assert_eq!(snap2.revision, rev0);
    assert_eq!(vu_events.lock().expect("vu events").len(), 1);

    // 非 VU 字段变化才递增 revision
    let snap3 = state
        .apply_or_keep_snapshot(|snap| {
            snap.muted = !snap.muted;
        })
        .unwrap();
    assert_eq!(snap3.revision, rev0 + 1);
}

#[test]
fn idempotent_mutate_commands_do_not_bump_revision() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let first = state.set_mute(true).unwrap();
    let rev_after_first = first.revision;
    assert!(first.muted);

    let repeated = state.set_mute(true).unwrap();
    assert_eq!(
        repeated.revision, rev_after_first,
        "幂等重复设置相同静音态不得递增 revision"
    );

    let source_first = state.set_input_source(InputSource::Optical).unwrap();
    let rev_after_optical = source_first.revision;
    assert!(rev_after_optical > rev_after_first);

    let source_repeat = state.set_input_source(InputSource::Optical).unwrap();
    assert_eq!(
        source_repeat.revision, rev_after_optical,
        "幂等重复切换同一输入源不得递增 revision"
    );
}

#[tokio::test]
async fn rollback_launch_at_login_preserves_concurrent_theme_glass_and_locale_updates() {
    let state = StudioState::with_track(FirmwareTrack::V2Full);
    let initial = state.snapshot().unwrap().preferences;
    assert!(!initial.launch_at_login);

    // 模拟开启开机自启先写盘成功
    let mut enable_launch = initial.clone();
    enable_launch.launch_at_login = true;
    let first = state
        .set_visual_preferences_with_change_async(enable_launch)
        .await
        .unwrap();
    assert!(first.changed);
    assert!(!first.prev_launch_at_login);

    // 模拟在 autostart 系统同步期间另一并发请求改了主题、玻璃与语言
    let mut concurrent = state.snapshot().unwrap().preferences;
    concurrent.theme = StudioTheme::StarlightMonitor;
    concurrent.glass_mode = mm3a_core::GlassSurfaceMode::Frosted;
    concurrent.locale = StudioLocale::EnUs;
    let second = state
        .set_visual_preferences_with_change_async(concurrent)
        .await
        .unwrap();
    assert!(second.changed);

    // autostart 失败后窄粒度回滚 launch_at_login：必须保留并发修改的主题、玻璃与语言
    let rolled_back = state
        .rollback_launch_at_login_async(first.prev_launch_at_login)
        .await
        .unwrap();
    assert!(rolled_back.changed);
    assert!(!rolled_back.preferences.launch_at_login);
    assert_eq!(rolled_back.preferences.theme, StudioTheme::StarlightMonitor);
    assert_eq!(
        rolled_back.preferences.glass_mode,
        mm3a_core::GlassSurfaceMode::Frosted
    );
    assert_eq!(rolled_back.preferences.locale, StudioLocale::EnUs);
}
