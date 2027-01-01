//! 轻量状态读模型与 `StudioState` 容器聚合（`inner` 互斥锁严格仅用于纯内存读写 `< 50 µs`，严禁持锁执行任何磁盘/网络 I/O）。

pub mod model;
pub mod validators;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use mm3a_community::{CredentialStore, InMemoryCredentialStore};
use mm3a_core::{
    AppUpdatePreferences, InMemoryPreferenceStore, Mm3aController, NotificationPreferences,
    PreferenceStore, StudioLocale, StudioPreferences,
};
#[cfg(desktop)]
use mm3a_daemon::DaemonRpcBackend;
#[cfg(test)]
use mm3a_protocol::FirmwareTrack;
use mm3a_protocol::StereoVuTelemetry;
use serde_json::json;

use crate::bridge::{CommunityBridge, default_offline_builds_dir};
#[cfg(any(desktop, test))]
use crate::dto::I2cRegisterSnapshotDto;
use crate::error::CommandError;

#[cfg(test)]
pub use model::default_peq_bands;
pub use model::{
    OtaStatusDto, PlatformCapabilities, SnapshotNotifier, StudioOtaGuard, StudioSnapshotDto,
    VisualPreferencesDto, firmware_version_for_track, is_ota_phase_active,
    normalize_display_peq_bands, preset_gains, signed_balance_to_attenuation_pair,
    volume_step_to_db,
};

const ENV_DISABLE_NATIVE_DISCOVERY: &str = "MM3A_DISABLE_NATIVE_DISCOVERY";
#[cfg(any(debug_assertions, feature = "dev-debug"))]
const ENV_COMMUNITY_API_BASE: &str = "MM3A_COMMUNITY_API_BASE";

#[cfg(any(debug_assertions, feature = "dev-debug"))]
pub(crate) fn normalize_non_empty_env(raw: Option<String>) -> Option<String> {
    raw.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}

fn resolve_dev_community_api_base() -> Option<String> {
    #[cfg(any(debug_assertions, feature = "dev-debug"))]
    {
        normalize_non_empty_env(std::env::var(ENV_COMMUNITY_API_BASE).ok())
    }
    #[cfg(not(any(debug_assertions, feature = "dev-debug")))]
    {
        None
    }
}

fn is_native_discovery_disabled_by_env() -> bool {
    std::env::var(ENV_DISABLE_NATIVE_DISCOVERY).is_ok_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// 高频 VU 电平遥测独立回调（避免纯电平波动触发整包 4KB 快照广播与 `revision` 递增）。
pub type VuNotifier = Arc<dyn Fn(Option<StereoVuTelemetry>) + Send + Sync>;

fn snapshot_equal_ignoring_vu(a: &StudioSnapshotDto, b: &StudioSnapshotDto) -> bool {
    if a.vu == b.vu {
        return a == b;
    }
    let mut b_aligned = b.clone();
    b_aligned.vu = a.vu;
    *a == b_aligned
}

pub(crate) const PREF_HISTORY_CAPACITY: usize = 64;

fn initial_pref_history(prefs: &VisualPreferencesDto) -> Mutex<VecDeque<VisualPreferencesDto>> {
    let mut history = VecDeque::with_capacity(PREF_HISTORY_CAPACITY);
    history.push_back(prefs.clone());
    Mutex::new(history)
}

/// 进程内单拥有者宿主状态容器（兼顾真实硬件控制器 / 本地守护进程 / 隔离凭据存储 / 锁外偏好持久化）。
pub struct StudioState {
    pub(crate) inner: Arc<Mutex<StudioSnapshotDto>>,
    pub(crate) vu_notifier: Mutex<Option<VuNotifier>>,
    pub(crate) pref_store: Arc<dyn PreferenceStore>,
    /// 专用异步写盘串行锁：保障偏好原子写盘顺序一致，绝不持有 `inner` 快照锁跨越 `sync_all()`。
    pub(crate) pref_write_lock: tokio::sync::Mutex<()>,
    /// 跨窗口偏好单调递增版本号与有界提交历史（支持并发全量请求的三路差量合并，防丢更新）。
    pub(crate) pref_revision: AtomicU64,
    pub(crate) pref_history: Mutex<VecDeque<VisualPreferencesDto>>,
    pub(crate) community: CommunityBridge,
    pub(crate) controller: Option<Arc<Mm3aController>>,
    #[cfg(desktop)]
    pub(crate) daemon_backend: Option<DaemonRpcBackend>,
    /// 原子守护进程可达状态缓存：由后台连接循环与探测/RPC 失败路径实时维护，消除滑块热路径串行 `ping().await`。
    #[cfg(desktop)]
    pub(crate) daemon_reachable: Arc<AtomicBool>,
    pub(crate) offline_builds_dir: PathBuf,
    pub(crate) firmware_dir: PathBuf,
    /// 单飞串行锁：保护官方固件下载、校验、缓存落盘与补丁合成全程互斥。
    pub(crate) firmware_prepare_lock: Arc<tokio::sync::Mutex<()>>,
    pub(crate) official_probe_cache:
        Mutex<crate::services::official_firmware::OfficialProbeSummary>,
    pub(crate) allow_preview: bool,
    pub(crate) enable_native_discovery: bool,
    pub(crate) discovery_lock: tokio::sync::Mutex<()>,
    pub(crate) ble_scan_in_progress: AtomicBool,
    pub(crate) auto_reconnect_in_flight: AtomicBool,
    /// 纯 BLE 模式下连续 `ble_timeout` 硬超时计数器：用于防止单次固件忙超时误杀健康 BLE 连接。
    pub(crate) consecutive_ble_timeouts: AtomicU32,
    /// 当前连接代际内是否已完成真实硬件 PEQ 频段回读水合（断连/切轨后自动清零，避免高频轮询重复读取）。
    pub(crate) peq_bands_hydrated: AtomicBool,
    /// 原子 OTA 预占锁：在 `start_ble_ff15_ota` 进入校验与直连刷写全程持有，杜绝并发双刷机竞态。
    pub(crate) ota_in_progress: Arc<AtomicBool>,
    /// 硬件控制写代际计数器：每次用户写操作开始与落盘时递增，拦截异步慢回读覆盖新编辑。
    pub(crate) control_write_epoch: AtomicU64,
    pub(crate) preview_active: Mutex<bool>,
    #[cfg(any(desktop, test))]
    pub(crate) debug_registers: Mutex<Vec<I2cRegisterSnapshotDto>>,
    #[cfg(any(desktop, test))]
    pub(crate) preview_debug_agent_armed: AtomicBool,
    #[cfg(feature = "dev-debug")]
    pub(crate) dev_debug: crate::dev_debug::DevDebugState,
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
        if let Some(loaded) = initial_prefs {
            snap.preferences = VisualPreferencesDto::from_studio_preferences(&loaded);
        }
        let pref_history = initial_pref_history(&snap.preferences);
        let community = match resolve_dev_community_api_base() {
            Some(api_base) => CommunityBridge::with_api_base(credential_store, Some(api_base)),
            None => CommunityBridge::new(credential_store),
        };
        Self {
            inner: Arc::new(Mutex::new(snap)),
            vu_notifier: Mutex::new(None),
            pref_store,
            pref_write_lock: tokio::sync::Mutex::new(()),
            pref_revision: AtomicU64::new(0),
            pref_history,
            community,
            controller,
            daemon_backend,
            daemon_reachable: Arc::new(AtomicBool::new(false)),
            firmware_dir: offline_builds_dir.join("firmware"),
            firmware_prepare_lock: Arc::new(tokio::sync::Mutex::new(())),
            official_probe_cache: Mutex::new(
                crate::services::official_firmware::OfficialProbeSummary::default(),
            ),
            offline_builds_dir,
            allow_preview,
            enable_native_discovery,
            discovery_lock: tokio::sync::Mutex::new(()),
            ble_scan_in_progress: AtomicBool::new(false),
            auto_reconnect_in_flight: AtomicBool::new(false),
            consecutive_ble_timeouts: AtomicU32::new(0),
            peq_bands_hydrated: AtomicBool::new(false),
            ota_in_progress: Arc::new(AtomicBool::new(false)),
            control_write_epoch: AtomicU64::new(0),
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
        if let Some(loaded) = initial_prefs {
            snap.preferences = VisualPreferencesDto::from_studio_preferences(&loaded);
        }
        let pref_history = initial_pref_history(&snap.preferences);
        let community = match resolve_dev_community_api_base() {
            Some(api_base) => CommunityBridge::with_api_base(credential_store, Some(api_base)),
            None => CommunityBridge::new(credential_store),
        };
        Self {
            inner: Arc::new(Mutex::new(snap)),
            vu_notifier: Mutex::new(None),
            pref_store,
            pref_write_lock: tokio::sync::Mutex::new(()),
            pref_revision: AtomicU64::new(0),
            pref_history,
            community,
            controller,
            firmware_dir: offline_builds_dir.join("firmware"),
            firmware_prepare_lock: Arc::new(tokio::sync::Mutex::new(())),
            official_probe_cache: Mutex::new(
                crate::services::official_firmware::OfficialProbeSummary::default(),
            ),
            offline_builds_dir,
            allow_preview,
            enable_native_discovery,
            discovery_lock: tokio::sync::Mutex::new(()),
            ble_scan_in_progress: AtomicBool::new(false),
            auto_reconnect_in_flight: AtomicBool::new(false),
            consecutive_ble_timeouts: AtomicU32::new(0),
            peq_bands_hydrated: AtomicBool::new(false),
            ota_in_progress: Arc::new(AtomicBool::new(false)),
            control_write_epoch: AtomicU64::new(0),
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
        Self {
            inner: Arc::new(Mutex::new(snap)),
            vu_notifier: Mutex::new(None),
            pref_store,
            pref_write_lock: tokio::sync::Mutex::new(()),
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
            firmware_prepare_lock: Arc::new(tokio::sync::Mutex::new(())),
            official_probe_cache: Mutex::new(
                crate::services::official_firmware::OfficialProbeSummary::default(),
            ),
            allow_preview: true,
            enable_native_discovery: false,
            discovery_lock: tokio::sync::Mutex::new(()),
            ble_scan_in_progress: AtomicBool::new(false),
            auto_reconnect_in_flight: AtomicBool::new(false),
            consecutive_ble_timeouts: AtomicU32::new(0),
            peq_bands_hydrated: AtomicBool::new(false),
            ota_in_progress: Arc::new(AtomicBool::new(false)),
            control_write_epoch: AtomicU64::new(0),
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
        Self {
            inner: Arc::new(Mutex::new(initial_snap)),
            vu_notifier: Mutex::new(None),
            pref_store: Arc::new(InMemoryPreferenceStore::default()),
            pref_write_lock: tokio::sync::Mutex::new(()),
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
            firmware_prepare_lock: Arc::new(tokio::sync::Mutex::new(())),
            official_probe_cache: Mutex::new(
                crate::services::official_firmware::OfficialProbeSummary::default(),
            ),
            allow_preview: false,
            enable_native_discovery: false,
            discovery_lock: tokio::sync::Mutex::new(()),
            ble_scan_in_progress: AtomicBool::new(false),
            auto_reconnect_in_flight: AtomicBool::new(false),
            consecutive_ble_timeouts: AtomicU32::new(0),
            peq_bands_hydrated: AtomicBool::new(false),
            ota_in_progress: Arc::new(AtomicBool::new(false)),
            control_write_epoch: AtomicU64::new(0),
            preview_active: Mutex::new(false),
            #[cfg(any(desktop, test))]
            debug_registers: Mutex::new(Vec::new()),
            #[cfg(any(desktop, test))]
            preview_debug_agent_armed: AtomicBool::new(false),
            #[cfg(feature = "dev-debug")]
            dev_debug: crate::dev_debug::DevDebugState::new(),
        }
    }

    pub(crate) fn set_firmware_dir(&mut self, dir: PathBuf) {
        self.firmware_dir = dir;
    }

    #[cfg(test)]
    pub fn with_firmware_dir(mut self, dir: PathBuf) -> Self {
        self.firmware_dir = dir;
        self
    }

    #[allow(clippy::unused_self)]
    pub(crate) const fn has_daemon_backend(&self) -> bool {
        #[cfg(desktop)]
        {
            self.daemon_backend.is_some()
        }
        #[cfg(not(desktop))]
        {
            false
        }
    }

    #[cfg(desktop)]
    pub fn daemon_reachable_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.daemon_reachable)
    }

    #[cfg(all(desktop, test))]
    pub fn is_daemon_reachable(&self) -> bool {
        self.daemon_reachable.load(Ordering::Acquire)
    }

    #[cfg(desktop)]
    pub fn set_daemon_reachable(&self, reachable: bool) {
        self.daemon_reachable.store(reachable, Ordering::Release);
    }

    #[cfg(test)]
    pub const fn allow_preview(&self) -> bool {
        self.allow_preview
    }

    #[allow(clippy::unused_self)]
    pub(crate) fn has_dev_mock_controller(&self) -> bool {
        #[cfg(feature = "dev-debug")]
        {
            self.dev_debug.is_mock_active()
        }
        #[cfg(not(feature = "dev-debug"))]
        {
            false
        }
    }

    pub(crate) fn native_discovery_enabled(&self) -> bool {
        self.enable_native_discovery
            && !is_native_discovery_disabled_by_env()
            && !self.has_dev_mock_controller()
    }

    pub(crate) fn is_preview_active(&self) -> bool {
        self.allow_preview && self.preview_active.lock().is_ok_and(|guard| *guard)
    }

    pub(crate) fn lock(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, StudioSnapshotDto>, CommandError> {
        self.inner
            .lock()
            .map_err(|_| CommandError::internal("Studio 状态互斥锁已损坏"))
    }

    pub fn set_vu_notifier(&self, notifier: VuNotifier) {
        if let Ok(mut guard) = self.vu_notifier.lock() {
            *guard = Some(notifier);
        }
    }

    pub(crate) fn notify_vu_telemetry(&self, vu: Option<StereoVuTelemetry>) {
        let cb = self
            .vu_notifier
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(Arc::clone));
        if let Some(cb) = cb {
            cb(vu);
        }
    }

    pub(crate) fn mutate<F>(&self, mutator: F) -> Result<StudioSnapshotDto, CommandError>
    where
        F: FnOnce(&mut StudioSnapshotDto) -> Result<(), CommandError>,
    {
        let (snapshot, vu_changed) = {
            let mut guard = self.lock()?;
            let mut next = guard.clone();
            mutator(&mut next)?;
            let changed = next != *guard;
            let vu_changed = guard.vu != next.vu;
            if changed {
                next.revision = guard.revision.saturating_add(1);
                *guard = next;
            }
            (guard.clone(), vu_changed)
        };
        if vu_changed {
            self.notify_vu_telemetry(snapshot.vu);
        }
        Ok(snapshot)
    }

    /// 仅当除 `vu` 外的主快照字段存在实质变化时才递增 `revision`；
    /// 纯 VU 电平波动仅原地刷新 `guard.vu` 并经轻量通道推送，绝不触发整包 4KB 快照广播。
    pub(crate) fn apply_or_keep_snapshot<F>(
        &self,
        updater: F,
    ) -> Result<StudioSnapshotDto, CommandError>
    where
        F: FnOnce(&mut StudioSnapshotDto),
    {
        let (snapshot, vu_changed) = {
            let mut guard = self.lock()?;
            let mut next = guard.clone();
            updater(&mut next);
            let non_vu_changed = !snapshot_equal_ignoring_vu(&guard, &next);
            let vu_changed = guard.vu != next.vu;
            if non_vu_changed {
                next.revision = guard.revision.saturating_add(1);
                *guard = next;
            } else if vu_changed {
                guard.vu = next.vu;
            }
            (guard.clone(), vu_changed)
        };
        if vu_changed {
            self.notify_vu_telemetry(snapshot.vu);
        }
        Ok(snapshot)
    }

    pub(crate) fn reset_consecutive_ble_timeouts(&self) {
        self.consecutive_ble_timeouts.store(0, Ordering::Release);
    }

    pub(crate) fn is_peq_bands_hydrated(&self) -> bool {
        self.peq_bands_hydrated.load(Ordering::Acquire)
    }

    pub(crate) fn set_peq_bands_hydrated(&self, hydrated: bool) {
        self.peq_bands_hydrated.store(hydrated, Ordering::Release);
    }

    pub(crate) fn transition_disconnected_if_needed(
        &self,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.reset_consecutive_ble_timeouts();
        self.set_peq_bands_hydrated(false);
        let (snapshot, vu_cleared) = {
            let mut guard = self.lock()?;
            let mut vu_cleared = false;
            if guard.connected || guard.transport_mode != "disconnected" {
                let prefs = guard.preferences.clone();
                let ota = guard.ota.clone();
                vu_cleared = guard.vu.is_some();
                let next_rev = guard.revision.saturating_add(1);
                let mut disconnected = StudioSnapshotDto::disconnected(guard.platform.clone());
                disconnected.preferences = prefs;
                disconnected.ota = ota;
                disconnected.revision = next_rev;
                *guard = disconnected;
            }
            (guard.clone(), vu_cleared)
        };
        if vu_cleared {
            self.notify_vu_telemetry(None);
        }
        Ok(snapshot)
    }

    pub(crate) fn ensure_connected_for_local_write(
        &self,
        snap: &StudioSnapshotDto,
    ) -> Result<(), CommandError> {
        if self.is_preview_active() {
            return Ok(());
        }
        // 当存在真实硬件/守护进程/Mock 控制器后端却路由落入本地分支时，说明所有传输链路均已断开；
        // 严禁凭陈旧缓存 `snap.connected == true` 放行假写，必须 Fail-Closed 报错以立刻收敛离线态。
        let has_real_backend = self.controller.is_some()
            || self.has_daemon_backend()
            || self.has_dev_mock_controller();
        if snap.connected && !has_real_backend {
            return Ok(());
        }
        if self.has_daemon_backend() && self.controller.is_none() {
            return Err(CommandError::daemon_unavailable(
                "未连接 MM3A 硬件且本地 mm3a-daemon 守护进程不可达",
                Some(json!({ "reason": "daemon_unavailable" })),
            ));
        }
        Err(CommandError::device_not_found(
            "未检测到已连接的 MOONDROP MM3A 设备（请连接 USB-C 或 BLE 后重试）",
            Some(json!({ "reason": "no_transport" })),
        ))
    }

    pub fn snapshot(&self) -> Result<StudioSnapshotDto, CommandError> {
        Ok(self.lock()?.clone())
    }

    pub(crate) fn snapshot_revision(&self) -> u64 {
        self.inner.lock().map_or(0, |g| g.revision)
    }

    /// 处理系统休眠时的宿主快照离线收敛与三窗广播：
    /// 立即标记 `daemon_reachable = false` 并经 `transition_disconnected_if_needed()` 消除假在线僵尸态。
    #[cfg(any(desktop, test))]
    pub(crate) fn transition_state_on_sleep(
        &self,
        on_snapshot: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        #[cfg(desktop)]
        self.set_daemon_reachable(false);
        let snap = self.transition_disconnected_if_needed()?;
        if let Some(cb) = on_snapshot {
            cb(&snap);
        }
        Ok(snap)
    }

    /// 处理系统唤醒后的统一轻态对账与三窗强制广播：
    /// 即使 `auto_reconnect == false`（不触发主动 BLE 扫描），也必须执行一次链路上报对账并强制推送权威快照。
    #[cfg(any(desktop, test))]
    pub(crate) async fn reconcile_state_on_wake(
        &self,
        auto_reconnect: bool,
        on_snapshot: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let snap = self
            .refresh_snapshot_with_ble_scan(auto_reconnect)
            .await
            .or_else(|_| self.snapshot())?;
        if let Some(cb) = on_snapshot {
            cb(&snap);
        }
        Ok(snap)
    }

    pub(crate) fn try_acquire_auto_reconnect(&self) -> bool {
        self.auto_reconnect_in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    pub(crate) fn release_auto_reconnect(&self) {
        self.auto_reconnect_in_flight
            .store(false, Ordering::Release);
    }

    /// 当前是否处于 BLE `FF15` OTA 活动阶段（握手/流式传输/≥5 s 蓝灯防死机保连期或原子预占锁持有期）。
    pub fn is_ota_active(&self) -> bool {
        self.ota_in_progress.load(Ordering::Acquire)
            || self
                .inner
                .lock()
                .is_ok_and(|g| is_ota_phase_active(&g.ota.phase))
    }

    /// 统一 OTA 强互斥守卫：刷机及保连期间拦截一切硬件控制写操作并返回 `OTA_IN_PROGRESS_BLOCKED`。
    pub(crate) fn ensure_not_ota_active(&self, action: &'static str) -> Result<(), CommandError> {
        if self.is_ota_active() {
            return Err(CommandError::ota_in_progress_blocked(action));
        }
        Ok(())
    }

    /// 原子获取进程内 OTA 预占锁（RAII `StudioOtaGuard` 负责在提前退出/取消/异常时释放并回滚未进入终态的阶段）。
    pub(crate) fn try_acquire_ota_guard(&self) -> Result<StudioOtaGuard, CommandError> {
        if self
            .ota_in_progress
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(CommandError::ota_in_progress_blocked("start_ble_ff15_ota"));
        }
        let previous_ota = {
            let Ok(guard) = self.inner.lock() else {
                self.ota_in_progress.store(false, Ordering::Release);
                return Err(CommandError::internal("宿主状态锁已损坏"));
            };
            if is_ota_phase_active(&guard.ota.phase) {
                drop(guard);
                self.ota_in_progress.store(false, Ordering::Release);
                return Err(CommandError::ota_in_progress_blocked("start_ble_ff15_ota"));
            }
            guard.ota.clone()
        };
        Ok(StudioOtaGuard {
            flag: Arc::clone(&self.ota_in_progress),
            inner: Arc::clone(&self.inner),
            previous_ota,
            notifier: None,
            rollback_on_drop: true,
        })
    }

    pub(crate) fn control_write_epoch(&self) -> u64 {
        self.control_write_epoch.load(Ordering::Acquire)
    }

    pub(crate) fn bump_control_write_epoch(&self) -> u64 {
        self.control_write_epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// 语义别名：供应用自升级安全门禁（ADR-005）查询当前是否正在执行 BLE `FF15` OTA。
    pub fn is_ota_in_progress(&self) -> bool {
        self.is_ota_active()
    }

    pub fn app_update_preferences(&self) -> AppUpdatePreferences {
        self.inner.lock().map_or_else(
            |_| AppUpdatePreferences::default(),
            |g| g.preferences.app_update.clone(),
        )
    }

    #[cfg(any(desktop, test))]
    pub fn ota_status(&self) -> OtaStatusDto {
        self.inner.lock().map_or_default(|g| g.ota.clone())
    }

    #[cfg(test)]
    pub fn set_ota_phase_for_test(&self, phase: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            phase.clone_into(&mut guard.ota.phase);
            guard.revision = guard.revision.saturating_add(1);
        }
    }

    #[cfg(desktop)]
    pub fn minimize_to_tray(&self) -> bool {
        self.inner
            .lock()
            .map_or(true, |g| g.preferences.minimize_to_tray)
    }

    pub fn auto_reconnect_on_wake(&self) -> bool {
        self.inner
            .lock()
            .map_or(true, |g| g.preferences.auto_reconnect_on_wake)
    }

    pub fn locale(&self) -> StudioLocale {
        self.inner
            .lock()
            .map_or(StudioLocale::ZhCn, |g| g.preferences.locale)
    }

    #[cfg(desktop)]
    pub fn popover_pinned(&self) -> bool {
        self.inner
            .lock()
            .map_or(true, |g| g.preferences.popover_pinned)
    }

    #[cfg(desktop)]
    pub fn popover_auto_hide_on_blur(&self) -> bool {
        self.inner
            .lock()
            .is_ok_and(|g| g.preferences.popover_auto_hide_on_blur)
    }

    pub fn notification_preferences(&self) -> NotificationPreferences {
        self.inner.lock().map_or_else(
            |_| NotificationPreferences::default(),
            |g| g.preferences.notifications.clone(),
        )
    }

    /// 供冷启动延迟后台任务预热社区凭据缓存。
    pub async fn warm_up_community_session(&self) {
        self.community.warm_up_session().await;
    }
}
