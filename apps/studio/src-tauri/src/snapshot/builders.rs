//! `StudioState` 各类构造器与环境装配入口（与 `mod.rs` 运行期锁/守卫/存取逻辑物理分离）。

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use mm3a_community::{CredentialStore, InMemoryCredentialStore};
use mm3a_core::{InMemoryPreferenceStore, Mm3aController, PreferenceStore, StudioPreferences};
#[cfg(desktop)]
use mm3a_daemon::DaemonRpcBackend;
#[cfg(test)]
use mm3a_protocol::FirmwareTrack;

use super::{
    ConnectionPhase, PREF_HISTORY_CAPACITY, PlatformCapabilities, StudioSnapshotDto, StudioState,
    VisualPreferencesDto,
};
use crate::bridge::{CommunityBridge, default_offline_builds_dir};

#[cfg(any(debug_assertions, feature = "dev-debug"))]
const ENV_COMMUNITY_API_BASE: &str = "MM3A_COMMUNITY_API_BASE";

fn resolve_dev_community_api_base() -> Option<String> {
    #[cfg(any(debug_assertions, feature = "dev-debug"))]
    {
        super::normalize_non_empty_env(std::env::var(ENV_COMMUNITY_API_BASE).ok())
    }
    #[cfg(not(any(debug_assertions, feature = "dev-debug")))]
    {
        None
    }
}

fn initial_pref_history(prefs: &VisualPreferencesDto) -> Mutex<VecDeque<VisualPreferencesDto>> {
    let mut history = VecDeque::with_capacity(PREF_HISTORY_CAPACITY);
    history.push_back(prefs.clone());
    Mutex::new(history)
}

impl Default for StudioState {
    fn default() -> Self {
        Self::with_preference_store(Arc::new(InMemoryPreferenceStore::default()))
    }
}

impl StudioState {
    /// 保守 Fail-Closed 初始化（默认未连接设备、`Stock125`、`disconnected`）。
    pub fn with_preference_store(pref_store: Arc<dyn PreferenceStore>) -> Self {
        #[cfg(desktop)]
        {
            Self::new_with_backends(
                pref_store,
                Arc::new(InMemoryCredentialStore::new()),
                None,
                None,
                default_offline_builds_dir(None),
                cfg!(debug_assertions),
                false,
            )
        }
        #[cfg(not(desktop))]
        {
            Self::new_mobile_with_backends(
                pref_store,
                Arc::new(InMemoryCredentialStore::new()),
                None,
                default_offline_builds_dir(None),
                cfg!(debug_assertions),
                false,
            )
        }
    }

    /// 桌面端完整宿主装配入口（可显式控制是否启用进程内原生 USB HID/BLE 自动发现与热插拔挂载）。
    #[cfg(desktop)]
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_backends(
        pref_store: Arc<dyn PreferenceStore>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        daemon_backend: Option<DaemonRpcBackend>,
        offline_builds_dir: PathBuf,
        allow_preview: bool,
        enable_native_discovery: bool,
    ) -> Self {
        let initial_prefs = match pref_store.load() {
            Ok(loaded) => Some(loaded),
            Err(err) => {
                eprintln!("读取持久化应用偏好失败，使用默认偏好继续启动：{err}");
                None
            }
        };
        Self::new_with_backends_and_prefs(
            pref_store,
            initial_prefs,
            credential_store,
            controller,
            daemon_backend,
            offline_builds_dir,
            allow_preview,
            enable_native_discovery,
        )
    }

    /// 桌面端冷启动去重装配入口：直接接收外部单次读取的 `StudioPreferences`，避免冷启动重复 `pref_store.load()`。
    #[cfg(desktop)]
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_backends_and_prefs(
        pref_store: Arc<dyn PreferenceStore>,
        initial_prefs: Option<StudioPreferences>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        daemon_backend: Option<DaemonRpcBackend>,
        offline_builds_dir: PathBuf,
        allow_preview: bool,
        enable_native_discovery: bool,
    ) -> Self {
        let mut snap = StudioSnapshotDto::disconnected(PlatformCapabilities::current());
        if enable_native_discovery {
            snap.connection_phase = ConnectionPhase::Connecting;
        }
        if let Some(loaded) = initial_prefs {
            snap.preferences = VisualPreferencesDto::from_studio_preferences(&loaded);
        }
        let pref_history = initial_pref_history(&snap.preferences);
        let (discovery_pass_seq, _) = tokio::sync::watch::channel(0_u64);
        let community = match resolve_dev_community_api_base() {
            Some(api_base) => CommunityBridge::with_api_base(credential_store, Some(api_base)),
            None => CommunityBridge::new(credential_store),
        };
        Self {
            inner: Arc::new(Mutex::new(snap)),
            vu_notifier: Mutex::new(None),
            pref_store,
            pref_write_lock: tokio::sync::Mutex::new(()),
            firmware_prepare_lock: Arc::new(tokio::sync::Mutex::new(())),
            pref_revision: AtomicU64::new(0),
            pref_history,
            community,
            controller,
            daemon_backend,
            daemon_reachable: Arc::new(AtomicBool::new(false)),
            firmware_dir: offline_builds_dir.join("firmware"),
            official_probe_cache: Mutex::new(
                crate::services::official_firmware::OfficialProbeSummary::default(),
            ),
            offline_builds_dir,
            allow_preview,
            enable_native_discovery,
            discovery_lock: tokio::sync::Mutex::new(()),
            discovery_pass_seq,
            ble_scan_in_progress: AtomicBool::new(false),
            initial_discovery_completed: AtomicBool::new(!enable_native_discovery),
            active_discovery_in_flight: AtomicBool::new(false),
            main_window_visible: AtomicBool::new(true),
            popover_window_visible: AtomicBool::new(false),
            auto_reconnect_in_flight: AtomicBool::new(false),
            consecutive_ble_timeouts: AtomicU32::new(0),
            consecutive_hid_timeouts: AtomicU32::new(0),
            peq_bands_hydrated: Arc::new(AtomicBool::new(false)),
            #[cfg(desktop)]
            os_audio_sync: Arc::new(
                crate::services::device::OsAudioSyncQueue::default_for_runtime(),
            ),
            ota_in_progress: Arc::new(AtomicBool::new(false)),
            control_write_epoch: AtomicU64::new(0),
            monotonic_origin: Instant::now(),
            input_switch_grace_until_ms: AtomicU64::new(0),
            input_switch_coalescer: crate::services::device::InputSwitchCoalescer::new(),
            preview_active: Mutex::new(false),
            #[cfg(any(desktop, test))]
            debug_registers: Mutex::new(Vec::new()),
            #[cfg(any(desktop, test))]
            preview_debug_agent_armed: AtomicBool::new(false),
            #[cfg(feature = "dev-debug")]
            dev_debug: crate::dev_debug::DevDebugState::new(),
        }
    }

    /// 移动端宿主装配入口（物理不包含 `mm3a-daemon` 客户端）。
    #[cfg(not(desktop))]
    #[allow(clippy::too_many_arguments)]
    pub fn new_mobile_with_backends(
        pref_store: Arc<dyn PreferenceStore>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        offline_builds_dir: PathBuf,
        allow_preview: bool,
        enable_native_discovery: bool,
    ) -> Self {
        let initial_prefs = match pref_store.load() {
            Ok(loaded) => Some(loaded),
            Err(err) => {
                eprintln!("读取持久化应用偏好失败，使用默认偏好继续启动：{err}");
                None
            }
        };
        Self::new_mobile_with_backends_and_prefs(
            pref_store,
            initial_prefs,
            credential_store,
            controller,
            offline_builds_dir,
            allow_preview,
            enable_native_discovery,
        )
    }

    /// 移动端冷启动去重装配入口：直接消费外部已加载的 `StudioPreferences`。
    #[cfg(not(desktop))]
    #[allow(clippy::too_many_arguments)]
    pub fn new_mobile_with_backends_and_prefs(
        pref_store: Arc<dyn PreferenceStore>,
        initial_prefs: Option<StudioPreferences>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        offline_builds_dir: PathBuf,
        allow_preview: bool,
        enable_native_discovery: bool,
    ) -> Self {
        let mut snap = StudioSnapshotDto::disconnected(PlatformCapabilities::current());
        if enable_native_discovery {
            snap.connection_phase = ConnectionPhase::Connecting;
        }
        if let Some(loaded) = initial_prefs {
            snap.preferences = VisualPreferencesDto::from_studio_preferences(&loaded);
        }
        let pref_history = initial_pref_history(&snap.preferences);
        let (discovery_pass_seq, _) = tokio::sync::watch::channel(0_u64);
        let community = match resolve_dev_community_api_base() {
            Some(api_base) => CommunityBridge::with_api_base(credential_store, Some(api_base)),
            None => CommunityBridge::new(credential_store),
        };
        Self {
            inner: Arc::new(Mutex::new(snap)),
            vu_notifier: Mutex::new(None),
            pref_store,
            pref_write_lock: tokio::sync::Mutex::new(()),
            firmware_prepare_lock: Arc::new(tokio::sync::Mutex::new(())),
            pref_revision: AtomicU64::new(0),
            pref_history,
            community,
            controller,
            firmware_dir: offline_builds_dir.join("firmware"),
            official_probe_cache: Mutex::new(
                crate::services::official_firmware::OfficialProbeSummary::default(),
            ),
            offline_builds_dir,
            allow_preview,
            enable_native_discovery,
            discovery_lock: tokio::sync::Mutex::new(()),
            discovery_pass_seq,
            ble_scan_in_progress: AtomicBool::new(false),
            initial_discovery_completed: AtomicBool::new(!enable_native_discovery),
            active_discovery_in_flight: AtomicBool::new(false),
            main_window_visible: AtomicBool::new(true),
            popover_window_visible: AtomicBool::new(false),
            auto_reconnect_in_flight: AtomicBool::new(false),
            consecutive_ble_timeouts: AtomicU32::new(0),
            consecutive_hid_timeouts: AtomicU32::new(0),
            peq_bands_hydrated: Arc::new(AtomicBool::new(false)),
            #[cfg(desktop)]
            os_audio_sync: Arc::new(
                crate::services::device::OsAudioSyncQueue::default_for_runtime(),
            ),
            ota_in_progress: Arc::new(AtomicBool::new(false)),
            control_write_epoch: AtomicU64::new(0),
            monotonic_origin: Instant::now(),
            input_switch_grace_until_ms: AtomicU64::new(0),
            input_switch_coalescer: crate::services::device::InputSwitchCoalescer::new(),
            preview_active: Mutex::new(false),
            #[cfg(any(desktop, test))]
            debug_registers: Mutex::new(Vec::new()),
            #[cfg(any(desktop, test))]
            preview_debug_agent_armed: AtomicBool::new(false),
            #[cfg(feature = "dev-debug")]
            dev_debug: crate::dev_debug::DevDebugState::new(),
        }
    }

    /// 显式生产模式构造器（永久关闭开发预览开关，默认关闭宿主机物理 USB 扫描以便测试隔离）。
    #[cfg(all(desktop, test))]
    pub fn production(
        pref_store: Arc<dyn PreferenceStore>,
        credential_store: Arc<dyn CredentialStore>,
        controller: Option<Arc<Mm3aController>>,
        daemon_backend: Option<DaemonRpcBackend>,
        offline_builds_dir: PathBuf,
    ) -> Self {
        Self::new_with_backends(
            pref_store,
            credential_store,
            controller,
            daemon_backend,
            offline_builds_dir,
            false,
            false,
        )
    }

    /// 仅供单元测试使用的轨道预览构造器（显式启用开发预览态）。
    #[cfg(test)]
    pub fn with_track(track: FirmwareTrack) -> Self {
        Self::with_track_and_store(track, Arc::new(InMemoryPreferenceStore::default()))
    }

    #[cfg(test)]
    pub fn with_track_and_store(
        track: FirmwareTrack,
        pref_store: Arc<dyn PreferenceStore>,
    ) -> Self {
        let mut snap = StudioSnapshotDto::for_track(track, PlatformCapabilities::current());
        if let Ok(loaded) = pref_store.load() {
            snap.preferences = VisualPreferencesDto::from_studio_preferences(&loaded);
        }
        let pref_history = initial_pref_history(&snap.preferences);
        let (discovery_pass_seq, _) = tokio::sync::watch::channel(0_u64);
        Self {
            inner: Arc::new(Mutex::new(snap)),
            vu_notifier: Mutex::new(None),
            pref_store,
            pref_write_lock: tokio::sync::Mutex::new(()),
            firmware_prepare_lock: Arc::new(tokio::sync::Mutex::new(())),
            pref_revision: AtomicU64::new(0),
            pref_history,
            community: CommunityBridge::new(Arc::new(InMemoryCredentialStore::new())),
            controller: None,
            #[cfg(desktop)]
            daemon_backend: None,
            #[cfg(desktop)]
            daemon_reachable: Arc::new(AtomicBool::new(false)),
            offline_builds_dir: default_offline_builds_dir(None),
            firmware_dir: default_offline_builds_dir(None).join("firmware"),
            official_probe_cache: Mutex::new(
                crate::services::official_firmware::OfficialProbeSummary::default(),
            ),
            allow_preview: true,
            enable_native_discovery: false,
            discovery_lock: tokio::sync::Mutex::new(()),
            discovery_pass_seq,
            ble_scan_in_progress: AtomicBool::new(false),
            initial_discovery_completed: AtomicBool::new(true),
            active_discovery_in_flight: AtomicBool::new(false),
            main_window_visible: AtomicBool::new(true),
            popover_window_visible: AtomicBool::new(false),
            auto_reconnect_in_flight: AtomicBool::new(false),
            consecutive_ble_timeouts: AtomicU32::new(0),
            consecutive_hid_timeouts: AtomicU32::new(0),
            peq_bands_hydrated: Arc::new(AtomicBool::new(false)),
            #[cfg(desktop)]
            os_audio_sync: Arc::new(
                crate::services::device::OsAudioSyncQueue::default_for_runtime(),
            ),
            ota_in_progress: Arc::new(AtomicBool::new(false)),
            control_write_epoch: AtomicU64::new(0),
            monotonic_origin: Instant::now(),
            input_switch_grace_until_ms: AtomicU64::new(0),
            input_switch_coalescer: crate::services::device::InputSwitchCoalescer::new(),
            preview_active: Mutex::new(true),
            #[cfg(any(desktop, test))]
            debug_registers: Mutex::new(Vec::new()),
            #[cfg(any(desktop, test))]
            preview_debug_agent_armed: AtomicBool::new(false),
            #[cfg(feature = "dev-debug")]
            dev_debug: crate::dev_debug::DevDebugState::new(),
        }
    }

    #[cfg(test)]
    pub fn with_community_api_base(
        credential_store: Arc<dyn CredentialStore>,
        api_base: String,
    ) -> Self {
        let initial_snap = StudioSnapshotDto::disconnected(PlatformCapabilities::current());
        let pref_history = initial_pref_history(&initial_snap.preferences);
        let (discovery_pass_seq, _) = tokio::sync::watch::channel(0_u64);
        Self {
            inner: Arc::new(Mutex::new(initial_snap)),
            vu_notifier: Mutex::new(None),
            pref_store: Arc::new(InMemoryPreferenceStore::default()),
            pref_write_lock: tokio::sync::Mutex::new(()),
            firmware_prepare_lock: Arc::new(tokio::sync::Mutex::new(())),
            pref_revision: AtomicU64::new(0),
            pref_history,
            community: CommunityBridge::with_api_base(credential_store, Some(api_base)),
            controller: None,
            #[cfg(desktop)]
            daemon_backend: None,
            #[cfg(desktop)]
            daemon_reachable: Arc::new(AtomicBool::new(false)),
            offline_builds_dir: default_offline_builds_dir(None),
            firmware_dir: default_offline_builds_dir(None).join("firmware"),
            official_probe_cache: Mutex::new(
                crate::services::official_firmware::OfficialProbeSummary::default(),
            ),
            allow_preview: false,
            enable_native_discovery: false,
            discovery_lock: tokio::sync::Mutex::new(()),
            discovery_pass_seq,
            ble_scan_in_progress: AtomicBool::new(false),
            initial_discovery_completed: AtomicBool::new(true),
            active_discovery_in_flight: AtomicBool::new(false),
            main_window_visible: AtomicBool::new(true),
            popover_window_visible: AtomicBool::new(false),
            auto_reconnect_in_flight: AtomicBool::new(false),
            consecutive_ble_timeouts: AtomicU32::new(0),
            consecutive_hid_timeouts: AtomicU32::new(0),
            peq_bands_hydrated: Arc::new(AtomicBool::new(false)),
            #[cfg(desktop)]
            os_audio_sync: Arc::new(
                crate::services::device::OsAudioSyncQueue::default_for_runtime(),
            ),
            ota_in_progress: Arc::new(AtomicBool::new(false)),
            control_write_epoch: AtomicU64::new(0),
            monotonic_origin: Instant::now(),
            input_switch_grace_until_ms: AtomicU64::new(0),
            input_switch_coalescer: crate::services::device::InputSwitchCoalescer::new(),
            preview_active: Mutex::new(false),
            #[cfg(any(desktop, test))]
            debug_registers: Mutex::new(Vec::new()),
            #[cfg(any(desktop, test))]
            preview_debug_agent_armed: AtomicBool::new(false),
            #[cfg(feature = "dev-debug")]
            dev_debug: crate::dev_debug::DevDebugState::new(),
        }
    }
}
