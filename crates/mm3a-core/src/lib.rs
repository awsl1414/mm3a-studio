//! 统一双轨单拥有者 MM3A 控制器：
//! 集成对象安全动态传输句柄、代际围栏、Fail-Closed 身份门控、纯 BLE 能力探测、
//! SPI NOR Flash 磨损硬防护、安全 `PEQ` 闪避恢复与异步 `BLE FF15 OTA` 驱动。

pub mod automation;
pub mod commands;
pub mod debug_guard;
pub mod discovery;
pub mod error;
pub mod ota;
pub mod prefs;
pub mod probe;
pub mod session;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use mm3a_protocol::constants::HID_REPORT_LEN;
use mm3a_protocol::{
    AutoEqOptions, AutoEqSolution, BootConfig, DebugAgentStatus, DebugCommand, DebugRingLog,
    DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, FrPoint, InputSource, LedConfig,
    MuteAction, PeqBand, PersistenceMode, StereoVuTelemetry, TargetCurveProfile, VolumeCommand,
};
use mm3a_transport::{ActivationFence, BleTransport, HidTransport, TransportError};
use tokio::sync::watch;

pub use automation::{
    AutomationContext, AutomationEngine, DEFAULT_RULE_COOLDOWN_MS, SceneAction, SceneRule,
    apply_scene_action,
};
pub use commands::{ClearBtPairConfirmation, ImportedApoPeq, PreGainWritePurpose};
pub use debug_guard::{
    ACM8625S_ADDR_MASTER_RIGHT, ACM8625S_ADDR_SLAVE_LEFT, AcmI2cReadRequest, AcmI2cReadResult,
    AcmI2cWriteRequest, AcmI2cWriteResult, RamSnapshotEntry, RamSnapshotRegion, RamSnapshotResult,
    is_allowed_acm_addr, validate_acm_i2c_read, validate_acm_i2c_write,
    validate_acm_i2c_write_request,
};
pub use discovery::{
    DeviceDiscoverySource, DiscoveredDeviceInfo, DiscoveredTransports, DiscoveryEvent,
    DiscoveryTransportKind, EmptyDiscoverySource, ReconnectCoordinator, ReconnectOutcome,
    ReconnectPolicy,
};
pub use error::CoreError;
pub use ota::{
    OtaConfig, OtaError, OtaPreFlightContext, OtaProgress, OtaReceipt, OtaReport, OtaState,
    run_ble_ota, run_ble_ota_with_progress, validate_ota_preflight,
};
pub use prefs::{
    AmbientEffectIntensity, AmbientVisualEffect, AppUpdatePreferences, AppearanceMode,
    CustomThemeDefinition, CustomThemeTokens, CustomThemeVariants, GlassIntensity,
    GlassSurfaceMode, InMemoryPreferenceStore, NotificationCategoryPreferences,
    NotificationPreferences, PreferenceError, PreferenceStore, StudioLocale, StudioPreferences,
    StudioTheme, ThemeBaseScheme, default_include_prereleases_for_version,
    derive_complementary_custom_tokens, is_valid_hex_color,
};
pub use session::{ControllerTiming, STOCK_PRE_GAIN_MIN_INTERVAL_MS, SessionGeneration};

use crate::session::SessionManager;

/// 最近一次探测到的只读设备身份元数据（随传输句柄热插拔清空）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ProbedDeviceMeta {
    model_name: Option<String>,
    firmware_version: Option<String>,
}

/// 非泛型、单拥有者串行调度的统一双轨 MM3A 硬件控制器。
///
/// 持有 `Option<Arc<dyn HidTransport>>` 与 `Option<Arc<dyn BleTransport>>`，支持运行时热插拔替换，
/// 并通过异步互斥锁确保所有 USB HID / BLE GAIA / OTA 事务严格串行执行。
pub struct Mm3aController {
    session: SessionManager,
    timing: ControllerTiming,
    capabilities: Mutex<DeviceCapabilities>,
    probed_meta: Mutex<ProbedDeviceMeta>,
    /// 热插拔挂载或传输拓扑变更后置位，提示守护进程尽快复探真实固件轨道。
    capabilities_stale: AtomicBool,
    /// 本控制器实例最近一次成功执行输入源切换的 Unix 毫秒时间戳（用于实例级切源静默保护窗，零跨测试污染）。
    last_input_switch_ms: AtomicU64,
}

impl std::fmt::Debug for Mm3aController {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let meta = self
            .probed_meta
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        f.debug_struct("Mm3aController")
            .field("generation", &self.session.current_bound_generation())
            .field("timing", &self.timing)
            .field("capabilities", &self.capabilities())
            .field("probed_meta", &meta)
            .field("capabilities_stale", &self.needs_capability_probe())
            .field(
                "last_input_switch_ms",
                &self.last_input_switch_ms.load(Ordering::Acquire),
            )
            .finish()
    }
}

impl Mm3aController {
    /// 创建控制器并保守默认假定为 `FirmwareTrack::Stock125`，直到 [`Self::probe_capabilities`] 证实 v2 能力。
    pub fn new(hid: Option<Arc<dyn HidTransport>>, ble: Option<Arc<dyn BleTransport>>) -> Self {
        Self::with_timing(hid, ble, ControllerTiming::default())
    }

    pub fn with_timing(
        hid: Option<Arc<dyn HidTransport>>,
        ble: Option<Arc<dyn BleTransport>>,
        timing: ControllerTiming,
    ) -> Self {
        Self {
            session: SessionManager::new(hid, ble),
            timing,
            capabilities: Mutex::new(DeviceCapabilities::for_track(FirmwareTrack::Stock125)),
            probed_meta: Mutex::new(ProbedDeviceMeta::default()),
            capabilities_stale: AtomicBool::new(true),
            last_input_switch_ms: AtomicU64::new(0),
        }
    }

    pub fn fence(&self) -> &ActivationFence {
        &self.session.fence
    }

    /// 返回当前控制器绑定的活跃代际令牌。
    pub fn session_generation(&self) -> SessionGeneration {
        SessionGeneration(self.session.current_bound_generation())
    }

    /// 系统休眠或连接失效时调用：推进代际使在途旧请求立即报 `CoreError::StaleGeneration`，
    /// 并标记能力轨道失效，确保唤醒重连后重新实测硬件而不是读取休眠前缓存。
    pub fn invalidate_for_sleep(&self) -> u64 {
        self.capabilities_stale.store(true, Ordering::Release);
        self.session.fence.invalidate_for_sleep()
    }

    /// 系统唤醒或设备重连后重新激活围栏并绑定新代际。
    pub fn reactivate(&self) -> SessionGeneration {
        SessionGeneration(self.session.reactivate())
    }

    /// 显式校验调用方持有的旧代际令牌是否仍然有效。
    pub fn verify_generation(&self, gen_token: SessionGeneration) -> Result<(), CoreError> {
        self.session.verify_live(gen_token.0)
    }

    pub fn timing(&self) -> ControllerTiming {
        self.timing
    }

    pub fn capabilities(&self) -> DeviceCapabilities {
        self.capabilities
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn track(&self) -> FirmwareTrack {
        self.capabilities().track
    }

    /// 返回最近一次能力探测读取到的设备型号名称（如 `"MOONDROP MM3A"`）。
    pub fn probed_model_name(&self) -> Option<String> {
        self.probed_meta
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .model_name
            .clone()
    }

    /// 返回最近一次能力探测读取到的固件版本字符串（如 `"1.2.5"`）。
    pub fn probed_firmware_version(&self) -> Option<String> {
        self.probed_meta
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .firmware_version
            .clone()
    }

    fn clear_probed_meta(&self) {
        *self
            .probed_meta
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = ProbedDeviceMeta::default();
    }

    /// 返回最近一次热插拔或断连重连后，设备能力轨道是否尚未完成一次成功的实机探测。
    pub fn needs_capability_probe(&self) -> bool {
        self.capabilities_stale.load(Ordering::Acquire)
    }

    /// 标记当前已缓存的能力轨道失效，要求下一次显式刷新重新执行能力探测。
    pub fn mark_capabilities_stale(&self) {
        self.capabilities_stale.store(true, Ordering::Release);
    }

    /// 判断本控制器实例是否仍处于切源后的后台轮询静默保护窗内（`>= 2,000 ms`）。
    ///
    /// 离线单元测试使用 `ControllerTiming::fast_for_tests()`（`input_switch_settle_ms == 0`）时关闭保护窗，
    /// 避免阻塞测试紧接切源后的即时快照读回校验。
    pub fn is_in_input_switch_quiet_window(&self) -> bool {
        if self.timing.input_switch_settle_ms == 0 {
            return false;
        }
        let last_ms = self.last_input_switch_ms.load(Ordering::Acquire);
        if last_ms == 0 {
            return false;
        }
        session::current_unix_ms().saturating_sub(last_ms)
            < session::DEFAULT_INPUT_SWITCH_POLL_QUIET_MS
    }

    /// 发送单包轻量探活查询（`F31 op 0x07` / `F23` / `F0`），核实底层 BLE 连接是否仍可正常响应。
    pub async fn is_ble_responsive(&self) -> bool {
        if self.session.verify_current_live().is_err() {
            return false;
        }
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        if self.session.verify_current_live().is_err() {
            return false;
        }
        match commands::probe_ble_liveness_locked(&st, &caps, self.timing).await {
            Ok(alive) => alive,
            Err(err) => {
                self.evict_ble_if_disconnected(&mut st, &err);
                false
            }
        }
    }

    /// 运行时热插拔替换 USB HID 传输句柄，并重置能力矩阵为保守 `Stock125`。
    pub async fn attach_hid(&self, hid: Arc<dyn HidTransport>) {
        let mut st = self.session.state.lock().await;
        st.hid = Some(hid);
        st.multipoint_labs_enabled = false;
        st.ldac_enabled = None;
        *self
            .capabilities
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            DeviceCapabilities::for_track(FirmwareTrack::Stock125);
        self.clear_probed_meta();
        self.capabilities_stale.store(true, Ordering::Release);
    }

    pub async fn detach_hid(&self) {
        let mut st = self.session.state.lock().await;
        st.hid = None;
        self.clear_probed_meta();
        self.capabilities_stale.store(true, Ordering::Release);
    }

    /// 运行时热插拔替换 BLE 传输句柄；若当前无 USB HID，则同步将轨道重置为保守 `Stock125` 等待复探，
    /// 并在释放会话锁后显式断开被替换的旧句柄，避免底层 `CoreBluetooth` 外设残留。
    ///
    /// 当已存在已探测的 USB HID 句柄时（双链路补链），不清空已有 USB 能力矩阵与探测元数据，
    /// 避免冷启动 BLE 补链阶段反复打断并重跑相同的 USB HID 固件轨道探测。
    pub async fn attach_ble(&self, ble: Arc<dyn BleTransport>) {
        let prev = {
            let mut st = self.session.state.lock().await;
            let replaced = st.ble.replace(Arc::clone(&ble));
            st.last_ble_input_switch_at = None;
            st.last_ble_input_switch_target = None;
            st.usb_keepalive_ram_armed = false;
            st.multipoint_labs_enabled = false;
            st.ldac_enabled = None;
            if st.hid.is_none() {
                *self
                    .capabilities
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    DeviceCapabilities::for_track(FirmwareTrack::Stock125);
                self.clear_probed_meta();
                self.capabilities_stale.store(true, Ordering::Release);
            }
            self.last_input_switch_ms.store(0, Ordering::Release);
            replaced
        };
        if let Some(old_ble) = prev
            && !Arc::ptr_eq(&old_ble, &ble)
        {
            let _ = old_ble.disconnect().await;
        }
    }

    /// 卸载当前 BLE 传输句柄并释放底层连接（锁外调用 `disconnect()` 防止阻塞会话锁）。
    pub async fn detach_ble(&self) {
        let prev = {
            let mut st = self.session.state.lock().await;
            st.last_ble_input_switch_at = None;
            st.last_ble_input_switch_target = None;
            st.usb_keepalive_ram_armed = false;
            st.multipoint_labs_enabled = false;
            st.ldac_enabled = None;
            if st.hid.is_none() {
                self.clear_probed_meta();
                self.capabilities_stale.store(true, Ordering::Release);
            }
            self.last_input_switch_ms.store(0, Ordering::Release);
            st.ble.take()
        };
        if let Some(ble) = prev {
            let _ = ble.disconnect().await;
        }
    }

    fn take_disconnected_ble_locked(
        &self,
        st: &mut session::SessionState,
    ) -> Option<Arc<dyn BleTransport>> {
        if st.ble.as_ref().is_some_and(|ble| !ble.is_connected()) {
            st.last_ble_input_switch_at = None;
            st.last_ble_input_switch_target = None;
            st.usb_keepalive_ram_armed = false;
            st.multipoint_labs_enabled = false;
            st.ldac_enabled = None;
            if st.hid.is_none() {
                self.clear_probed_meta();
                self.capabilities_stale.store(true, Ordering::Release);
            }
            self.last_input_switch_ms.store(0, Ordering::Release);
            st.ble.take()
        } else {
            None
        }
    }

    fn prune_disconnected_ble_locked(&self, st: &mut session::SessionState) -> bool {
        self.take_disconnected_ble_locked(st).is_some()
    }

    /// 当控制命令遇到真实 BLE 断连时，立即从会话槽位驱逐陈旧外设句柄，防止持续向死句柄写入。
    fn evict_ble_if_disconnected(&self, st: &mut session::SessionState, err: &CoreError) {
        if matches!(err, CoreError::Transport(TransportError::Disconnected)) {
            st.ble = None;
            st.last_ble_input_switch_at = None;
            st.last_ble_input_switch_target = None;
            st.usb_keepalive_ram_armed = false;
            st.multipoint_labs_enabled = false;
            st.ldac_enabled = None;
            if st.hid.is_none() {
                self.clear_probed_meta();
                self.capabilities_stale.store(true, Ordering::Release);
            }
            self.last_input_switch_ms.store(0, Ordering::Release);
        } else {
            let _ = self.prune_disconnected_ble_locked(st);
        }
    }

    /// 清理已断开但仍滞留在会话槽位中的 BLE 传输句柄，并在锁外触发幂等 `disconnect()` 释放底层外设资源。
    pub async fn prune_disconnected_ble(&self) -> bool {
        let prev = {
            let mut st = self.session.state.lock().await;
            self.take_disconnected_ble_locked(&mut st)
        };
        if let Some(ble) = prev {
            let _ = ble.disconnect().await;
            true
        } else {
            false
        }
    }

    /// 主动断开并卸载当前 BLE 传输句柄（用于 CLI/会话优雅退出与 OTA 完成后释放系统 GATT 连接）。
    pub async fn disconnect_ble(&self) {
        self.detach_ble().await;
    }

    /// 查询当前控制器已挂载的传输连接状态 `(has_hid, has_ble)`。
    pub async fn transport_status(&self) -> (bool, bool) {
        let st = self.session.state.lock().await;
        (
            st.hid.is_some(),
            st.ble.as_ref().is_some_and(|ble| ble.is_connected()),
        )
    }

    async fn probe_capabilities_locked(
        &self,
        st: &session::SessionState,
    ) -> Result<DeviceCapabilities, CoreError> {
        let outcome = if let Some(hid) = st.hid.as_deref() {
            probe::probe_via_usb(hid, self.timing).await?
        } else if let Some(ble) = st.ble.as_deref() {
            probe::probe_via_ble(ble, self.timing).await?
        } else {
            return Err(CoreError::NoTransportConnected);
        };

        *self
            .capabilities
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = outcome.capabilities.clone();
        *self
            .probed_meta
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = ProbedDeviceMeta {
            model_name: outcome.model_name,
            firmware_version: outcome.firmware_version,
        };
        self.capabilities_stale.store(false, Ordering::Release);
        tracing::debug!(
            track = ?outcome.capabilities.track,
            max_peq_bands = outcome.capabilities.max_peq_bands,
            firmware_version = ?self.probed_firmware_version(),
            "mm3a-core 能力探测完成"
        );
        Ok(outcome.capabilities)
    }

    /// 探测当前设备固件能力轨道（支持 USB+BLE、纯 USB 与纯 BLE 三拓扑，始终执行实机探测）。
    pub async fn probe_capabilities(&self) -> Result<DeviceCapabilities, CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        self.probe_capabilities_locked(&st).await
    }

    /// 仅在当前连接代际尚未完成有效能力探测（`needs_capability_probe() == true`）时执行探测；
    /// 通过会话锁内双重检查消除冷启动并发刷新与热插拔补链触发的重复 USB HID 探测。
    pub async fn probe_capabilities_if_needed(&self) -> Result<DeviceCapabilities, CoreError> {
        self.session.verify_current_live()?;
        if !self.needs_capability_probe() {
            return Ok(self.capabilities());
        }
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        if !self.needs_capability_probe() {
            return Ok(self.capabilities());
        }
        self.probe_capabilities_locked(&st).await
    }

    /// 读取 `HID 0x26 page=0` 或 `BLE GAIA F31 op 0x07` 原子状态快照。
    pub async fn read_v2_snapshot(&self, fw_version: &str) -> Result<DeviceSnapshot, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let snap = commands::read_v2_snapshot_locked(&st, &caps, self.timing, fw_version).await?;
        if snap.usb_keepalive_enabled {
            st.usb_keepalive_ram_armed = true;
        }
        Ok(snap)
    }

    /// 按当前固件轨道能力读取全只读设备快照：
    /// - `V2Full`/`V2Debug` 走 `HID 0x26` / `GAIA F31` 原子快照；
    /// - `Stock125`/`V2Lite` 仅发送只读查询（BLE `F0`/`F5`/`F14`/`F16`/`F30` 及 `v2-lite` `F23`/`HID 0x30`）组合真实状态。
    pub async fn read_device_snapshot(
        &self,
        fallback_fw_version: &str,
    ) -> Result<DeviceSnapshot, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let fw_version = self
            .probed_firmware_version()
            .unwrap_or_else(|| fallback_fw_version.to_owned());
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        if caps.supports_hid_snapshot || caps.supports_ble_gaia_f31 {
            commands::read_v2_snapshot_locked(&st, &caps, self.timing, &fw_version).await
        } else {
            commands::read_stock_or_lite_snapshot_locked(&st, &caps, self.timing, &fw_version).await
        }
    }

    /// 读取 `HID 0x3B`（`v2.1` 含蓝牙编解码/延迟/游戏模式/连接数）、`HID 0x26 page=1` 或 `BLE F31 op 0x0A` 实时立体声 VU 遥测。
    pub async fn read_vu_telemetry(&self) -> Result<StereoVuTelemetry, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::read_vu_telemetry_locked(&st, &caps, self.timing).await
    }

    /// 读取 `HID 0x29` 开机默认输入源与标志位配置。
    pub async fn read_boot_config(&self) -> Result<BootConfig, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let cfg = commands::read_boot_config_locked(&st, &caps, self.timing).await?;
        st.usb_keepalive_ram_armed = cfg.usb_keepalive_enabled();
        Ok(cfg)
    }

    /// 写入 `v2-full` 开机默认输入源与持久化标志位（`HID 0x29` / `GAIA F31 op 0x09`）。
    pub async fn set_boot_config(
        &self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
    ) -> Result<BootConfig, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let cfg = commands::set_boot_config_locked(
            &st,
            &caps,
            self.timing,
            boot_default_source,
            flags_mask,
            flags_val,
        )
        .await?;
        st.usb_keepalive_ram_armed = cfg.usb_keepalive_enabled();
        Ok(cfg)
    }

    /// 写入 `v2-full` 开机默认输入源与标志位并显式指定持久性模式（`Temporary` / `Persistent`）。
    pub async fn set_boot_config_with_persistence(
        &self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> Result<BootConfig, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let cfg = commands::set_boot_config_with_persistence_locked(
            &st,
            &caps,
            self.timing,
            boot_default_source,
            flags_mask,
            flags_val,
            persistence,
        )
        .await?;
        st.usb_keepalive_ram_armed = cfg.usb_keepalive_enabled();
        Ok(cfg)
    }

    /// 设置提示音静音与音量（严格处理勘误 E-12 的 HID `0x2B` 与 GAIA `F14` 极性差异）。
    pub async fn set_prompt_tone(&self, muted: bool, volume: u8) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_prompt_tone_locked(&st, muted, volume).await
    }

    /// 按固件真实能力设置提示音静音与持久性模式（`v2-full+` 经 `boot_config` + 运行时通道双模式支持）。
    pub async fn set_prompt_tone_with_persistence(
        &self,
        muted: bool,
        volume: u8,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_prompt_tone_with_persistence_locked(
            &st,
            &caps,
            self.timing,
            muted,
            volume,
            persistence,
        )
        .await
    }

    /// 设置倒计时关机定时器（`HID 0x2E`）。
    pub async fn set_off_timer(&self, enabled: bool, minutes: u8) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_off_timer_locked(&st, enabled, minutes).await
    }

    /// 开关 Sony LDAC 96 kHz（`BLE GAIA F16`），受蓝牙一拖二 Labs 内存互斥护栏保护。
    pub async fn set_ldac(&self, enabled: bool) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_ldac_locked(&mut st, &caps, enabled).await
    }

    /// 立即关机（USB `HID 0x2F` 或 BLE `GAIA F24`）。
    pub async fn power_off(&self) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::power_off_locked(&st).await
    }

    /// 原厂 `HID 0x05`：清空蓝牙配对表并立即关机（勘误 E-11，仅接受显式 `ClearBtPairConfirmation::Confirmed`）。
    pub async fn clear_bt_pair_and_power_off(
        &self,
        confirm: ClearBtPairConfirmation,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::clear_bt_pair_and_power_off_locked(&st, confirm).await
    }

    /// 读取 `v2.1` 0.05 dB L/R 声道平衡衰减值（`HID 0x3D` / `GAIA F31 op 0x0F`）。
    pub async fn read_lr_balance(&self) -> Result<(f32, f32), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::read_lr_balance_locked(&st, &caps, self.timing).await
    }

    /// 设置 `v2.1` 0.05 dB L/R 声道平衡衰减（严格校验 `[-24.0, 0.0] dB`，严禁正增益）。
    pub async fn set_lr_balance(
        &self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> Result<(f32, f32), CoreError> {
        self.set_lr_balance_with_persistence(left_db, right_db, PersistenceMode::from_bool(persist))
            .await
    }

    /// 使用强类型 [`PersistenceMode`] 设置 `v2.1` 0.05 dB L/R 声道平衡衰减。
    pub async fn set_lr_balance_with_persistence(
        &self,
        left_db: f32,
        right_db: f32,
        persistence: PersistenceMode,
    ) -> Result<(f32, f32), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_lr_balance_with_persistence_locked(
            &st,
            &caps,
            self.timing,
            left_db,
            right_db,
            persistence,
        )
        .await
    }

    /// 开关 `v2.1` 一键单声道 `-3 dB` 下混（严格保持 2.5 kHz 分频 Ch2 180° 相位关系）。
    pub async fn set_mono_downmix(&self, enabled: bool) -> Result<bool, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_mono_downmix_locked(&st, &caps, self.timing, enabled).await
    }

    /// 开关 `v2.1` 蓝牙低延迟游戏模式（返回 `(enabled, latency_ms)`）。
    pub async fn set_bt_game_mode(&self, enabled: bool) -> Result<(bool, u16), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_bt_game_mode_locked(&st, &caps, self.timing, enabled).await
    }

    /// 使用强类型 [`PersistenceMode`] 开关 `v2.1` 蓝牙低延迟游戏模式。
    pub async fn set_bt_game_mode_with_persistence(
        &self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<(bool, u16), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_bt_game_mode_with_persistence_locked(
            &st,
            &caps,
            self.timing,
            enabled,
            persistence,
        )
        .await
    }

    /// 触发 `v2.1` 远程进入蓝牙配对模式（`HID 0x3C sub_op=0x02` / `GAIA F31 op 0x0C`）。
    pub async fn bt_enter_pairing(&self) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::bt_enter_pairing_locked(&st, &caps, self.timing).await
    }

    /// 触发 `v2.1` 不关机清除蓝牙配对表 PDL（`HID 0x3C sub_op=0x03` / `GAIA F31 op 0x0D`）。
    pub async fn bt_clear_pdl(&self) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::bt_clear_pdl_locked(&st, &caps, self.timing).await
    }

    /// 开关 `v2.1` 蓝牙一拖二 Labs 实验模式（强制校验风险确认与 Sony LDAC 内存保护互斥策略）。
    pub async fn set_multipoint_labs(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<(bool, bool), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_multipoint_labs_locked(
            &mut st,
            &caps,
            self.timing,
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
        )
        .await
    }

    /// 使用强类型 [`PersistenceMode`] 开关 `v2.1` 蓝牙一拖二 Labs 实验模式。
    pub async fn set_multipoint_labs_with_persistence(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
    ) -> Result<(bool, bool), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_multipoint_labs_with_persistence_locked(
            &mut st,
            &caps,
            self.timing,
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
            persistence,
        )
        .await
    }

    /// 求解房间校准安全 AutoEQ（支持 `1..=18` 段，委托 `mm3a_protocol::autoeq`，保证 `PRE_GAIN <= 0.0 dB`）。
    pub fn solve_autoeq(
        &self,
        measured: &[FrPoint],
        target: TargetCurveProfile,
        options: &AutoEqOptions,
    ) -> Result<AutoEqSolution, CoreError> {
        commands::solve_autoeq_safe(measured, target, options)
    }

    /// 按当前已探测设备能力（`8` 或 `18` 段）导入 Equalizer APO / REW 文本并钳位 `PRE_GAIN <= 0.0 dB`。
    pub fn import_apo(&self, text: &str) -> Result<ImportedApoPeq, CoreError> {
        let max_bands = usize::from(self.capabilities().max_peq_bands);
        commands::import_apo_safe_with_limit(text, max_bands)
    }

    /// 按显式段数上限（`1..=18`）导入 Equalizer APO / REW 文本并钳位 `PRE_GAIN <= 0.0 dB`。
    pub fn import_apo_with_limit(
        &self,
        text: &str,
        max_bands: usize,
    ) -> Result<ImportedApoPeq, CoreError> {
        commands::import_apo_safe_with_limit(text, max_bands)
    }

    /// 将 MM3A `1..=18` 段 PEQ 导出为 Equalizer APO / REW 兼容文本（保证 `Preamp <= 0.0 dB`）。
    pub fn export_apo(
        &self,
        bands: &[PeqBand],
        preamp_db: Option<f32>,
    ) -> Result<String, CoreError> {
        commands::export_apo_safe(bands, preamp_db)
    }

    /// 按设备真实 `capabilities.max_peq_bands` 读取全部硬件 `PEQ` 频段（USB `0x09` 或 BLE `F5 0x0A05 page=0/1`）。
    pub async fn read_all_peq_bands(&self) -> Result<Vec<PeqBand>, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::read_all_peq_bands_locked(&st, &caps, self.timing).await
    }

    /// 查询 `v2-debug` `HID 0x3E sub 0` 调试代理武装状态。
    pub async fn debug_agent_status(&self) -> Result<DebugAgentStatus, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::debug_agent_status_locked(&st, &caps, self.timing).await
    }

    /// 显式武装或解除 `v2-debug` `HID 0x3E sub 0` 调试代理。
    pub async fn debug_agent_arm(&self, armed: bool) -> Result<DebugAgentStatus, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::debug_agent_arm_locked(&st, &caps, self.timing, armed).await
    }

    /// 读取 `v2-debug` `HID 0x3E sub 1` 5 字节诊断环形日志（未武装时返回错误）。
    pub async fn debug_agent_ring_log(&self) -> Result<DebugRingLog, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::debug_agent_ring_log_locked(&st, &caps, self.timing).await
    }

    /// 通过 `v2-debug` `HID 0x3E sub 2` 读取白名单 RAM 窗口（1..=16 B，未武装或非白名单地址拒绝）。
    pub async fn debug_agent_ram_peek(&self, addr: u32, len: u8) -> Result<Vec<u8>, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::debug_agent_ram_peek_locked(&st, &caps, self.timing, addr, len).await
    }

    /// 免拆机调试台受控 `ACM8625S` I2C 读取（要求 `v2-debug` 轨道，自动经 `HID 0x3E sub 0` 武装并通过地址/范围白名单护栏）。
    pub async fn debug_acm_i2c_read(
        &self,
        req: AcmI2cReadRequest,
    ) -> Result<AcmI2cReadResult, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::debug_acm_i2c_read_locked(&st, &caps, self.timing, req).await
    }

    /// 免拆机调试台受控 `ACM8625S` I2C 写入（要求 `v2-debug` 轨道，自动经 `HID 0x3E sub 0` 武装并通过分频/相位/DRC 安全护栏）。
    pub async fn debug_acm_i2c_write(
        &self,
        req: &AcmI2cWriteRequest,
    ) -> Result<AcmI2cWriteResult, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::debug_acm_i2c_write_locked(&st, &caps, self.timing, req).await
    }

    /// 免拆机调试台只读白名单 RAM 诊断快照（要求 `v2-debug` 轨道；USB 下经 `HID 0x3E` 读取真实硬件 RAM 并附 `rawHex`）。
    pub async fn debug_ram_snapshot(
        &self,
        regions: &[RamSnapshotRegion],
    ) -> Result<RamSnapshotResult, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::debug_ram_snapshot_locked(&st, &caps, self.timing, regions).await
    }

    /// 写入 `PRE_GAIN`（`HID 0x23`），执行 ADR-002 磨损防护与写后读回对账。
    pub async fn set_pre_gain_db(
        &self,
        db: f32,
        purpose: PreGainWritePurpose,
    ) -> Result<(), CoreError> {
        self.set_pre_gain_db_with_generation(self.session_generation(), db, purpose)
            .await
    }

    /// 相对步进 `PRE_GAIN`（原厂 `1.2.5` 严守 `FLASH_PROTECTION_BLOCKED`，`v2` 零磨损且钳位 `[-128.0, 0.0] dB`）。
    pub async fn step_pre_gain_db(
        &self,
        delta_db: f32,
        purpose: PreGainWritePurpose,
    ) -> Result<f32, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::step_pre_gain_db_locked(&mut st, &caps, self.timing, delta_db, purpose).await
    }

    /// 携带显式代际令牌写入 `PRE_GAIN`，旧代际请求将被立即拦截返回 `CoreError::StaleGeneration`。
    pub async fn set_pre_gain_db_with_generation(
        &self,
        gen_token: SessionGeneration,
        db: f32,
        purpose: PreGainWritePurpose,
    ) -> Result<(), CoreError> {
        self.session.verify_live(gen_token.0)?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_live(gen_token.0)?;
        commands::set_pre_gain_db_locked(&mut st, &caps, self.timing, db, purpose).await
    }

    /// 按官方 `duckPreGainOnEqWrite` 防爆音规程写入多段 `PEQ`（自动计算防削波余量，`v2` 单次 `0x01` 提交）。
    pub async fn apply_peq_bands(
        &self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<f32, CoreError> {
        self.apply_peq_bands_with_pre_gain(bands, sample_rate_hz, None, persist)
            .await
    }

    /// 按官方防爆音规程写入多段 `PEQ` 并原子融合可选用户手动预增益（取自动余量与手动预增益的更保守值，
    /// USB 在单次 `HID 0x01` 刷盘前写入并回读对账，纯 BLE 中间帧预闪避、末帧落定最终预增益）。
    pub async fn apply_peq_bands_with_pre_gain(
        &self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        override_pre_gain_db: Option<f32>,
        persist: bool,
    ) -> Result<f32, CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        tracing::debug!(
            band_count = bands.len(),
            sample_rate_hz,
            override_pre_gain_db = ?override_pre_gain_db,
            persist,
            track = ?caps.track,
            "mm3a-core 下发多段 PEQ"
        );
        commands::apply_peq_bands_with_pre_gain_locked(
            &mut st,
            &caps,
            self.timing,
            bands,
            sample_rate_hz,
            override_pre_gain_db,
            persist,
        )
        .await
    }

    /// 切换硬件安全的左右声道反转（USB `v2` 走 `0x30` + 对账，其余走 BLE GAIA `F30` + 响应校验）。
    pub async fn set_lr_reverse(&self, reversed: bool) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_lr_reverse_locked(&st, &caps, self.timing, reversed).await
    }

    /// 使用强类型 [`PersistenceMode`] 切换硬件安全的左右声道反转。
    pub async fn set_lr_reverse_with_persistence(
        &self,
        reversed: bool,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_lr_reverse_with_persistence_locked(
            &st,
            &caps,
            self.timing,
            reversed,
            persistence,
        )
        .await
    }

    /// 切换输入源（USB 走 `HID 0x2D`，纯 BLE 走 `GAIA F23`）。
    pub async fn set_input_source(&self, source: InputSource) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        tracing::debug!(?source, track = ?caps.track, "mm3a-core 下发输入源切换");
        let res = commands::set_input_source_locked(&mut st, &caps, self.timing, source).await;
        match res {
            Ok(()) => {
                self.last_input_switch_ms
                    .store(session::current_unix_ms(), Ordering::Release);
                tracing::info!(?source, "mm3a-core 输入源切换完成");
                Ok(())
            }
            Err(err) => {
                tracing::warn!(?source, error = %err, "mm3a-core 输入源切换失败");
                self.evict_ble_if_disconnected(&mut st, &err);
                Err(err)
            }
        }
    }

    /// 切换 EQ 预设槽位。
    pub async fn set_eq_preset(&self, preset: EqPreset) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let res = commands::set_eq_preset_locked(&st, self.timing, preset).await;
        if let Err(ref err) = res {
            self.evict_ble_if_disconnected(&mut st, err);
        }
        res
    }

    /// 通过强类型 [`VolumeCommand`] 执行绝对设定、相对步进或仅静音翻转，返回更新后的 `(volume, muted)`。
    pub async fn apply_volume_command(&self, cmd: VolumeCommand) -> Result<(u8, bool), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let res = commands::apply_volume_command_locked(&st, &caps, self.timing, cmd).await;
        if let Err(ref err) = res {
            self.evict_ble_if_disconnected(&mut st, err);
        }
        res
    }

    /// 相对步进 `v2-full` 易失硬件主音量（严格校验 `delta ∈ -16..=16`，零 Flash 擦写）。
    pub async fn step_master_volume(
        &self,
        delta: i8,
        unmute_on_up: bool,
    ) -> Result<(u8, bool), CoreError> {
        self.apply_volume_command(VolumeCommand::RelativeStep {
            delta,
            unmute_on_up,
        })
        .await
    }

    /// 翻转 `v2-full` 硬件主音量静音态（零 Flash 擦写）。
    pub async fn toggle_mute(&self) -> Result<(u8, bool), CoreError> {
        self.apply_volume_command(VolumeCommand::MuteOnly(MuteAction::Toggle))
            .await
    }

    /// 调节 `v2-full` 易失硬件主音量（`0..=16`）与静音状态（零 Flash 擦写）。
    pub async fn set_master_volume(&self, volume: u8, mute: Option<bool>) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_master_volume_locked(&st, &caps, self.timing, volume, mute).await
    }

    /// 配置 `v2-full` WS2812B 调光与自定义 24-bit RGB。
    pub async fn set_led_config(&self, cfg: &LedConfig) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_led_config_locked(&st, &caps, self.timing, cfg).await
    }

    /// 使用强类型 [`PersistenceMode`] 配置 `v2-full` WS2812B LED。
    pub async fn set_led_config_with_persistence(
        &self,
        cfg: &LedConfig,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        let mut adjusted = *cfg;
        adjusted.persist = persistence.as_bool();
        self.set_led_config(&adjusted).await
    }

    /// 开关 `v2-full` 动态自动休眠。
    pub async fn set_auto_sleep(&self, enabled: bool) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_auto_sleep_locked(&st, &caps, self.timing, enabled).await
    }

    /// 使用强类型 [`PersistenceMode`] 开关 `v2-full` 动态自动休眠。
    pub async fn set_auto_sleep_with_persistence(
        &self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_auto_sleep_with_persistence_locked(
            &st,
            &caps,
            self.timing,
            enabled,
            persistence,
        )
        .await
    }

    /// 设置 `v2-full` 自动休眠超时秒数（`HID 0x2A` / `GAIA F31 op 0x02`）。
    pub async fn set_sleep_timeout(&self, timeout_sec: u16) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_sleep_timeout_locked(&st, &caps, self.timing, timeout_sec).await
    }

    /// 使用强类型 [`PersistenceMode`] 设置 `v2-full` 自动休眠超时秒数。
    pub async fn set_sleep_timeout_with_persistence(
        &self,
        timeout_sec: u16,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::set_sleep_timeout_with_persistence_locked(
            &st,
            &caps,
            self.timing,
            timeout_sec,
            persistence,
        )
        .await
    }

    /// 执行受安全门控的调试台 HID 命令（硬拒绝 `0x3A` 与未确认的 `0x05`）。
    pub async fn execute_debug_hid(
        &self,
        cmd: &DebugCommand,
    ) -> Result<Option<[u8; HID_REPORT_LEN]>, CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        commands::execute_debug_hid_locked(&st, self.timing, cmd).await
    }

    /// 通过 `BLE FF15` 执行安全固件刷写（独占单拥有者锁，支持实时 `watch` 进度）。
    pub async fn flash_fot_ble(
        &self,
        fot_bytes: &[u8],
        ctx: OtaPreFlightContext,
        cfg: &OtaConfig,
        progress_tx: Option<watch::Sender<OtaProgress>>,
    ) -> Result<OtaReport, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        // 物理 USB HID 句柄仍挂载时无条件拦截 BLE OTA，绝不盲信调用方声明的 usb_cable_disconnected。
        if st.hid.is_some() {
            return Err(OtaError::UsbCableStillConnected.into());
        }
        let ble = st
            .ble
            .as_ref()
            .map(Arc::clone)
            .ok_or(CoreError::BleNotConnected)?;
        let res = run_ble_ota_with_progress(ble, fot_bytes, ctx, cfg, progress_tx).await;
        st.usb_keepalive_ram_armed = false;
        st.last_ble_input_switch_at = None;
        st.last_ble_input_switch_target = None;
        self.capabilities_stale.store(true, Ordering::Release);
        self.last_input_switch_ms.store(0, Ordering::Release);
        if res.is_err() {
            let _ = self.prune_disconnected_ble_locked(&mut st);
        }
        Ok(res?)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use mm3a_fot::build_default_synthetic_fot;
    use mm3a_protocol::constants::{HID_REPORT_LEN, PRE_GAIN_MUTE_Q88};
    use mm3a_protocol::{FilterType, FirmwareTrack, HidCommand, InputSource, PeqBand};
    use mm3a_transport::{IdentityRejection, InMemoryMockTransport, TransportError};

    use super::*;

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn unique_receipt_path(tag: &str) -> PathBuf {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "mm3a-core-ota-receipt-{}-{tag}-{id}.json",
            std::process::id()
        ))
    }

    fn make_valid_bands() -> Vec<PeqBand> {
        let mut bands: Vec<PeqBand> = (0..8)
            .map(|i| PeqBand::flat(i, 100 * u16::from(i + 1)))
            .collect();
        bands[2] = PeqBand {
            index: 2,
            freq_hz: 1000,
            q: 1.0,
            gain_db: 4.0,
            filter_type: FilterType::Peaking,
        };
        bands
    }

    #[tokio::test]
    async fn probes_all_four_tracks_over_usb_and_pure_ble() {
        for expected in [
            FirmwareTrack::Stock125,
            FirmwareTrack::V2Lite,
            FirmwareTrack::V2Full,
            FirmwareTrack::V2Debug,
        ] {
            // USB + BLE 拓扑
            let usb_mock = Arc::new(InMemoryMockTransport::new(expected));
            let usb_ctrl = Mm3aController::with_timing(
                Some(usb_mock.clone()),
                Some(usb_mock),
                ControllerTiming::fast_for_tests(),
            );
            let usb_caps = usb_ctrl.probe_capabilities().await.unwrap();
            assert_eq!(usb_caps.track, expected);

            // 纯 BLE 拓扑（iOS / 无线模式，无 USB HID）
            let ble_mock = Arc::new(InMemoryMockTransport::new(expected));
            let ble_ctrl = Mm3aController::with_timing(
                None,
                Some(ble_mock),
                ControllerTiming::fast_for_tests(),
            );
            let ble_caps = ble_ctrl.probe_capabilities().await.unwrap();
            assert_eq!(ble_caps.track, expected);
        }
    }

    #[tokio::test]
    async fn identity_none_is_strictly_rejected_fail_closed() {
        let no_hid_id =
            Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_hid_identity(None));
        let hid_ctrl =
            Mm3aController::with_timing(Some(no_hid_id), None, ControllerTiming::fast_for_tests());
        assert!(matches!(
            hid_ctrl.probe_capabilities().await,
            Err(CoreError::Transport(TransportError::IdentityRejected(
                IdentityRejection::MissingIdentity
            )))
        ));

        let no_ble_id =
            Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_ble_identity(None));
        let ble_ctrl =
            Mm3aController::with_timing(None, Some(no_ble_id), ControllerTiming::fast_for_tests());
        assert!(matches!(
            ble_ctrl.probe_capabilities().await,
            Err(CoreError::Transport(TransportError::IdentityRejected(
                IdentityRejection::MissingIdentity
            )))
        ));
    }

    #[tokio::test]
    async fn activation_fence_blocks_stale_generation_after_sleep_and_reactivate() {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            Some(mock),
            ControllerTiming::fast_for_tests(),
        );
        let gen1 = ctrl.session_generation();
        ctrl.probe_capabilities().await.unwrap();

        // 模拟休眠：围栏失活并推进代际。
        ctrl.invalidate_for_sleep();
        assert!(matches!(
            ctrl.set_pre_gain_db(-2.0, PreGainWritePurpose::InteractiveVolume)
                .await,
            Err(CoreError::StaleGeneration { .. })
        ));

        // 唤醒后重新激活：新代际恢复正常，但旧代际 gen1 仍被拒绝。
        let gen3 = ctrl.reactivate();
        assert_ne!(gen1, gen3);
        ctrl.set_pre_gain_db(-2.0, PreGainWritePurpose::InteractiveVolume)
            .await
            .unwrap();
        assert!(matches!(
            ctrl.set_pre_gain_db_with_generation(
                gen1,
                -3.0,
                PreGainWritePurpose::InteractiveVolume
            )
            .await,
            Err(CoreError::StaleGeneration { .. })
        ));
    }

    #[tokio::test]
    async fn webhid_command_collision_returns_explicit_error_instead_of_silent_downgrade() {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let mut wrong_reply = [0_u8; HID_REPORT_LEN];
        wrong_reply[..6].copy_from_slice(&[0x4B, 0x80, 0x23, 0x02, 0x00, 0xFF]);
        // 在查询 0x26 快照时注入浏览器 WebHID 串包（返回 0x23 响应）。
        mock.inject_hid_collision(HidCommand::StatusSnapshot.as_u8(), wrong_reply);

        let ctrl =
            Mm3aController::with_timing(Some(mock), None, ControllerTiming::fast_for_tests());
        assert!(matches!(
            ctrl.probe_capabilities().await,
            Err(CoreError::HidCommandCollision {
                expected: 0x26,
                actual: 0x23
            })
        ));
    }

    #[tokio::test]
    async fn flash_wear_guard_blocks_rapid_0x23_on_stock125_and_allows_on_v2() {
        let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let stock_ctrl = Mm3aController::with_timing(
            Some(stock_mock.clone()),
            Some(stock_mock),
            ControllerTiming::fast_for_tests(),
        );
        let caps = stock_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(caps.track, FirmwareTrack::Stock125);

        assert!(matches!(
            stock_ctrl
                .set_pre_gain_db(-10.0, PreGainWritePurpose::InteractiveVolume)
                .await,
            Err(CoreError::FlashWearGuardBlocked { .. })
        ));

        stock_ctrl
            .set_pre_gain_db(-3.0, PreGainWritePurpose::PeqHeadroom)
            .await
            .unwrap();
        assert!(matches!(
            stock_ctrl
                .set_pre_gain_db(-3.5, PreGainWritePurpose::PeqHeadroom)
                .await,
            Err(CoreError::FlashWearGuardBlocked { .. })
        ));

        for track in [
            FirmwareTrack::V2Lite,
            FirmwareTrack::V2Full,
            FirmwareTrack::V2Debug,
        ] {
            let v2_mock = Arc::new(InMemoryMockTransport::new(track));
            let v2_ctrl = Mm3aController::with_timing(
                Some(v2_mock.clone()),
                Some(v2_mock),
                ControllerTiming::fast_for_tests(),
            );
            v2_ctrl.probe_capabilities().await.unwrap();
            for step in 0..8_i16 {
                v2_ctrl
                    .set_pre_gain_db(-f32::from(step), PreGainWritePurpose::InteractiveVolume)
                    .await
                    .unwrap();
            }
        }
    }

    #[tokio::test]
    async fn apply_peq_bands_validates_indices_sends_single_0x01_and_restores_on_mid_failure() {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            Some(mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();

        // 预设初始 PRE_GAIN = -2.0 dB (-120 in 1/60 dB)。
        ctrl.set_pre_gain_db(-2.0, PreGainWritePurpose::InteractiveVolume)
            .await
            .unwrap();
        assert_eq!(mock.current_pre_gain_60th(), -120);

        // 1. 重复索引必须在前置校验阶段直接拒收，不产生任何硬件写入。
        let mut dup_bands = make_valid_bands();
        dup_bands[3].index = 2;
        assert!(matches!(
            ctrl.apply_peq_bands(&dup_bands, 48_000.0, true).await,
            Err(CoreError::InvalidPeqBands { .. })
        ));

        // 2. 注入第 4 段写入失败：必须自动恢复进入前的 -2.0 dB，绝不残留 -128 dB 静音。
        mock.fail_peq_band_write(Some(4));
        let valid_bands = make_valid_bands();
        assert!(matches!(
            ctrl.apply_peq_bands(&valid_bands, 48_000.0, true).await,
            Err(CoreError::Transport(TransportError::Timeout { .. }))
        ));
        assert_eq!(mock.current_pre_gain_60th(), -120);

        // 3. 解除故障注入：正常写入并验证 v2 仅发送单次 HID 0x01（不再发多余 0x04）。
        mock.fail_peq_band_write(None);
        let log_before = mock.hid_tx_log().len();
        let headroom = ctrl
            .apply_peq_bands(&valid_bands, 48_000.0, true)
            .await
            .unwrap();
        assert!((-4.1..=-3.95).contains(&headroom));

        let tx = &mock.hid_tx_log()[log_before..];
        // V2Full 具备 18 段硬件能力：下发 8 段会自动补齐 8..=17 为 Off，彻底清除旧 18 段残留。
        // 序列：0x23 GET + 0x23 duck(-128dB) + 18×0x09 + 0x23 restore + 0x23 GET 对账 + 单次 0x01
        assert_eq!(tx.len(), 23);
        assert_eq!(tx[1][2], HidCommand::PreGain.as_u8());
        assert_eq!(i16::from_le_bytes([tx[1][4], tx[1][5]]), PRE_GAIN_MUTE_Q88);
        assert_eq!(tx[22][2], HidCommand::EqSaveFlash.as_u8());
        assert!(
            tx.iter()
                .all(|f| f[2] != HidCommand::OffsetSaveFlash.as_u8())
        );

        // 4. 完整读回 18 段并验证 8..=17 均为 Off，同时验证纯 BLE 18 段写入 + F31 op 0x10 刷盘与旧版 v2-full 降级为 8 段。
        let readback = ctrl.read_all_peq_bands().await.unwrap();
        assert_eq!(readback.len(), 18);
        assert_eq!(readback[8].filter_type, FilterType::Off);
        assert_eq!(readback[17].filter_type, FilterType::Off);

        let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ble_ctrl = Mm3aController::with_timing(
            None,
            Some(ble_mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        let ble_caps = ble_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(ble_caps.max_peq_bands, 18);
        let mut bands_18: Vec<PeqBand> = (0..18_u8)
            .map(|i| PeqBand {
                index: i,
                freq_hz: 40 + u16::from(i) * 120,
                q: 1.5,
                gain_db: if i == 17 { -2.5 } else { 0.0 },
                filter_type: FilterType::Peaking,
            })
            .collect();
        bands_18[9].gain_db = 3.0;
        let ble_pg = ble_ctrl
            .apply_peq_bands(&bands_18, 48_000.0, true)
            .await
            .unwrap();
        assert!((-3.1..=-2.4).contains(&ble_pg), "got {ble_pg}");
        assert_eq!(ble_mock.nvram_write_count(), 1);
        let ble_readback = ble_ctrl.read_all_peq_bands().await.unwrap();
        assert_eq!(ble_readback.len(), 18);
        assert!((ble_readback[9].gain_db - 3.0).abs() < 0.05);
        assert!((ble_readback[17].gain_db - (-2.5)).abs() < 0.05);

        let legacy_usb = Arc::new(
            InMemoryMockTransport::new(FirmwareTrack::V2Full).with_legacy_8band_v2full(true),
        );
        let legacy_ctrl =
            Mm3aController::with_timing(Some(legacy_usb), None, ControllerTiming::fast_for_tests());
        let legacy_caps = legacy_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(legacy_caps.track, FirmwareTrack::V2Full);
        assert_eq!(legacy_caps.max_peq_bands, 8);
        assert!(matches!(
            legacy_ctrl
                .apply_peq_bands(&bands_18, 48_000.0, false)
                .await,
            Err(CoreError::InvalidPeqBandCount {
                expected: 8,
                actual: 18
            })
        ));
    }

    #[tokio::test]
    async fn set_lr_reverse_ble_fallback_errors_on_timeout_instead_of_ok() {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        mock.set_ble_gaia_timeout(true);
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            Some(mock),
            ControllerTiming::fast_for_tests(),
        );
        // Stock125 上 HID 0x30 不可用，自动回退 BLE F30；超时必须显式报错。
        assert!(matches!(
            ctrl.set_lr_reverse(true).await,
            Err(CoreError::BleResponseTimeout { .. })
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn async_ota_enforces_preflight_receipt_fsync_watch_progress_and_uncancelable_hold() {
        let fot = build_default_synthetic_fot();
        let receipt_path = unique_receipt_path("ok");

        // 1. 校验交流供电与回执路径预检。
        let valid_cfg = OtaConfig {
            packet_pacing_ms: 0,
            ..OtaConfig::default()
        };
        assert!(matches!(
            validate_ota_preflight(
                &fot,
                &OtaPreFlightContext {
                    current_source: InputSource::Bluetooth,
                    usb_cable_disconnected: true,
                    ac_power_stable: false,
                    receipt_path: Some(receipt_path.clone()),
                },
                &valid_cfg
            ),
            Err(OtaError::AcPowerUnstable)
        ));
        assert!(matches!(
            validate_ota_preflight(
                &fot,
                &OtaPreFlightContext {
                    current_source: InputSource::Bluetooth,
                    usb_cable_disconnected: true,
                    ac_power_stable: true,
                    receipt_path: None,
                },
                &valid_cfg
            ),
            Err(OtaError::MissingReceiptPath)
        ));

        // 2. 完整异步 OTA：验证 GAIA CORE 核验、fsync 回执落盘、watch 实时进度与 >= 5 s 保连。
        let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let (tx, rx) = watch::channel(OtaProgress::default());
        let ctx = OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(receipt_path.clone()),
        };

        let report = run_ble_ota_with_progress(ble.clone(), &fot, ctx, &valid_cfg, Some(tx))
            .await
            .unwrap();
        assert_eq!(report.blocks_written, 1_674);
        assert_eq!(report.device_model, "MOONDROP MM3A");
        assert_eq!(report.final_ack_hex, "908bff");
        assert_eq!(rx.borrow().blocks_sent, 1_674);
        assert!(matches!(
            rx.borrow().state,
            OtaState::Completed {
                blocks_written: 1_674
            }
        ));
        let receipt_content = std::fs::read_to_string(&receipt_path).unwrap();
        assert!(receipt_content.contains("commit_confirmed"));
        let _ = std::fs::remove_file(&receipt_path);

        let hold = ble
            .post_commit_hold_duration()
            .expect("必须在收到 90 8B FF 之后才允许断连");
        assert!(
            hold >= Duration::from_millis(5_000),
            "期望提交后保持 >= 5000 ms，实际为 {hold:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn async_ota_post_commit_hold_guard_survives_outer_task_cancellation() {
        let fot = build_default_synthetic_fot();
        let valid_cfg = OtaConfig {
            packet_pacing_ms: 0,
            ..OtaConfig::default()
        };

        // 取消安全验证：收到 90 8B FF 进入 HoldingPostCommit 后立即取消外层任务，
        // 独立保连守卫必须继续维持连接 >= 5,000 ms 绝不提前断开。
        let cancel_receipt = unique_receipt_path("cancel");
        let cancel_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let (cancel_tx, mut cancel_rx) = watch::channel(OtaProgress::default());
        let cancel_ctx = OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(cancel_receipt.clone()),
        };

        let ble_for_task = cancel_ble.clone();
        let fot_for_task = fot.clone();
        let cfg_for_task = valid_cfg.clone();
        let outer_handle = tokio::spawn(async move {
            run_ble_ota_with_progress(
                ble_for_task,
                &fot_for_task,
                cancel_ctx,
                &cfg_for_task,
                Some(cancel_tx),
            )
            .await
        });

        // 等待进入 HoldingPostCommit 后立即 abort 外层任务。
        loop {
            cancel_rx.changed().await.unwrap();
            if matches!(cancel_rx.borrow().state, OtaState::HoldingPostCommit { .. }) {
                outer_handle.abort();
                break;
            }
        }
        let _ = outer_handle.await;

        // 推进虚拟时钟 4,500 ms：连接必须仍保持不断开！
        tokio::time::advance(Duration::from_millis(4_500)).await;
        tokio::task::yield_now().await;
        assert!(
            cancel_ble.is_connected(),
            "外层任务取消后 4.5 s 内绝不允许主动断开 BLE 连接"
        );
        assert!(cancel_ble.ble_disconnected_at().is_none());

        // 再推进 1,000 ms（累计 5.5 s >= 5.0 s）：保连期满后守卫安全收尾。
        tokio::time::advance(Duration::from_millis(1_000)).await;
        tokio::task::yield_now().await;
        let cancel_hold = cancel_ble
            .post_commit_hold_duration()
            .expect("保连期满后守卫应安全收尾");
        assert!(cancel_hold >= Duration::from_millis(5_000));
        let _ = std::fs::remove_file(&cancel_receipt);
    }

    #[tokio::test(start_paused = true)]
    async fn async_ota_handles_low_mtu_wrong_ack_seq_error_codes_and_core_model_mismatch() {
        let fot = build_default_synthetic_fot();
        let cfg = OtaConfig {
            packet_pacing_ms: 0,
            ..OtaConfig::default()
        };

        // 1. GAIA CORE 型号不匹配必须刷前拦截。
        let wrong_model_ble = Arc::new(
            InMemoryMockTransport::new(FirmwareTrack::Stock125)
                .with_device_model_name("MOONDROP littlewhite"),
        );
        let r1 = unique_receipt_path("wrong-model");
        assert!(matches!(
            run_ble_ota(
                wrong_model_ble,
                &fot,
                OtaPreFlightContext {
                    current_source: InputSource::Bluetooth,
                    usb_cable_disconnected: true,
                    ac_power_stable: true,
                    receipt_path: Some(r1.clone()),
                },
                &cfg
            )
            .await,
            Err(OtaError::CoreModelMismatch { .. })
        ));
        let _ = std::fs::remove_file(&r1);

        // 2. 低 MTU（23 -> 20 B 载荷）完整 1,674 块刷写成功。
        let low_mtu_ble =
            Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125).with_negotiated_mtu(23));
        let r2 = unique_receipt_path("low-mtu");
        let rep = run_ble_ota(
            low_mtu_ble,
            &fot,
            OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: Some(r2.clone()),
            },
            &cfg,
        )
        .await
        .unwrap();
        assert_eq!(rep.blocks_written, 1_674);
        let _ = std::fs::remove_file(&r2);

        // 3. 注入第 5 块错序 ACK 与第 3 块读回 CRC 错误（0x0B）。
        let wrong_seq_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        wrong_seq_ble.inject_ota_wrong_ack_seq(5, 0xEE);
        let r3 = unique_receipt_path("wrong-seq");
        assert!(matches!(
            run_ble_ota(
                wrong_seq_ble,
                &fot,
                OtaPreFlightContext {
                    current_source: InputSource::Bluetooth,
                    usb_cable_disconnected: true,
                    ac_power_stable: true,
                    receipt_path: Some(r3.clone()),
                },
                &cfg
            )
            .await,
            Err(OtaError::Machine(
                mm3a_fot::OtaMachineError::BlockSeqMismatch { block: 5, .. }
            ))
        ));
        let _ = std::fs::remove_file(&r3);

        let err_code_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        err_code_ble.inject_ota_block_error(3, 0x0B);
        let r4 = unique_receipt_path("err-0b");
        assert!(matches!(
            run_ble_ota(
                err_code_ble,
                &fot,
                OtaPreFlightContext {
                    current_source: InputSource::Bluetooth,
                    usb_cable_disconnected: true,
                    ac_power_stable: true,
                    receipt_path: Some(r4.clone()),
                },
                &cfg
            )
            .await,
            Err(OtaError::Machine(mm3a_fot::OtaMachineError::DeviceError {
                block: Some(3),
                code: mm3a_fot::OtaDeviceErrorCode::ReadbackCrcMismatch
            }))
        ));
        let _ = std::fs::remove_file(&r4);
    }

    #[tokio::test]
    async fn ble_only_f31_boot_config_volume_led_and_sleep_roundtrip() {
        let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::new(None, Some(ble));
        let caps = ctrl
            .probe_capabilities()
            .await
            .expect("纯 BLE v2-full 探测应成功");
        assert!(caps.supports_ble_gaia_f31);

        let boot_cfg = ctrl
            .read_boot_config()
            .await
            .expect("纯 BLE 应经 GAIA F31 op 0x08 读取开机配置");
        assert_eq!(boot_cfg.boot_default_source, None);

        ctrl.set_master_volume(11, Some(false))
            .await
            .expect("纯 BLE F31 设置主音量应成功");
        ctrl.set_led_config(&mm3a_protocol::LedConfig::from_mode(
            mm3a_protocol::LedMode::VuRhythm,
            64,
            [56, 189, 248],
            false,
        ))
        .await
        .expect("纯 BLE F31 设置 LED VU 律动应成功");
        ctrl.set_auto_sleep(true)
            .await
            .expect("纯 BLE F31 设置自动休眠应成功");

        let snap = ctrl
            .read_v2_snapshot("1.2.5-v2")
            .await
            .expect("纯 BLE F31 op 0x07 快照读回应成功");
        assert_eq!(snap.master_volume, 11);
        assert!(!snap.muted);
        assert_eq!(snap.led.mode, mm3a_protocol::LedMode::VuRhythm);
        assert!(!snap.led.custom_rgb_enabled);
        assert_eq!(snap.led.brightness, 64);
        assert_eq!((snap.led.r, snap.led.g, snap.led.b), (56, 189, 248));
        assert!(snap.sleep.auto_sleep_enabled);
    }

    #[tokio::test]
    async fn v21_commands_multipoint_ldac_mutex_and_capability_gates() {
        // 1. 原厂 Stock125 上所有 v2.1 独占命令必须返回 UnsupportedByFirmwareTrack。
        let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let stock_ctrl = Mm3aController::with_timing(
            Some(stock_mock.clone()),
            Some(stock_mock),
            ControllerTiming::fast_for_tests(),
        );
        stock_ctrl.probe_capabilities().await.unwrap();
        assert!(
            stock_ctrl
                .read_vu_telemetry()
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            stock_ctrl
                .set_lr_balance(-1.0, 0.0, true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            stock_ctrl
                .set_mono_downmix(true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            stock_ctrl
                .set_bt_game_mode(true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            stock_ctrl
                .set_multipoint_labs(true, true, true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );

        // 2. v2-full 完整 v2.1 闭环。
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            Some(mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();

        let (l, r) = ctrl.set_lr_balance(-1.5, -0.25, true).await.unwrap();
        assert!((l - (-1.5)).abs() < 1e-4);
        assert!((r - (-0.25)).abs() < 1e-4);
        assert!(ctrl.set_lr_balance(0.5, 0.0, true).await.is_err());
        assert!(ctrl.set_lr_balance(-25.0, 0.0, true).await.is_err());

        assert!(ctrl.set_mono_downmix(true).await.unwrap());
        assert_eq!(ctrl.set_bt_game_mode(true).await.unwrap(), (true, 60));

        ctrl.bt_enter_pairing().await.unwrap();
        ctrl.bt_clear_pdl().await.unwrap();
        assert_eq!(mock.bt_pairing_trigger_count(), 1);
        assert_eq!(mock.bt_pdl_clear_count(), 1);
    }

    #[tokio::test]
    async fn multipoint_labs_ldac_mutex_and_hid_0x05_confirmation_gate() {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            Some(mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();
        assert_eq!(ctrl.set_bt_game_mode(true).await.unwrap(), (true, 60));

        // 1. 蓝牙一拖二 Labs 风险确认与 LDAC 互斥护栏。
        // 未确认实验室风险必须拒绝。
        let err_unack = ctrl
            .set_multipoint_labs(true, false, true)
            .await
            .unwrap_err();
        assert!(err_unack.is_invalid_input());

        // 当前 LDAC 为开且 disable_ldac_automatically=false 必须触发互斥拒绝。
        let err_conflict = ctrl
            .set_multipoint_labs(true, true, false)
            .await
            .unwrap_err();
        assert!(err_conflict.is_multipoint_ldac_conflict());

        // 自动关闭 LDAC 并开启一拖二成功，之后遥测应反映 link_count=2、codec=AAC(2)、game_mode=true。
        assert_eq!(
            ctrl.set_multipoint_labs(true, true, true).await.unwrap(),
            (true, true)
        );
        let vu = ctrl.read_vu_telemetry().await.unwrap();
        assert_eq!(vu.bt_game_mode, Some(true));
        assert_eq!(vu.bt_latency_ms, Some(60));
        assert_eq!(vu.bt_link_count, Some(2));
        assert_eq!(vu.bt_codec, Some(2));

        // 一拖二开启期间尝试重新开启 LDAC 必须被互斥护栏拦截。
        assert!(
            ctrl.set_ldac(true)
                .await
                .unwrap_err()
                .is_multipoint_ldac_conflict()
        );

        // 关闭一拖二后允许重新开启 LDAC。
        assert_eq!(
            ctrl.set_multipoint_labs(false, false, false).await.unwrap(),
            (false, true)
        );
        ctrl.set_ldac(true).await.unwrap();

        // 4. HID 0x05 显式确认门控：未确认必拒，确认后发送精确帧 [4B, 01, 05, 01, 04]。
        let err_unconfirmed = ctrl
            .clear_bt_pair_and_power_off(ClearBtPairConfirmation::Unconfirmed)
            .await
            .unwrap_err();
        assert!(err_unconfirmed.is_dangerous_action_unconfirmed());

        let tx_before = mock.hid_tx_log().len();
        ctrl.clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
            .await
            .unwrap();
        let tx = mock.hid_tx_log();
        assert_eq!(tx.len(), tx_before + 1);
        assert_eq!(&tx[tx_before][..5], &[0x4B, 0x01, 0x05, 0x01, 0x04]);
    }

    #[tokio::test]
    async fn autoeq_apo_and_v2debug_acm_guard_enforce_safety() {
        let ctrl = Mm3aController::with_timing(None, None, ControllerTiming::fast_for_tests());

        // AutoEQ 与 APO 导入导出保证 PRE_GAIN <= 0.0 dB。
        let measured: Vec<FrPoint> = (0..16)
            .map(|i| FrPoint {
                freq_hz: 40.0 * 1.45_f64.powi(i),
                spl_db: if i == 3 { 81.0 } else { 75.0 },
            })
            .collect();
        let sol = ctrl
            .solve_autoeq(
                &measured,
                TargetCurveProfile::Monitor,
                &AutoEqOptions::default(),
            )
            .unwrap();
        assert!(sol.recommended_pre_gain_db <= 0.0);

        let apo_text = "Preamp: +6.0 dB\nFilter 1: ON PK Fc 100 Hz Gain 4.0 dB Q 2.0\n";
        let imported = ctrl.import_apo(apo_text).unwrap();
        assert_eq!(imported.original_preamp_db, Some(6.0));
        assert!(imported.safe_pre_gain_db <= 0.0);
        let exported = ctrl.export_apo(&imported.bands, Some(3.0)).unwrap();
        assert!(exported.contains("Preamp: 0.00 dB"));

        // v2-full 上调用调试台接口必须报 UnsupportedByFirmwareTrack。
        let full_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let full_ctrl = Mm3aController::with_timing(
            Some(full_mock.clone()),
            Some(full_mock),
            ControllerTiming::fast_for_tests(),
        );
        full_ctrl.probe_capabilities().await.unwrap();
        assert!(
            full_ctrl
                .debug_ram_snapshot(&[])
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );

        // v2-debug 上放行安全写入与只读 RAM 快照，拦截非法 I2C 地址与单路反相。
        let dbg_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
        let dbg_ctrl = Mm3aController::with_timing(
            Some(dbg_mock.clone()),
            Some(dbg_mock),
            ControllerTiming::fast_for_tests(),
        );
        dbg_ctrl.probe_capabilities().await.unwrap();

        let snap = dbg_ctrl
            .debug_ram_snapshot(&[RamSnapshotRegion::SysState, RamSnapshotRegion::BtTelemetry])
            .await
            .unwrap();
        assert_eq!(snap.track, FirmwareTrack::V2Debug);
        assert_eq!(snap.regions.len(), 2);

        let bad_write = AcmI2cWriteRequest {
            chip_addr: 0x58,
            page: 0x04,
            reg: 0x20,
            data: vec![0xFF, 0x4B, 0x31, 0xF8],
            acknowledge_crossover_guard: true,
        };
        assert!(
            dbg_ctrl
                .debug_acm_i2c_write(&bad_write)
                .await
                .unwrap_err()
                .is_debug_guard_violation()
        );

        let valid_write = AcmI2cWriteRequest {
            chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
            page: 0x04,
            reg: 0x7C,
            data: vec![0x00, 0x80, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00],
            acknowledge_crossover_guard: true,
        };
        let wr_res = dbg_ctrl.debug_acm_i2c_write(&valid_write).await.unwrap();
        assert_eq!(wr_res.bytes_written, 8);
        assert!(wr_res.audited);
    }

    #[tokio::test]
    async fn stock125_master_volume_and_mute_return_flash_wear_guard_blocked() {
        let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let stock_ctrl = Mm3aController::with_timing(
            Some(stock_mock.clone()),
            Some(stock_mock),
            ControllerTiming::fast_for_tests(),
        );
        stock_ctrl.probe_capabilities().await.unwrap();

        assert!(matches!(
            stock_ctrl.set_master_volume(10, None).await,
            Err(CoreError::FlashWearGuardBlocked { .. })
        ));
        assert!(matches!(
            stock_ctrl.set_master_volume(10, Some(true)).await,
            Err(CoreError::FlashWearGuardBlocked { .. })
        ));

        // v2-lite 具备 UAC FU2 且无原厂 Flash 磨损缺陷，仅缺少 HID 0x24，应报 UnsupportedByFirmwareTrack。
        let lite_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
        let lite_ctrl = Mm3aController::with_timing(
            Some(lite_mock.clone()),
            Some(lite_mock),
            ControllerTiming::fast_for_tests(),
        );
        lite_ctrl.probe_capabilities().await.unwrap();
        assert!(matches!(
            lite_ctrl.set_master_volume(10, None).await,
            Err(CoreError::UnsupportedByFirmwareTrack { .. })
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn flash_fot_ble_rejects_when_hid_attached_even_if_ctx_claims_disconnected() {
        let fot = build_default_synthetic_fot();
        let receipt_path = unique_receipt_path("usb-still-attached");
        let cfg = OtaConfig {
            packet_pacing_ms: 0,
            ..OtaConfig::default()
        };
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            Some(mock),
            ControllerTiming::fast_for_tests(),
        );

        let err = ctrl
            .flash_fot_ble(
                &fot,
                OtaPreFlightContext {
                    current_source: InputSource::Bluetooth,
                    usb_cable_disconnected: true,
                    ac_power_stable: true,
                    receipt_path: Some(receipt_path.clone()),
                },
                &cfg,
                None,
            )
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            CoreError::Ota(OtaError::UsbCableStillConnected)
        ));

        // 真正卸载 HID 句柄后，纯 BLE OTA 允许放行并成功完成。
        ctrl.detach_hid().await;
        assert_eq!(ctrl.transport_status().await, (false, true));
        let report = ctrl
            .flash_fot_ble(
                &fot,
                OtaPreFlightContext {
                    current_source: InputSource::Bluetooth,
                    usb_cable_disconnected: true,
                    ac_power_stable: true,
                    receipt_path: Some(receipt_path.clone()),
                },
                &cfg,
                None,
            )
            .await
            .unwrap();
        assert_eq!(report.blocks_written, 1_674);
        let _ = std::fs::remove_file(&receipt_path);
    }

    #[tokio::test(start_paused = true)]
    async fn async_ota_post_commit_hold_guard_executes_even_when_receipt_path_is_unwritable() {
        let fot = build_default_synthetic_fot();
        let receipt_path = unique_receipt_path("unwritable-commit");
        let cfg = OtaConfig {
            // 使用 1 ms 节流让 start_paused 虚拟时钟在块传输期间让出调度权，便于中途替换回执路径为目录。
            packet_pacing_ms: 1,
            ..OtaConfig::default()
        };
        let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let (tx, mut rx) = watch::channel(OtaProgress::default());
        let ctx = OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(receipt_path.clone()),
        };

        let ble_task = ble.clone();
        let fot_task = fot.clone();
        let ota_handle = tokio::spawn(async move {
            run_ble_ota_with_progress(ble_task, &fot_task, ctx, &cfg, Some(tx)).await
        });

        // 待 transfer_pending 回执落盘后（首个让出点位于 Authenticating 之后），将目标文件替换为同名目录，
        // 使收到 90 8B FF 后的 commit_confirmed 落盘必然失败。
        loop {
            rx.changed().await.unwrap();
            if matches!(
                rx.borrow().state,
                OtaState::ReceiptSynced
                    | OtaState::Authenticating
                    | OtaState::Handshaking
                    | OtaState::StreamingBlocks { .. }
            ) {
                let _ = std::fs::remove_file(&receipt_path);
                std::fs::create_dir(&receipt_path).unwrap();
                break;
            }
        }

        let res = ota_handle.await.unwrap();
        let _ = std::fs::remove_dir_all(&receipt_path);
        assert!(
            matches!(res, Err(OtaError::ReceiptIo { .. })),
            "回执落盘失败应显式返回 ReceiptIo，实际为 {res:?}"
        );
        let hold = ble
            .post_commit_hold_duration()
            .expect("即使回执写入失败，也必须在保连满 >= 5 s 后才断开 BLE");
        assert!(
            hold >= Duration::from_millis(5_000),
            "期望保连 >= 5000 ms，实际为 {hold:?}"
        );
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn pure_ble_v21_commands_route_via_f31_and_stock125_feature_keys_are_ascii() {
        // 1. 纯 BLE（无 HID）在 v2-full 上全部 v2.1 命令均应经 GAIA F31 op 0x0A..0x0F 无缝执行！
        let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ble_ctrl = Mm3aController::with_timing(
            None,
            Some(ble_mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ble_ctrl.probe_capabilities().await.unwrap();

        let vu = ble_ctrl.read_vu_telemetry().await.unwrap();
        assert_eq!(vu.sample_rate_hz, Some(96_000));
        assert_eq!(vu.bt_codec, Some(5));

        let (l, r) = ble_ctrl
            .set_lr_balance_with_persistence(-1.5, -0.5, PersistenceMode::Persistent)
            .await
            .unwrap();
        assert!((l - (-1.5)).abs() < 1e-4);
        assert!((r - (-0.5)).abs() < 1e-4);
        assert_eq!(ble_ctrl.read_lr_balance().await.unwrap(), (l, r));

        assert!(ble_ctrl.set_mono_downmix(true).await.unwrap());
        let (gm_on, lat_ms) = ble_ctrl
            .set_bt_game_mode_with_persistence(true, PersistenceMode::Temporary)
            .await
            .unwrap();
        assert!(gm_on);
        assert_eq!(lat_ms, 60);

        // 非蓝牙背景态（当前为 USB）下，Guard v2 必须拒绝 F31 op 0x0C/0x0D/0x0E（ATT 0x08）
        let pair_bg_err = ble_ctrl.bt_enter_pairing().await.unwrap_err();
        assert!(pair_bg_err.is_ble_guard_non_bt_rejected());
        let pdl_bg_err = ble_ctrl.bt_clear_pdl().await.unwrap_err();
        assert!(pdl_bg_err.is_ble_guard_non_bt_rejected());
        let mp_bg_err = ble_ctrl
            .set_multipoint_labs_with_persistence(true, true, false, PersistenceMode::Persistent)
            .await
            .unwrap_err();
        assert!(mp_bg_err.is_ble_guard_non_bt_rejected());

        // 切回蓝牙输入源后，F31 op 0x0C/0x0D/0x0E 全部放行
        ble_ctrl
            .set_input_source(InputSource::Bluetooth)
            .await
            .unwrap();
        ble_ctrl.bt_enter_pairing().await.unwrap();
        ble_ctrl.bt_clear_pdl().await.unwrap();
        assert_eq!(ble_mock.bt_pairing_trigger_count(), 1);
        assert_eq!(ble_mock.bt_pdl_clear_count(), 1);

        let (mp_on, ldac_off) = ble_ctrl
            .set_multipoint_labs_with_persistence(true, true, true, PersistenceMode::Persistent)
            .await
            .unwrap();
        assert!(mp_on);
        assert!(ldac_off);

        // 2. Stock125 上所有不支持功能的 feature 键必须是稳定的 ASCII 英文机器键（不含任何中文）。
        let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let stock_ctrl = Mm3aController::with_timing(
            Some(stock_mock.clone()),
            Some(stock_mock),
            ControllerTiming::fast_for_tests(),
        );
        stock_ctrl.probe_capabilities().await.unwrap();

        let expected_keys: Vec<(&str, CoreError)> = vec![
            (
                "input_source",
                stock_ctrl
                    .set_input_source(InputSource::Usb)
                    .await
                    .unwrap_err(),
            ),
            (
                "status_snapshot",
                stock_ctrl.read_v2_snapshot("1.2.5").await.unwrap_err(),
            ),
            (
                "vu_telemetry",
                stock_ctrl.read_vu_telemetry().await.unwrap_err(),
            ),
            (
                "boot_config",
                stock_ctrl.read_boot_config().await.unwrap_err(),
            ),
            (
                "led_rgb",
                stock_ctrl
                    .set_led_config(&LedConfig::default())
                    .await
                    .unwrap_err(),
            ),
            (
                "auto_sleep",
                stock_ctrl.set_auto_sleep(true).await.unwrap_err(),
            ),
            (
                "auto_sleep",
                stock_ctrl.set_sleep_timeout(600).await.unwrap_err(),
            ),
            (
                "lr_balance",
                stock_ctrl
                    .set_lr_balance(-1.0, 0.0, true)
                    .await
                    .unwrap_err(),
            ),
            (
                "mono_downmix",
                stock_ctrl.set_mono_downmix(true).await.unwrap_err(),
            ),
            (
                "bt_game_mode",
                stock_ctrl.set_bt_game_mode(true).await.unwrap_err(),
            ),
            (
                "bt_advanced_ctrl",
                stock_ctrl.bt_enter_pairing().await.unwrap_err(),
            ),
            (
                "bt_multipoint_labs",
                stock_ctrl
                    .set_multipoint_labs(true, true, true)
                    .await
                    .unwrap_err(),
            ),
            (
                "debug_ram_snapshot",
                stock_ctrl.debug_ram_snapshot(&[]).await.unwrap_err(),
            ),
        ];
        for (expected_key, err) in expected_keys {
            match err {
                CoreError::UnsupportedByFirmwareTrack { feature, .. } => {
                    assert_eq!(feature, expected_key);
                    assert!(
                        feature
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                        "feature 键必须是稳定 ASCII snake_case：{feature}"
                    );
                }
                other => {
                    panic!("期望 UnsupportedByFirmwareTrack({expected_key})，实际为 {other:?}")
                }
            }
        }
    }

    #[tokio::test]
    async fn apply_peq_bands_restores_prev_pre_gain_when_final_reconcile_fails() {
        use mm3a_transport::{BoxFuture, HidTransport, PhysicalDeviceIdentity};
        use std::sync::atomic::AtomicUsize;

        /// 包装 `InMemoryMockTransport`，仅令第二次 `HID 0x23 GET`（末尾余量写后对账）超时。
        struct FailSecondPreGainRead {
            inner: Arc<InMemoryMockTransport>,
            pre_gain_reads: AtomicUsize,
        }

        impl HidTransport for FailSecondPreGainRead {
            fn write_report<'a>(
                &'a self,
                frame: &'a [u8; HID_REPORT_LEN],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                Box::pin(async move {
                    if frame[1] == mm3a_protocol::constants::HID_OP_READ
                        && frame[2] == HidCommand::PreGain.as_u8()
                    {
                        let n = self.pre_gain_reads.fetch_add(1, Ordering::SeqCst);
                        if n == 2 {
                            // 第 0 次为初始 set_pre_gain 对账，第 1 次为 duck 前读取，第 2 次为末尾余量对账：吞掉该读请求触发超时。
                            return Ok(());
                        }
                    }
                    self.inner.write_report(frame).await
                })
            }

            fn read_report(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
                self.inner.read_report(timeout_ms)
            }

            fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
                HidTransport::identity(self.inner.as_ref())
            }
        }

        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let wrapped = Arc::new(FailSecondPreGainRead {
            inner: mock.clone(),
            pre_gain_reads: AtomicUsize::new(0),
        });
        let ctrl =
            Mm3aController::with_timing(Some(wrapped), None, ControllerTiming::fast_for_tests());
        ctrl.probe_capabilities().await.unwrap();

        ctrl.set_pre_gain_db(-2.0, PreGainWritePurpose::InteractiveVolume)
            .await
            .unwrap();
        assert_eq!(mock.current_pre_gain_60th(), -120);

        let bands = make_valid_bands();
        let err = ctrl
            .apply_peq_bands(&bands, 48_000.0, true)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            CoreError::Transport(TransportError::Timeout { .. })
        ));
        // 末尾 write_pre_gain_and_reconcile 失败后必须自动恢复进入前的 -2.0 dB，绝不残留 -128 dB 静音。
        assert_eq!(mock.current_pre_gain_60th(), -120);
    }

    #[tokio::test]
    async fn set_sleep_timeout_roundtrips_over_usb_hid_and_pure_ble_and_v2debug_acm_i2c_roundtrips()
    {
        // 1. USB HID 路径：set_sleep_timeout 下发 HID 0x2A 并在快照中反映真实值。
        let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
        let usb_ctrl = Mm3aController::with_timing(
            Some(usb_mock.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        usb_ctrl.probe_capabilities().await.unwrap();
        usb_ctrl.set_auto_sleep(true).await.unwrap();
        usb_ctrl.set_sleep_timeout(900).await.unwrap();
        let snap = usb_ctrl.read_v2_snapshot("1.2.5-v2-debug").await.unwrap();
        assert!(snap.sleep.auto_sleep_enabled);
        assert_eq!(snap.sleep.timeout_sec, 900);

        // 2. v2-debug ACM8625S I2C 写入 + 读回真实寄存器表往返。
        let balance_bytes = vec![0x00, 0x80, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00];
        let wr = usb_ctrl
            .debug_acm_i2c_write(&AcmI2cWriteRequest {
                chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
                page: 0x04,
                reg: 0x7C,
                data: balance_bytes.clone(),
                acknowledge_crossover_guard: true,
            })
            .await
            .unwrap();
        assert_eq!(wr.bytes_written, 8);
        let rd = usb_ctrl
            .debug_acm_i2c_read(AcmI2cReadRequest {
                chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
                page: 0x04,
                reg: 0x7C,
                len: 8,
            })
            .await
            .unwrap();
        assert_eq!(rd.data, balance_bytes);

        // 3. 纯 BLE 路径：set_sleep_timeout 经 GAIA F31 op 0x01/0x02 更新超时秒数且保持 auto_sleep_enabled。
        let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ble_ctrl =
            Mm3aController::with_timing(None, Some(ble_mock), ControllerTiming::fast_for_tests());
        ble_ctrl.probe_capabilities().await.unwrap();
        ble_ctrl.set_auto_sleep(true).await.unwrap();
        ble_ctrl.set_sleep_timeout(1_200).await.unwrap();
        let ble_snap = ble_ctrl.read_v2_snapshot("1.2.5-v2-full").await.unwrap();
        assert!(ble_snap.sleep.auto_sleep_enabled);
    }

    #[tokio::test]
    async fn vu_telemetry_never_pollutes_multipoint_or_ldac_mutex_state() {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            Some(mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();

        // 1. 初始 LDAC=true：读取 VU 遥测不会干扰后续 LDAC 互斥检查（disable_ldac_automatically=false 必须拦截）。
        let _ = ctrl.read_vu_telemetry().await.unwrap();
        let conflict = ctrl
            .set_multipoint_labs(true, true, false)
            .await
            .unwrap_err();
        assert!(conflict.is_multipoint_ldac_conflict());

        // 2. 启用一拖二后（multipoint=true, ldac=false）：即使之后多次读取 VU 遥测，
        //    也绝不可因 bt_link_count 或活跃流编码覆写 multipoint_labs_enabled / ldac_enabled。
        let (mp_on, ldac_off) = ctrl.set_multipoint_labs(true, true, true).await.unwrap();
        assert!(mp_on && ldac_off);
        let _ = ctrl.read_vu_telemetry().await.unwrap();
        // 一拖二仍处于开启状态，尝试重新打开 LDAC 必须被互斥护栏拒绝！
        let ldac_conflict = ctrl.set_ldac(true).await.unwrap_err();
        assert!(ldac_conflict.is_multipoint_ldac_conflict());

        // 3. 在仅设置底层设备 LDAC=false（未读 VU）的场景下，resolve_ldac_enabled_fail_closed
        //    必须从 0x3C sub 4 准确读出 LDAC=false，放行 disable_ldac_automatically=false。
        let fresh_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        fresh_mock.set_ldac_enabled_for_test(false);
        let fresh_ctrl =
            Mm3aController::with_timing(Some(fresh_mock), None, ControllerTiming::fast_for_tests());
        fresh_ctrl.probe_capabilities().await.unwrap();
        let (multipoint_enabled, ldac_is_off) = fresh_ctrl
            .set_multipoint_labs(true, true, false)
            .await
            .unwrap();
        assert!(multipoint_enabled && ldac_is_off);
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn volume_commands_step_pre_gain_persistence_and_hid_0x3e_ram_snapshot() {
        // 1. 相对/绝对音量、静音翻转、step_pre_gain 与 Temporary/Persistent 语义
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            Some(mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();

        assert_eq!(ctrl.step_master_volume(4, true).await.unwrap(), (14, false));
        assert_eq!(
            ctrl.step_master_volume(16, true).await.unwrap(),
            (16, false)
        );
        assert_eq!(
            ctrl.step_master_volume(-16, true).await.unwrap(),
            (0, false)
        );
        assert!(ctrl.step_master_volume(17, true).await.is_err());
        assert!(ctrl.step_master_volume(-17, true).await.is_err());

        assert_eq!(ctrl.toggle_mute().await.unwrap(), (0, true));
        assert_eq!(ctrl.step_master_volume(5, true).await.unwrap(), (5, false));

        // 零磨损临时写 LR 反转（nvram_write_count == 0）vs 持久写主音量（nvram_write_count == 1）
        ctrl.set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
            .await
            .unwrap();
        assert_eq!(mock.nvram_write_count(), 0);
        assert_eq!(
            ctrl.apply_volume_command(VolumeCommand::Absolute {
                level: 9,
                mute: MuteAction::Unmute,
                persistence: PersistenceMode::Persistent,
            })
            .await
            .unwrap(),
            (9, false)
        );
        assert_eq!(mock.nvram_write_count(), 1);

        // step_pre_gain_db 在 v2 上零磨损并严格钳位至 [-128.0, 0.0] dB
        let pg1 = ctrl
            .step_pre_gain_db(-3.5, PreGainWritePurpose::InteractiveVolume)
            .await
            .unwrap();
        assert!((pg1 - (-3.5)).abs() < 0.05);
        let pg2 = ctrl
            .step_pre_gain_db(10.0, PreGainWritePurpose::InteractiveVolume)
            .await
            .unwrap();
        assert!((pg2 - 0.0).abs() < 1e-4);

        // 原厂 Stock125 上 step_pre_gain_db (InteractiveVolume) 必须触发 FlashWearGuardBlocked
        let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let stock_ctrl =
            Mm3aController::with_timing(Some(stock_mock), None, ControllerTiming::fast_for_tests());
        stock_ctrl.probe_capabilities().await.unwrap();
        assert!(matches!(
            stock_ctrl
                .step_pre_gain_db(-1.0, PreGainWritePurpose::InteractiveVolume)
                .await,
            Err(CoreError::FlashWearGuardBlocked { .. })
        ));

        // 2. v2-debug HID 0x3E 未武装拦截 + 自动武装 ACM I2C + 真实 RAM 窗口与 rawHex 核验
        let dbg_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
        let dbg_ctrl = Mm3aController::with_timing(
            Some(dbg_mock.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        dbg_ctrl.probe_capabilities().await.unwrap();

        // 开机默认休眠：直接调用 ring_log / ram_peek 必须被拦截
        assert!(!dbg_ctrl.debug_agent_status().await.unwrap().armed);
        assert!(dbg_ctrl.debug_agent_ring_log().await.is_err());
        assert!(
            dbg_ctrl
                .debug_agent_ram_peek(0x0002_BBE0, 16)
                .await
                .is_err()
        );

        // debug_ram_snapshot 在 USB 下自动武装 HID 0x3E 并读取全部 5 个真实地址窗口 + rawHex
        let ram = dbg_ctrl.debug_ram_snapshot(&[]).await.unwrap();
        assert!(dbg_mock.debug_agent_armed());
        assert_eq!(ram.regions.len(), 5);
        let expected_windows = [
            (RamSnapshotRegion::V2CfgRam, 0x0002_BBE0_u32, 16_usize),
            (RamSnapshotRegion::SysState, 0x0004_E4EC_u32, 128_usize),
            (RamSnapshotRegion::VuMeters, 0x0001_4366_u32, 8_usize),
            (RamSnapshotRegion::BtTelemetry, 0x0004_1770_u32, 16_usize),
            (RamSnapshotRegion::RingLog, 0x0002_BBFA_u32, 6_usize),
        ];
        for ((expected_region, expected_addr, expected_size), entry) in
            expected_windows.into_iter().zip(&ram.regions)
        {
            assert_eq!(entry.region, expected_region);
            assert_eq!(entry.base_addr, expected_addr);
            assert_eq!(entry.size_bytes, expected_size);
            let raw_hex = entry
                .raw_hex
                .as_deref()
                .expect("USB 模式必须附带硬件 rawHex");
            assert_eq!(raw_hex.len(), expected_size * 2);
        }
        // V2CfgRam 前两字节必须是小端魔数 0x3256 ("V2" -> "5632")
        assert!(
            ram.regions[0]
                .raw_hex
                .as_deref()
                .unwrap()
                .starts_with("5632")
        );
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn w8_audit_regressions_d02_d07_d08_d13_d17() {
        use mm3a_protocol::constants::{
            GAIA_ERR_INVALID_PARAMETER, GAIA_ERR_NOT_SUPPORTED, V2_DBG_EVT_I2C_WRITE,
            V2_DBG_EVT_PEEK,
        };
        use mm3a_protocol::{GaiaFeature, ProtocolError, gaia_ops};

        // 1. debug_ram_snapshot(&RamSnapshotRegion::ALL) 必须优先读 RingLog，不被后续 11 次 sub 2 冲刷成全 0xE2
        let dbg_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
        let dbg_ctrl = Mm3aController::with_timing(
            Some(dbg_mock.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        dbg_ctrl.probe_capabilities().await.unwrap();
        dbg_ctrl.debug_agent_arm(true).await.unwrap();
        dbg_mock.push_debug_ring_event_for_test(0xA1);
        dbg_mock.push_debug_ring_event_for_test(0xB2);
        dbg_mock.push_debug_ring_event_for_test(V2_DBG_EVT_I2C_WRITE);

        let ram_all = dbg_ctrl.debug_ram_snapshot(&[]).await.unwrap();
        // 返回顺序仍严格保持 RamSnapshotRegion::ALL（RingLog 在最后第 5 项）
        assert_eq!(ram_all.regions[4].region, RamSnapshotRegion::RingLog);
        let ring_entries_hex = ram_all.regions[4].summary["ringEntriesHex"]
            .as_str()
            .unwrap();
        assert!(
            ring_entries_hex.contains("a1b2d1"),
            "RingLog 必须完整保留前序事件而非被 0xE2 覆盖，实际为 {ring_entries_hex}"
        );
        // 确认后续的 sub 2 RAM peek 确实推入了 0xE2（证明若未优先读取则必然自毁）
        let (_, post_ring) = dbg_mock.debug_ring_log();
        assert_eq!(post_ring, [V2_DBG_EVT_PEEK; 5]);

        // 2. debug_acm_i2c_write 写后环日志闭环核验（0xD1 成功 / 0xDE NACK / 0xDF 固件护栏拦截）
        let valid_write = AcmI2cWriteRequest {
            chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
            page: 0x00,
            reg: 0x0F,
            data: vec![0xCF],
            acknowledge_crossover_guard: true,
        };
        let wr_ok = dbg_ctrl.debug_acm_i2c_write(&valid_write).await.unwrap();
        assert!(wr_ok.audited);

        dbg_mock.inject_acm_i2c_nack(ACM8625S_ADDR_MASTER_RIGHT, 0x00, 0x0F);
        let nack_err = dbg_ctrl
            .debug_acm_i2c_write(&valid_write)
            .await
            .unwrap_err();
        assert!(
            nack_err.is_acm_i2c_nack(),
            "环日志 0xDE 必须映射为强类型 ACM I2C NACK 错误，实际为 {nack_err:?}"
        );

        dbg_mock.inject_acm_i2c_guard_block(ACM8625S_ADDR_MASTER_RIGHT, 0x00, 0x0F);
        let block_err = dbg_ctrl
            .debug_acm_i2c_write(&valid_write)
            .await
            .unwrap_err();
        assert!(
            block_err.is_debug_guard_violation(),
            "环日志 0xDF 必须映射为强类型固件护栏拦截错误，实际为 {block_err:?}"
        );

        // 3. BLE GAIA F31 op 0x0C/0x0D 与 F5 op 0x03 返回 op|0x80 设备错误时绝不静默返回 Ok(())
        let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        ble_mock.set_input_source_for_test(InputSource::Bluetooth);
        let ble_ctrl = Mm3aController::with_timing(
            None,
            Some(ble_mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ble_ctrl.probe_capabilities().await.unwrap();

        ble_mock.inject_gaia_error(
            GaiaFeature::UnifiedV2.request_byte(),
            gaia_ops::F31_BT_ENTER_PAIRING,
            GAIA_ERR_INVALID_PARAMETER,
        );
        assert!(matches!(
            ble_ctrl.bt_enter_pairing().await,
            Err(CoreError::Protocol(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x0C,
                code: 0x05
            }))
        ));

        ble_mock.inject_gaia_error(
            GaiaFeature::UnifiedV2.request_byte(),
            gaia_ops::F31_BT_CLEAR_PDL,
            GAIA_ERR_NOT_SUPPORTED,
        );
        assert!(matches!(
            ble_ctrl.bt_clear_pdl().await,
            Err(CoreError::Protocol(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x0D,
                code: 0x01
            }))
        ));

        ble_mock.inject_gaia_error(
            GaiaFeature::Eq.request_byte(),
            gaia_ops::F5_SET_EQ_PRESET,
            GAIA_ERR_INVALID_PARAMETER,
        );
        assert!(matches!(
            ble_ctrl.set_eq_preset(EqPreset::Music).await,
            Err(CoreError::Protocol(ProtocolError::GaiaDeviceError {
                feature: 0x0A,
                op: 0x03,
                code: 0x05
            }))
        ));

        // 4. V2Lite 下 LrReverse Temporary 必须返回 UnsupportedByFirmwareTrack；V2Full 下 PromptToneMuted 双模式
        let lite_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
        let lite_ctrl = Mm3aController::with_timing(
            Some(lite_mock.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        lite_ctrl.probe_capabilities().await.unwrap();
        assert!(matches!(
            lite_ctrl
                .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
                .await,
            Err(CoreError::UnsupportedByFirmwareTrack {
                feature: "lr_reverse_temporary",
                required: FirmwareTrack::V2Full,
                current: FirmwareTrack::V2Lite,
            })
        ));
        lite_ctrl
            .set_lr_reverse_with_persistence(true, PersistenceMode::Persistent)
            .await
            .unwrap();
        assert_eq!(lite_mock.nvram_write_count(), 1);

        let full_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let full_ctrl = Mm3aController::with_timing(
            Some(full_mock.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        full_ctrl.probe_capabilities().await.unwrap();
        full_ctrl
            .set_prompt_tone_with_persistence(true, 0, PersistenceMode::Temporary)
            .await
            .unwrap();
        assert_eq!(full_mock.nvram_write_count(), 0);
        assert!(
            full_ctrl
                .read_boot_config()
                .await
                .unwrap()
                .prompt_tone_muted
        );

        full_ctrl
            .set_prompt_tone_with_persistence(true, 0, PersistenceMode::Persistent)
            .await
            .unwrap();
        assert_eq!(full_mock.nvram_write_count(), 1);
        full_mock.simulate_reboot();

        // 5. 纯 BLE V2Full / V2Debug 下 LrReverse Temporary 必须 Fail-Closed 拒收且零 NVRAM 写入
        for track in [FirmwareTrack::V2Full, FirmwareTrack::V2Debug] {
            let ble_mock = Arc::new(InMemoryMockTransport::new(track));
            let ble_ctrl = Mm3aController::with_timing(
                None,
                Some(ble_mock.clone()),
                ControllerTiming::fast_for_tests(),
            );
            ble_ctrl.probe_capabilities().await.unwrap();
            let err = ble_ctrl
                .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
                .await
                .unwrap_err();
            assert!(
                err.is_unsupported_capability(),
                "纯 BLE {track:?} 下 LrReverse Temporary 必须返回 UnsupportedByFirmwareTrack，实际：{err:?}"
            );
            assert_eq!(
                ble_mock.nvram_write_count(),
                0,
                "纯 BLE {track:?} 拒收 Temporary 后严禁写入 NVRAM"
            );

            // 持久模式通过 GAIA F30 正常生效
            ble_ctrl
                .set_lr_reverse_with_persistence(true, PersistenceMode::Persistent)
                .await
                .unwrap();
            assert_eq!(ble_mock.nvram_write_count(), 1);
        }

        // 6. 纯 BLE V2Debug 下 debug_ram_snapshot 必须强制走 require_hid_for_debug Fail-Closed 拒收
        let dbg_ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
        let dbg_ble_ctrl = Mm3aController::with_timing(
            None,
            Some(dbg_ble_mock),
            ControllerTiming::fast_for_tests(),
        );
        dbg_ble_ctrl.probe_capabilities().await.unwrap();
        let dbg_err = dbg_ble_ctrl.debug_ram_snapshot(&[]).await.unwrap_err();
        assert!(matches!(
            dbg_err,
            CoreError::UnsupportedByFirmwareTrack {
                feature: "hid_debug_only",
                required: FirmwareTrack::V2Debug,
                current: FirmwareTrack::V2Debug,
            }
        ));
        assert!(
            full_ctrl
                .read_boot_config()
                .await
                .unwrap()
                .prompt_tone_muted
        );
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn v2_lite_full_feature_matrix_and_isolation_over_usb_and_ble() {
        let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
        let usb_ctrl = Mm3aController::with_timing(
            Some(usb_mock.clone()),
            Some(usb_mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        let caps = usb_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(caps.track, FirmwareTrack::V2Lite);
        assert!(caps.supports_uac_master_vol);
        assert!(caps.supports_volatile_pre_gain);
        assert!(caps.supports_explicit_flash_save);
        assert!(caps.supports_hid_input_switch);
        assert!(caps.supports_hid_lr_reverse);
        assert!(caps.supports_ble_gaia_f23);
        assert!(!caps.has_stock_pre_gain_flash_wear_bug);
        assert!(!caps.supports_hid_master_vol);
        assert!(!caps.supports_hid_auto_sleep);
        assert!(!caps.supports_hid_led_rgb);
        assert!(!caps.supports_hid_snapshot);
        assert!(!caps.supports_hid_boot_config);
        assert!(!caps.supports_ble_gaia_f31);

        // 1. 5 路输入源直切（BT/USB/AUX/OPT/COAX）
        for src in [
            InputSource::Bluetooth,
            InputSource::Usb,
            InputSource::Aux,
            InputSource::Optical,
            InputSource::Coax,
        ] {
            usb_ctrl.set_input_source(src).await.unwrap();
        }

        // 2. LR_REVERSE (HID 0x30)：v2-lite 仅支持 Persistent，拒收 Temporary
        let lr_tmp_err = usb_ctrl
            .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
            .await
            .unwrap_err();
        assert!(lr_tmp_err.is_unsupported_capability());
        usb_ctrl
            .set_lr_reverse_with_persistence(true, PersistenceMode::Persistent)
            .await
            .unwrap();

        // 3. off_timer (HID 0x2E)：USB 下允许启停（纯 RAM 临时态）
        usb_ctrl.set_off_timer(true, 30).await.unwrap();
        usb_ctrl.set_off_timer(false, 0).await.unwrap();

        // 4. HID 0x23 易失修改（高频连发零 Flash 磨损拦截）+ PEQ 单次 HID 0x01 显式刷盘
        for step in 1_u8..=4 {
            usb_ctrl
                .set_pre_gain_db(-f32::from(step), PreGainWritePurpose::InteractiveVolume)
                .await
                .unwrap();
        }
        let bands: [PeqBand; 8] = std::array::from_fn(|i| {
            let idx = u8::try_from(i).unwrap();
            PeqBand {
                index: idx,
                freq_hz: 60 + u16::from(idx) * 200,
                q: 1.0,
                gain_db: if i == 0 { 2.0 } else { 0.0 },
                filter_type: FilterType::Peaking,
            }
        });
        let headroom = usb_ctrl
            .apply_peq_bands(&bands, 48_000.0, true)
            .await
            .unwrap();
        assert!(headroom <= 0.0);
        let save_frames = usb_mock
            .hid_tx_log()
            .into_iter()
            .filter(|f| f[0] == 0x4B && f[1] == 0x01 && f[2] == HidCommand::EqSaveFlash as u8)
            .count();
        assert_eq!(save_frames, 1, "persist=true 仅允许单次 HID 0x01 刷盘");

        // 5. v2-full / v2-debug 独占能力在 v2-lite 下全部干净拒绝
        assert!(
            usb_ctrl
                .set_master_volume(8, None)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .step_master_volume(1, true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .toggle_mute()
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .set_auto_sleep(true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .set_led_config(&mm3a_protocol::LedConfig::from_mode(
                    mm3a_protocol::LedMode::VuRhythm,
                    128,
                    [0xFF, 0x80, 0x00],
                    false,
                ))
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .set_mono_downmix(true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .set_lr_balance(0.5, 0.0, true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .set_bt_game_mode(true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .set_multipoint_labs(true, true, true)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .set_boot_config(Some(InputSource::Usb), 0, 0)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .debug_agent_status()
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(
            usb_ctrl
                .debug_ram_snapshot(&[])
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );

        // 6. 纯 BLE v2-lite：GAIA F23 5 路切源 & F30 持久 L/R 正常，off_timer 明确报 HidNotConnected
        let ble_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
        let ble_ctrl =
            Mm3aController::with_timing(None, Some(ble_mock), ControllerTiming::fast_for_tests());
        ble_ctrl.probe_capabilities().await.unwrap();
        for src in [
            InputSource::Aux,
            InputSource::Optical,
            InputSource::Coax,
            InputSource::Usb,
            InputSource::Bluetooth,
        ] {
            ble_ctrl.set_input_source(src).await.unwrap();
        }
        ble_ctrl
            .set_lr_reverse_with_persistence(false, PersistenceMode::Persistent)
            .await
            .unwrap();
        assert!(
            ble_ctrl
                .set_lr_reverse_with_persistence(true, PersistenceMode::Temporary)
                .await
                .unwrap_err()
                .is_unsupported_capability()
        );
        assert!(matches!(
            ble_ctrl.set_off_timer(true, 15).await.unwrap_err(),
            CoreError::HidNotConnected
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn ble_ff15_ota_v2_lite_flash_and_stock_125_rollback_e2e_with_post_commit_hold() {
        use mm3a_fot::{
            builtin_patch_bundle, detect_fot_profile_from_bytes, repack_fot, unpack_fot,
        };

        let stock_fot = build_default_synthetic_fot();
        let unpacked = unpack_fot(&stock_fot).unwrap();
        let mut lite_xcod = unpacked.xcod;
        let lite_bundle = builtin_patch_bundle("v2-lite", false).unwrap();
        for chunk in &lite_bundle.patches {
            let start = chunk.xcod_offset as usize;
            let end = start + chunk.patch_bytes.len();
            lite_xcod[start..end].copy_from_slice(&chunk.patch_bytes);
        }
        let v2_lite_fot = repack_fot(&stock_fot, &lite_xcod, Some(&unpacked.xres)).unwrap();
        assert_eq!(
            detect_fot_profile_from_bytes(&v2_lite_fot).unwrap(),
            (Some("v2-lite"), false)
        );

        // 1. 误标高通 1.2.2（1,701,412 B）必须被预检直接拦截
        let mut bad_122 = vec![0_u8; 1_701_412];
        bad_122[..8].copy_from_slice(b"APPUHDR5");
        let receipt_bad = unique_receipt_path("v2-lite-bad-122");
        let err_122 = validate_ota_preflight(
            &bad_122,
            &OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: Some(receipt_bad),
            },
            &OtaConfig::default(),
        )
        .unwrap_err();
        assert!(matches!(
            err_122,
            OtaError::InvalidFotImage(mm3a_fot::FotError::MislabeledQualcommImage { .. })
        ));

        // 2. 刷入 v2-lite：完整 1,674 块 + 终块 90 8B FF + >= 5 s 保连 + commit_confirmed 回执
        let cfg = OtaConfig {
            packet_pacing_ms: 0,
            ..OtaConfig::default()
        };
        let receipt_up = unique_receipt_path("v2-lite-upgrade");
        let ble_up = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let rep_up = run_ble_ota(
            ble_up.clone(),
            &v2_lite_fot,
            OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: Some(receipt_up.clone()),
            },
            &cfg,
        )
        .await
        .unwrap();
        assert_eq!(rep_up.blocks_written, 1_674);
        assert_eq!(rep_up.final_ack_hex, "908bff");
        assert!(rep_up.post_commit_hold_ms >= 5_000);
        assert!(
            ble_up.post_commit_hold_duration().unwrap() >= Duration::from_millis(5_000),
            "刷入 v2-lite 后保连时长必须 >= 5 s"
        );
        let receipt_up_text = std::fs::read_to_string(&receipt_up).unwrap();
        assert!(receipt_up_text.contains("\"commit_confirmed\""));
        let _ = std::fs::remove_file(&receipt_up);

        // 3. 回滚至官方 1.2.5：完整 1,674 块 + 终块 90 8B FF + >= 5 s 保连
        let receipt_rb = unique_receipt_path("v2-lite-rollback");
        let ble_rb = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
        let rep_rb = run_ble_ota(
            ble_rb.clone(),
            &stock_fot,
            OtaPreFlightContext {
                current_source: InputSource::Bluetooth,
                usb_cable_disconnected: true,
                ac_power_stable: true,
                receipt_path: Some(receipt_rb.clone()),
            },
            &cfg,
        )
        .await
        .unwrap();
        assert_eq!(rep_rb.blocks_written, 1_674);
        assert_eq!(rep_rb.final_ack_hex, "908bff");
        assert!(
            ble_rb.post_commit_hold_duration().unwrap() >= Duration::from_millis(5_000),
            "回滚 1.2.5 后保连时长必须 >= 5 s"
        );
        let receipt_rb_text = std::fs::read_to_string(&receipt_rb).unwrap();
        assert!(receipt_rb_text.contains("\"commit_confirmed\""));
        let _ = std::fs::remove_file(&receipt_rb);
    }

    #[tokio::test]
    async fn ble_only_stock125_and_v2lite_probe_preserve_meta_and_read_live_snapshot() {
        // 模拟真实原厂 1.2.5 纯 BLE 行为：F31/F23 静默无回包，F0 返回型号与版本，
        // F5/F14/F16/F30 返回真实只读状态。
        let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        // 预设为实机观测到的组合态：CustomPeq(0x3F)、LDAC 开、提示音未静音、L/R 未互换。
        BleTransport::write_gaia(
            &*stock_mock,
            &mm3a_protocol::gaia::f5_set_eq_preset(EqPreset::CustomPeq),
        )
        .await
        .unwrap();
        let _ = BleTransport::read_gaia_notification(&*stock_mock, 50).await;
        BleTransport::write_gaia(&*stock_mock, &mm3a_protocol::gaia::f16_set_ldac(true))
            .await
            .unwrap();
        let _ = BleTransport::read_gaia_notification(&*stock_mock, 50).await;

        let stock_ctrl =
            Mm3aController::with_timing(None, Some(stock_mock), ControllerTiming::fast_for_tests());
        let caps = stock_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(caps.track, FirmwareTrack::Stock125);
        assert!(caps.has_stock_pre_gain_flash_wear_bug);
        assert_eq!(
            stock_ctrl.probed_model_name().as_deref(),
            Some("MOONDROP MM3A")
        );
        assert_eq!(
            stock_ctrl.probed_firmware_version().as_deref(),
            Some("1.2.5")
        );

        let snap = stock_ctrl.read_device_snapshot("fallback").await.unwrap();
        assert_eq!(snap.track, FirmwareTrack::Stock125);
        assert_eq!(snap.firmware_version, "1.2.5");
        assert_eq!(snap.source, InputSource::Bluetooth);
        assert_eq!(snap.internal_mode, InputSource::Bluetooth.internal_mode());
        assert_eq!(snap.eq_preset, EqPreset::CustomPeq);
        assert!(snap.ldac_hires);
        assert!(!snap.lr_reverse);
        assert!(!snap.prompt_tone_muted);

        // 验证 BLE 必回包超时策略：生产默认 250 ms 放宽至 1,000 ms，测试 50 ms 保持 50 ms。
        assert_eq!(
            probe::ble_mandatory_read_timeout_ms(session::DEFAULT_HID_READ_TIMEOUT_MS),
            1_000
        );
        assert_eq!(probe::ble_mandatory_read_timeout_ms(50), 50);
        assert_eq!(probe::ble_mandatory_read_timeout_ms(1_500), 1_500);

        // 模拟 v2-lite 纯 BLE：F31 静默、F23 返回真实输入源、F30/F5/F14/F16 完整回读。
        let lite_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
        BleTransport::write_gaia(
            &*lite_mock,
            &mm3a_protocol::gaia::f23_set_input_source(InputSource::Optical),
        )
        .await
        .unwrap();
        let _ = BleTransport::read_gaia_notification(&*lite_mock, 50).await;

        let lite_ctrl =
            Mm3aController::with_timing(None, Some(lite_mock), ControllerTiming::fast_for_tests());
        let lite_caps = lite_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(lite_caps.track, FirmwareTrack::V2Lite);
        let lite_snap = lite_ctrl
            .read_device_snapshot("1.2.5-v2-lite")
            .await
            .unwrap();
        assert_eq!(lite_snap.track, FirmwareTrack::V2Lite);
        assert_eq!(lite_snap.source, InputSource::Optical);
        assert_eq!(
            lite_snap.internal_mode,
            InputSource::Optical.internal_mode()
        );

        // disconnect_ble 清空已探测元数据并断开 BLE 句柄。
        stock_ctrl.disconnect_ble().await;
        assert_eq!(stock_ctrl.probed_model_name(), None);
        assert_eq!(stock_ctrl.probed_firmware_version(), None);
        assert_eq!(stock_ctrl.transport_status().await, (false, false));
    }

    #[tokio::test]
    async fn ble_f23_set_accepts_four_byte_empty_payload_ack_on_v2_lite_and_full() {
        for track in [FirmwareTrack::V2Lite, FirmwareTrack::V2Full] {
            let mock = Arc::new(InMemoryMockTransport::new(track));
            let ctrl = Mm3aController::with_timing(
                None,
                Some(mock.clone()),
                ControllerTiming::fast_for_tests(),
            );
            let caps = ctrl.probe_capabilities().await.unwrap();
            assert_eq!(caps.track, track);

            // InMemoryMockTransport 现按实机固件发送 4 字节空载荷 ACK (00 1D 2F 02)。
            ctrl.set_input_source(InputSource::Aux).await.unwrap();
            let snap = ctrl.read_device_snapshot("1.2.5").await.unwrap();
            assert_eq!(snap.source, InputSource::Aux);

            ctrl.set_input_source(InputSource::Bluetooth).await.unwrap();
            let snap_bt = ctrl.read_device_snapshot("1.2.5").await.unwrap();
            assert_eq!(snap_bt.source, InputSource::Bluetooth);
        }
    }

    struct DelayedStaleBleTransport {
        inner: Arc<InMemoryMockTransport>,
        pending_delay_ms: std::sync::Mutex<u64>,
        injected_before_match: std::sync::Mutex<std::collections::VecDeque<Vec<u8>>>,
    }

    impl BleTransport for DelayedStaleBleTransport {
        fn write_gaia<'a>(
            &'a self,
            pdu: &'a [u8],
        ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
            use mm3a_protocol::{GaiaFeature, gaia_ops};
            Box::pin(async move {
                let is_i2c_reinit = (pdu.len() >= 4
                    && pdu[2] == GaiaFeature::LrReverse.request_byte()
                    && pdu[3] == gaia_ops::F30_SET_LR_REVERSE)
                    || (pdu.len() >= 6
                        && pdu[2] == GaiaFeature::UnifiedV2.request_byte()
                        && pdu[3] == gaia_ops::F31_ACOUSTIC_CAL);
                *self
                    .pending_delay_ms
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    if is_i2c_reinit { 600 } else { 0 };
                BleTransport::write_gaia(&*self.inner, pdu).await
            })
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
        {
            Box::pin(async move {
                // 仅在真正等待响应时注入迟到包（timeout_ms == 0 的写前排空不消耗它们，
                // 用于精确模拟「写入后、目标回包前」到达的迟到通知）。
                if timeout_ms > 0
                    && let Some(stale) = self
                        .injected_before_match
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .pop_front()
                {
                    return Ok(Some(stale));
                }
                let delay_ms = if timeout_ms > 0 {
                    std::mem::take(
                        &mut *self
                            .pending_delay_ms
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner),
                    )
                } else {
                    0
                };
                if delay_ms > 0 {
                    if delay_ms > timeout_ms {
                        tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
                        return Ok(None);
                    }
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
                BleTransport::read_gaia_notification(&*self.inner, timeout_ms).await
            })
        }

        fn write_ota<'a>(
            &'a self,
            data: &'a [u8],
        ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
            BleTransport::write_ota(&*self.inner, data)
        }

        fn read_ota_notification(
            &self,
            timeout_ms: u64,
        ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
        {
            BleTransport::read_ota_notification(&*self.inner, timeout_ms)
        }

        fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
            BleTransport::identity(&*self.inner)
        }

        fn negotiated_mtu(&self) -> usize {
            BleTransport::negotiated_mtu(&*self.inner)
        }

        fn is_connected(&self) -> bool {
            BleTransport::is_connected(&*self.inner)
        }

        fn disconnect(
            &self,
        ) -> mm3a_transport::BoxFuture<'_, Result<(), mm3a_transport::TransportError>> {
            BleTransport::disconnect(&*self.inner)
        }
    }

    struct V2LiteM1BleTransport {
        inner: Arc<InMemoryMockTransport>,
        in_bt_mode: std::sync::Mutex<bool>,
        blocked_attempts: std::sync::Mutex<Vec<(u8, u8)>>,
    }

    impl BleTransport for V2LiteM1BleTransport {
        fn write_gaia<'a>(
            &'a self,
            pdu: &'a [u8],
        ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
            use mm3a_protocol::GaiaFeature;
            use mm3a_protocol::constants::BLE_ATT_ERR_INSUFFICIENT_AUTH;
            use mm3a_transport::TransportError;

            Box::pin(async move {
                let is_bt = *self
                    .in_bt_mode
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let allowed_non_bt_f0 = pdu.len() == 4
                    && pdu[2] == GaiaFeature::Core.request_byte()
                    && matches!(
                        pdu[3],
                        mm3a_protocol::gaia_ops::F0_GET_API_FEATURES
                            | mm3a_protocol::gaia_ops::F0_GET_DEVICE_NAME
                            | mm3a_protocol::gaia_ops::F0_GET_FIRMWARE_VERSION
                    );
                let allowed_non_bt = pdu.len() >= 4
                    && (pdu[2] == GaiaFeature::AudioResource.request_byte() || allowed_non_bt_f0);
                if !is_bt && !allowed_non_bt {
                    self.blocked_attempts
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push((pdu[2], pdu[3]));
                    return Err(TransportError::BleAttRejected {
                        att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                        operation: "GAIA_RX_1101",
                        hint: "v2-lite M1+C1 非蓝牙背景态仅放行 F23 与 4 B 只读 F0 CORE",
                    });
                }
                if pdu.len() >= 5
                    && pdu[2] == GaiaFeature::AudioResource.request_byte()
                    && pdu[3] == mm3a_protocol::gaia_ops::F23_SET_INPUT_SOURCE
                {
                    *self
                        .in_bt_mode
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) =
                        pdu[4] == InputSource::Bluetooth.as_u8();
                }
                BleTransport::write_gaia(&*self.inner, pdu).await
            })
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
        {
            BleTransport::read_gaia_notification(&*self.inner, timeout_ms)
        }

        fn write_ota<'a>(
            &'a self,
            data: &'a [u8],
        ) -> mm3a_transport::BoxFuture<'a, Result<(), mm3a_transport::TransportError>> {
            BleTransport::write_ota(&*self.inner, data)
        }

        fn read_ota_notification(
            &self,
            timeout_ms: u64,
        ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, mm3a_transport::TransportError>>
        {
            BleTransport::read_ota_notification(&*self.inner, timeout_ms)
        }

        fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
            BleTransport::identity(&*self.inner)
        }

        fn negotiated_mtu(&self) -> usize {
            BleTransport::negotiated_mtu(&*self.inner)
        }

        fn is_connected(&self) -> bool {
            BleTransport::is_connected(&*self.inner)
        }

        fn disconnect(
            &self,
        ) -> mm3a_transport::BoxFuture<'_, Result<(), mm3a_transport::TransportError>> {
            BleTransport::disconnect(&*self.inner)
        }
    }

    #[tokio::test(start_paused = true)]
    async fn ble_i2c_reinit_commands_succeed_past_250ms_and_skip_stale_notifications() {
        let inner = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let delayed = Arc::new(DelayedStaleBleTransport {
            inner: inner.clone(),
            pending_delay_ms: std::sync::Mutex::new(0),
            injected_before_match: std::sync::Mutex::new(std::collections::VecDeque::new()),
        });
        // 使用生产默认 ControllerTiming（含 2,500 ms BLE I2C 重初始化超时）。
        let ctrl =
            Mm3aController::with_timing(None, Some(delayed.clone()), ControllerTiming::default());
        assert_eq!(
            ctrl.probe_capabilities().await.unwrap().track,
            FirmwareTrack::V2Full
        );

        // 1. 600 ms 慢速 F30 SET LR_REVERSE 与 F31 op 0x0F (LR_BALANCE / MONO_DOWNMIX off) 均须成功。
        ctrl.set_lr_reverse(true).await.unwrap();
        let (l_db, r_db) = ctrl.set_lr_balance(-1.5, -3.0, false).await.unwrap();
        assert!((l_db - (-1.5)).abs() < 0.05);
        assert!((r_db - (-3.0)).abs() < 0.05);
        assert!(ctrl.set_mono_downmix(true).await.unwrap());
        assert!(!ctrl.set_mono_downmix(false).await.unwrap());

        // 2. 在 MONO_DOWNMIX 请求后、真实回包前注入不匹配的 F30 与 F31 op 0x0F sub=0x01 迟到包，
        //    确认被安全跳过而不污染目标指令。
        {
            let mut q = delayed
                .injected_before_match
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            q.push_back(vec![0x00, 0x1D, 0x3D, 0x02, 0xFF, 0x01]);
            q.push_back(vec![0x00, 0x1D, 0x3F, 0x0F, 0x01, 0x00, 0x00, 0x00, 0x00]);
        }
        assert!(ctrl.set_mono_downmix(true).await.unwrap());

        // 3. 在快照查询前注入迟到的 F30 通知，确认快照仍能精准读回真实状态。
        delayed
            .injected_before_match
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_back(vec![0x00, 0x1D, 0x3D, 0x02, 0xFF, 0x01]);
        let snap = ctrl.read_device_snapshot("1.2.5").await.unwrap();
        assert!(snap.lr_reverse);
        assert_eq!(snap.track, FirmwareTrack::V2Full);

        // 4. 有界防死循环保护：超过 64 条无关通知洪泛时有界退出返回超时，不无限自旋。
        {
            let mut q = delayed
                .injected_before_match
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for _ in 0..80 {
                q.push_back(vec![0x00, 0x1D, 0x3D, 0x02, 0xFF, 0x00]);
            }
        }
        let flood_err = ctrl.read_device_snapshot("1.2.5").await.unwrap_err();
        assert!(matches!(flood_err, CoreError::BleResponseTimeout { .. }));
    }

    #[tokio::test]
    async fn v2_lite_non_bt_snapshot_handles_m1_blocked_non_f23_queries_gracefully() {
        let inner = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
        let lite_m1 = Arc::new(V2LiteM1BleTransport {
            inner: inner.clone(),
            in_bt_mode: std::sync::Mutex::new(true),
            blocked_attempts: std::sync::Mutex::new(Vec::new()),
        });
        let ctrl = Mm3aController::with_timing(
            None,
            Some(lite_m1.clone()),
            ControllerTiming::fast_for_tests(),
        );
        assert_eq!(
            ctrl.probe_capabilities().await.unwrap().track,
            FirmwareTrack::V2Lite
        );

        // 切入 Aux 非蓝牙背景态：M1+C1 仅放行 F23 与 4 B 只读 F0 CORE，拦截 F5/F14/F16/F30。
        ctrl.set_input_source(InputSource::Aux).await.unwrap();
        let aux_snap = ctrl.read_device_snapshot("1.2.5-v2-lite").await.unwrap();
        assert_eq!(aux_snap.track, FirmwareTrack::V2Lite);
        assert_eq!(aux_snap.source, InputSource::Aux);
        assert_eq!(aux_snap.internal_mode, InputSource::Aux.internal_mode());
        assert!(
            lite_m1
                .blocked_attempts
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_empty(),
            "v2-lite 确认处于 Aux 非蓝牙背景态后不应再发送被 M1+C1 拦截的 F5/F14/F16/F30 查询"
        );

        // 切回蓝牙后立即恢复完整只读快照采集。
        ctrl.set_input_source(InputSource::Bluetooth).await.unwrap();
        ctrl.set_eq_preset(EqPreset::Music).await.unwrap();
        let bt_snap = ctrl.read_device_snapshot("1.2.5-v2-lite").await.unwrap();
        assert_eq!(bt_snap.source, InputSource::Bluetooth);
        assert_eq!(bt_snap.eq_preset, EqPreset::Music);
    }

    struct RecordingF23BleTransport {
        inner: Arc<InMemoryMockTransport>,
        remaining_in_progress: std::sync::Mutex<usize>,
        recorded_pdus: std::sync::Mutex<Vec<Vec<u8>>>,
        injected_responses: std::sync::Mutex<std::collections::VecDeque<Vec<u8>>>,
        disconnected_after_f23_writes: std::sync::Mutex<Option<usize>>,
        f23_write_count: std::sync::Mutex<usize>,
        connected: AtomicBool,
    }

    impl RecordingF23BleTransport {
        fn new(track: FirmwareTrack, in_progress_count: usize) -> Self {
            Self {
                inner: Arc::new(InMemoryMockTransport::new(track)),
                remaining_in_progress: std::sync::Mutex::new(in_progress_count),
                recorded_pdus: std::sync::Mutex::new(Vec::new()),
                injected_responses: std::sync::Mutex::new(std::collections::VecDeque::new()),
                disconnected_after_f23_writes: std::sync::Mutex::new(None),
                f23_write_count: std::sync::Mutex::new(0),
                connected: AtomicBool::new(true),
            }
        }

        fn recorded(&self) -> Vec<Vec<u8>> {
            self.recorded_pdus
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        }
    }

    impl BleTransport for RecordingF23BleTransport {
        fn write_gaia<'a>(
            &'a self,
            pdu: &'a [u8],
        ) -> mm3a_transport::BoxFuture<'a, Result<(), TransportError>> {
            use mm3a_protocol::{GaiaFeature, gaia_ops};
            Box::pin(async move {
                if !self.connected.load(Ordering::Acquire) {
                    return Err(TransportError::Disconnected);
                }
                self.recorded_pdus
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(pdu.to_vec());

                let is_f23_set = pdu.len() >= 4
                    && pdu[2] == GaiaFeature::AudioResource.request_byte()
                    && pdu[3] == gaia_ops::F23_SET_INPUT_SOURCE;
                if is_f23_set {
                    let count = {
                        let mut c = self
                            .f23_write_count
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        *c += 1;
                        *c
                    };
                    let drop_threshold = *self
                        .disconnected_after_f23_writes
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if drop_threshold.is_some_and(|n| count >= n) {
                        self.connected.store(false, Ordering::Release);
                        return Err(TransportError::Disconnected);
                    }
                    let inject_busy = {
                        let mut rem = self
                            .remaining_in_progress
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if *rem > 0 {
                            *rem -= 1;
                            true
                        } else {
                            false
                        }
                    };
                    if inject_busy {
                        self.injected_responses
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .push_back(vec![
                                0x00,
                                0x1D,
                                GaiaFeature::AudioResource.response_byte(),
                                gaia_ops::F23_SET_INPUT_SOURCE
                                    | mm3a_protocol::constants::GAIA_OP_ERROR_BIT,
                                mm3a_protocol::constants::GAIA_ERR_IN_PROGRESS,
                            ]);
                        return Ok(());
                    }
                }
                BleTransport::write_gaia(&*self.inner, pdu).await
            })
        }

        fn read_gaia_notification(
            &self,
            timeout_ms: u64,
        ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            Box::pin(async move {
                if !self.connected.load(Ordering::Acquire) {
                    return Err(TransportError::Disconnected);
                }
                if let Some(pkt) = self
                    .injected_responses
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pop_front()
                {
                    return Ok(Some(pkt));
                }
                BleTransport::read_gaia_notification(&*self.inner, timeout_ms).await
            })
        }

        fn write_ota<'a>(
            &'a self,
            data: &'a [u8],
        ) -> mm3a_transport::BoxFuture<'a, Result<(), TransportError>> {
            BleTransport::write_ota(&*self.inner, data)
        }

        fn read_ota_notification(
            &self,
            timeout_ms: u64,
        ) -> mm3a_transport::BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
            BleTransport::read_ota_notification(&*self.inner, timeout_ms)
        }

        fn identity(&self) -> Option<&mm3a_transport::BleDeviceIdentity> {
            BleTransport::identity(&*self.inner)
        }

        fn negotiated_mtu(&self) -> usize {
            BleTransport::negotiated_mtu(&*self.inner)
        }

        fn is_connected(&self) -> bool {
            self.connected.load(Ordering::Acquire)
        }

        fn disconnect(&self) -> mm3a_transport::BoxFuture<'_, Result<(), TransportError>> {
            Box::pin(async move {
                self.connected.store(false, Ordering::Release);
                BleTransport::disconnect(&*self.inner).await
            })
        }
    }

    #[tokio::test]
    async fn ble_f23_set_retries_on_gaia_0x07_in_progress_and_succeeds_on_third_attempt() {
        let ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 2));
        let ctrl = Mm3aController::with_timing(
            None,
            Some(ble.clone()),
            ControllerTiming::fast_for_tests(),
        );
        assert_eq!(
            ctrl.probe_capabilities().await.unwrap().track,
            FirmwareTrack::V2Full
        );

        ctrl.set_input_source(InputSource::Optical).await.unwrap();
        let f23_count = ble
            .recorded()
            .iter()
            .filter(|p| {
                p.len() >= 4
                    && p[2] == mm3a_protocol::GaiaFeature::AudioResource.request_byte()
                    && p[3] == mm3a_protocol::gaia_ops::F23_SET_INPUT_SOURCE
            })
            .count();
        assert_eq!(f23_count, 3, "前两次返回 0x07 IN_PROGRESS，第 3 次成功");
        let snap = ctrl.read_device_snapshot("1.2.5-v2-full").await.unwrap();
        assert_eq!(snap.source, InputSource::Optical);
    }

    #[tokio::test]
    async fn ble_f23_set_fails_cleanly_after_five_consecutive_0x07_in_progress() {
        let ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 10));
        let ctrl = Mm3aController::with_timing(
            None,
            Some(ble.clone()),
            ControllerTiming::fast_for_tests(),
        );
        assert_eq!(
            ctrl.probe_capabilities().await.unwrap().track,
            FirmwareTrack::V2Full
        );

        let err = ctrl.set_input_source(InputSource::Coax).await.unwrap_err();
        assert!(matches!(
            err,
            CoreError::Protocol(mm3a_protocol::ProtocolError::GaiaOperationInProgress { .. })
        ));
        let f23_count = ble
            .recorded()
            .iter()
            .filter(|p| {
                p.len() >= 4
                    && p[2] == mm3a_protocol::GaiaFeature::AudioResource.request_byte()
                    && p[3] == mm3a_protocol::gaia_ops::F23_SET_INPUT_SOURCE
            })
            .count();
        assert_eq!(f23_count, 4, "1 次首发 + 3 次有界重试 = 4 次，严禁死循环");
    }

    #[tokio::test]
    async fn pure_ble_v2_full_switch_to_usb_auto_enables_usb_keepalive_before_f23_set() {
        use mm3a_protocol::{GaiaFeature, gaia_ops};

        let ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 0));
        let ctrl = Mm3aController::with_timing(
            None,
            Some(ble.clone()),
            ControllerTiming::fast_for_tests(),
        );
        assert_eq!(
            ctrl.probe_capabilities().await.unwrap().track,
            FirmwareTrack::V2Full
        );

        // 先设置开机默认源与提示音静音，并确保 V2_FLAG_USB_KEEPALIVE 初始为 false。
        let before = ctrl
            .set_boot_config_with_persistence(
                Some(InputSource::Aux),
                mm3a_protocol::V2_FLAG_PROMPT_TONE_MUTED | mm3a_protocol::V2_FLAG_USB_KEEPALIVE,
                mm3a_protocol::V2_FLAG_PROMPT_TONE_MUTED,
                PersistenceMode::Persistent,
            )
            .await
            .unwrap();
        assert!(!before.usb_keepalive_enabled());
        assert_eq!(before.boot_default_source, Some(InputSource::Aux));
        assert!(before.prompt_tone_muted);

        ble.recorded_pdus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();

        // 纯 BLE 切至 USB DAC：必须先发 F31 op 0x08 读配置，再发 F31 op 0x09 开启 USB_KEEPALIVE，最后才发 F23 SET(Usb)。
        ctrl.set_input_source(InputSource::Usb).await.unwrap();

        let recorded = ble.recorded();
        let seq: Vec<(u8, u8)> = recorded
            .iter()
            .filter(|p| p.len() >= 4)
            .map(|p| (p[2], p[3]))
            .collect();
        assert_eq!(
            seq,
            vec![
                (
                    GaiaFeature::UnifiedV2.request_byte(),
                    gaia_ops::F31_GET_BOOT_CONFIG
                ),
                (
                    GaiaFeature::UnifiedV2.request_byte(),
                    gaia_ops::F31_SET_BOOT_CONFIG
                ),
                (
                    GaiaFeature::AudioResource.request_byte(),
                    gaia_ops::F23_SET_INPUT_SOURCE
                ),
            ]
        );
        // 确认 F31 op 0x09 的 persist 字节为 0x00 (Temporary)，仅写 RAM 不触发阻塞 NOR Flash 落盘。
        let set_boot_pdu = &recorded[1];
        assert_eq!(
            set_boot_pdu.get(7).copied(),
            Some(PersistenceMode::Temporary.as_u8()),
            "纯 BLE 切 USB 自动开启 USB 保活应使用 Temporary (0x00)，实际 PDU: {set_boot_pdu:02X?}"
        );

        let after = ctrl.read_boot_config().await.unwrap();
        assert!(
            after.usb_keepalive_enabled(),
            "纯 BLE 切 USB 前必须自动开启 USB 保活 BLE"
        );
        assert_eq!(
            after.boot_default_source,
            Some(InputSource::Aux),
            "自动开启 USB 保活不得覆盖既有开机默认输入源"
        );
        assert!(
            after.prompt_tone_muted,
            "自动开启 USB 保活不得覆盖既有提示音静音位"
        );
    }

    #[tokio::test]
    async fn usb_hid_switch_to_usb_does_not_touch_f31_or_boot_config() {
        let usb_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            Some(usb_mock.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        assert_eq!(
            ctrl.probe_capabilities().await.unwrap().track,
            FirmwareTrack::V2Full
        );
        let before = ctrl.read_boot_config().await.unwrap();
        assert!(!before.usb_keepalive_enabled());

        ctrl.set_input_source(InputSource::Usb).await.unwrap();

        let after = ctrl.read_boot_config().await.unwrap();
        assert!(
            !after.usb_keepalive_enabled(),
            "USB HID 切至 USB 不应额外改写 boot_config 的 USB 保活位"
        );
    }

    #[tokio::test]
    async fn ble_switch_enforces_pacing_cooldown_and_evicts_handle_on_disconnect() {
        let ble = Arc::new(RecordingF23BleTransport::new(FirmwareTrack::V2Full, 0));
        let mut timing = ControllerTiming::fast_for_tests();
        timing.input_switch_settle_ms = 40;
        let ctrl = Mm3aController::with_timing(None, Some(ble.clone()), timing);
        assert_eq!(
            ctrl.probe_capabilities().await.unwrap().track,
            FirmwareTrack::V2Full
        );

        let started = tokio::time::Instant::now();
        ctrl.set_input_source(InputSource::Aux).await.unwrap();
        ctrl.set_input_source(InputSource::Optical).await.unwrap();
        assert!(
            started.elapsed() >= Duration::from_millis(35),
            "连续 BLE F23 切源之间必须强制遵守最小冷却间隔"
        );
        assert!(
            session::should_backoff_background_poll(),
            "切源后必须刷新用户操作退避时间戳，避免后台 VU/快照轮询与切源过渡期冲突"
        );

        // 下一次 F23 写入触发 BLE 断连 -> 立即驱逐陈旧 BLE 句柄，不再滞留死引用。
        *ble.disconnected_after_f23_writes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(3);
        let err = ctrl.set_input_source(InputSource::Coax).await.unwrap_err();
        assert!(matches!(
            err,
            CoreError::Transport(TransportError::Disconnected)
        ));
        assert_eq!(
            ctrl.transport_status().await,
            (false, false),
            "真实 BLE 断连后必须立即从会话驱逐陈旧 BLE 句柄"
        );
    }

    #[test]
    fn ota_default_config_uses_corebluetooth_safe_packet_pacing() {
        let cfg = OtaConfig::default();
        assert_eq!(cfg.packet_pacing_ms, ota::OTA_DEFAULT_PACKET_PACING_MS);
        assert_eq!(cfg.packet_pacing_ms, 20);
    }

    #[tokio::test]
    async fn detach_and_replace_ble_explicitly_disconnects_previous_handle() {
        let first = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let second = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            None,
            Some(first.clone()),
            ControllerTiming::fast_for_tests(),
        );

        assert!(mm3a_transport::BleTransport::is_connected(&*first));
        ctrl.attach_ble(second.clone()).await;
        assert!(
            !mm3a_transport::BleTransport::is_connected(&*first),
            "attach_ble 替换旧 BLE 句柄时必须主动 disconnect 释放旧外设连接"
        );
        assert!(mm3a_transport::BleTransport::is_connected(&*second));

        ctrl.detach_ble().await;
        assert!(
            !mm3a_transport::BleTransport::is_connected(&*second),
            "detach_ble 必须显式 disconnect 释放底层 BLE 外设连接"
        );
        assert_eq!(ctrl.transport_status().await, (false, false));
    }

    #[tokio::test]
    async fn flash_fot_ble_evicts_handle_when_write_ota_times_out_and_disconnects() {
        use mm3a_transport::{BleDeviceIdentity, BleTransport, BoxFuture};
        use std::sync::atomic::AtomicBool;

        struct TimeoutOtaBleTransport {
            inner: InMemoryMockTransport,
            connected: AtomicBool,
        }

        impl TimeoutOtaBleTransport {
            fn new() -> Self {
                let inner = InMemoryMockTransport::new(FirmwareTrack::V2Full);
                inner.set_input_source_for_test(InputSource::Bluetooth);
                Self {
                    inner,
                    connected: AtomicBool::new(true),
                }
            }
        }

        impl BleTransport for TimeoutOtaBleTransport {
            fn write_gaia<'a>(
                &'a self,
                pdu: &'a [u8],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                BleTransport::write_gaia(&self.inner, pdu)
            }

            fn read_gaia_notification(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
                BleTransport::read_gaia_notification(&self.inner, timeout_ms)
            }

            fn write_ota<'a>(
                &'a self,
                _data: &'a [u8],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                Box::pin(async move {
                    self.connected.store(false, Ordering::Release);
                    Err(TransportError::Timeout { timeout_ms: 10_000 })
                })
            }

            fn read_ota_notification(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
                BleTransport::read_ota_notification(&self.inner, timeout_ms)
            }

            fn identity(&self) -> Option<&BleDeviceIdentity> {
                BleTransport::identity(&self.inner)
            }

            fn negotiated_mtu(&self) -> usize {
                BleTransport::negotiated_mtu(&self.inner)
            }

            fn is_connected(&self) -> bool {
                self.connected.load(Ordering::Acquire)
            }

            fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
                Box::pin(async move {
                    self.connected.store(false, Ordering::Release);
                    Ok(())
                })
            }
        }

        let ble = Arc::new(TimeoutOtaBleTransport::new());
        let ctrl = Mm3aController::with_timing(None, Some(ble), ControllerTiming::fast_for_tests());
        let fot = build_default_synthetic_fot();
        let receipt_path = unique_receipt_path("write-ota-timeout");
        let ctx = OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
            ac_power_stable: true,
            receipt_path: Some(receipt_path.clone()),
        };
        let cfg = OtaConfig {
            packet_pacing_ms: 0,
            ..OtaConfig::default()
        };

        let err = ctrl.flash_fot_ble(&fot, ctx, &cfg, None).await.unwrap_err();
        assert!(matches!(
            err,
            CoreError::Ota(OtaError::Transport(TransportError::Timeout {
                timeout_ms: 10_000
            }))
        ));
        assert_eq!(
            ctrl.transport_status().await,
            (false, false),
            "write_ota 超时断连后必须立即驱逐陈旧 BLE 句柄，绝不锁死后续重连"
        );
        let _ = std::fs::remove_file(&receipt_path);
    }

    #[tokio::test(start_paused = true)]
    #[allow(clippy::too_many_lines)]
    async fn pure_ble_rapid_20_switches_under_950ms_blackout_reuses_keepalive_without_disconnect() {
        use std::sync::atomic::AtomicUsize;

        use mm3a_protocol::{GaiaFeature, V2_FLAG_USB_KEEPALIVE, gaia_ops};
        use mm3a_transport::{BleDeviceIdentity, BoxFuture};
        use tokio::time::Instant;

        /// 模拟真实 v2-full 固件在每次 F23 SET 后进入 950 ms 主循环黑洞（期间 GAIA 无响应，
        /// 若切 USB 时 RAM `V2_FLAG_USB_KEEPALIVE` 未武装则模拟固件 `bt_off()` 永久断连）。
        struct BlackoutFirmwareMockBle {
            inner: InMemoryMockTransport,
            connected: AtomicBool,
            blackout_until: Mutex<Option<Instant>>,
            f31_boot_read_count: AtomicUsize,
            f31_boot_write_count: AtomicUsize,
            usb_keepalive_armed: AtomicBool,
            bt_off_triggered: AtomicBool,
        }

        impl BlackoutFirmwareMockBle {
            fn new() -> Self {
                Self {
                    inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
                    connected: AtomicBool::new(true),
                    blackout_until: Mutex::new(None),
                    f31_boot_read_count: AtomicUsize::new(0),
                    f31_boot_write_count: AtomicUsize::new(0),
                    usb_keepalive_armed: AtomicBool::new(false),
                    bt_off_triggered: AtomicBool::new(false),
                }
            }

            fn in_blackout(&self) -> bool {
                self.blackout_until
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .is_some_and(|until| Instant::now() < until)
            }
        }

        impl BleTransport for BlackoutFirmwareMockBle {
            fn write_gaia<'a>(
                &'a self,
                pdu: &'a [u8],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                let pdu_vec = pdu.to_vec();
                Box::pin(async move {
                    if !self.connected.load(Ordering::Acquire) {
                        return Err(TransportError::Disconnected);
                    }
                    if self.in_blackout() {
                        // 固件主循环被 cm_sync + mp3_res_play + 1845 I2C 阻塞，期间不回包。
                        return Ok(());
                    }
                    if pdu_vec.len() >= 4
                        && pdu_vec[2] == GaiaFeature::UnifiedV2.request_byte()
                        && pdu_vec[3] == gaia_ops::F31_GET_BOOT_CONFIG
                    {
                        self.f31_boot_read_count.fetch_add(1, Ordering::AcqRel);
                    }
                    if pdu_vec.len() >= 7
                        && pdu_vec[2] == GaiaFeature::UnifiedV2.request_byte()
                        && pdu_vec[3] == gaia_ops::F31_SET_BOOT_CONFIG
                    {
                        self.f31_boot_write_count.fetch_add(1, Ordering::AcqRel);
                        let flags_mask = pdu_vec[5];
                        let flags_val = pdu_vec[6];
                        if (flags_mask & V2_FLAG_USB_KEEPALIVE) != 0 {
                            self.usb_keepalive_armed
                                .store((flags_val & V2_FLAG_USB_KEEPALIVE) != 0, Ordering::Release);
                        }
                    }
                    // 检查切 USB 时 RAM V2_FLAG_USB_KEEPALIVE 是否已武装；若未武装模拟 bt_off() 断连。
                    if pdu_vec.len() >= 5
                        && pdu_vec[2] == GaiaFeature::AudioResource.request_byte()
                        && pdu_vec[3] == gaia_ops::F23_SET_INPUT_SOURCE
                        && pdu_vec[4] == InputSource::Usb.as_u8()
                        && !self.usb_keepalive_armed.load(Ordering::Acquire)
                    {
                        self.bt_off_triggered.store(true, Ordering::Release);
                        self.connected.store(false, Ordering::Release);
                        return Err(TransportError::Disconnected);
                    }

                    BleTransport::write_gaia(&self.inner, &pdu_vec).await?;

                    // F23 SET ACK 入队后，主循环立刻进入 950 ms 阻塞黑洞（切 BT 甚至长达 1,100 ms）。
                    if pdu_vec.len() >= 5
                        && pdu_vec[2] == GaiaFeature::AudioResource.request_byte()
                        && pdu_vec[3] == gaia_ops::F23_SET_INPUT_SOURCE
                    {
                        let blackout_ms = if pdu_vec[4] == InputSource::Bluetooth.as_u8() {
                            1_100
                        } else {
                            950
                        };
                        *self
                            .blackout_until
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) =
                            Some(Instant::now() + Duration::from_millis(blackout_ms));
                    }
                    Ok(())
                })
            }

            fn read_gaia_notification(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
                Box::pin(async move {
                    if !self.connected.load(Ordering::Acquire) {
                        return Err(TransportError::Disconnected);
                    }
                    let pkt = BleTransport::read_gaia_notification(&self.inner, 0).await?;
                    if pkt.is_some() {
                        return Ok(pkt);
                    }
                    if timeout_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
                    }
                    Ok(None)
                })
            }

            fn write_ota<'a>(
                &'a self,
                data: &'a [u8],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                BleTransport::write_ota(&self.inner, data)
            }

            fn read_ota_notification(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
                BleTransport::read_ota_notification(&self.inner, timeout_ms)
            }

            fn identity(&self) -> Option<&BleDeviceIdentity> {
                BleTransport::identity(&self.inner)
            }

            fn negotiated_mtu(&self) -> usize {
                BleTransport::negotiated_mtu(&self.inner)
            }

            fn is_connected(&self) -> bool {
                self.connected.load(Ordering::Acquire)
            }

            fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
                Box::pin(async move {
                    self.connected.store(false, Ordering::Release);
                    Ok(())
                })
            }
        }

        let ble = Arc::new(BlackoutFirmwareMockBle::new());
        let ctrl =
            Mm3aController::with_timing(None, Some(ble.clone()), ControllerTiming::default());
        assert!(ctrl.needs_capability_probe());
        let caps = ctrl.probe_capabilities().await.unwrap();
        assert_eq!(caps.track, FirmwareTrack::V2Full);
        assert!(!ctrl.needs_capability_probe());

        let sequence = [
            InputSource::Usb,
            InputSource::Aux,
            InputSource::Usb,
            InputSource::Optical,
            InputSource::Usb,
            InputSource::Coax,
            InputSource::Usb,
            InputSource::Bluetooth,
            InputSource::Usb,
            InputSource::Aux,
            InputSource::Optical,
            InputSource::Coax,
            InputSource::Usb,
            InputSource::Bluetooth,
            InputSource::Aux,
            InputSource::Usb,
            InputSource::Optical,
            InputSource::Bluetooth,
            InputSource::Coax,
            InputSource::Usb,
        ];
        assert_eq!(sequence.len(), 20);

        for target in sequence {
            ctrl.set_input_source(target)
                .await
                .unwrap_or_else(|err| panic!("切源至 {target:?} 不得失败：{err}"));
            assert!(ble.is_connected(), "切源至 {target:?} 后必须保持 BLE 在线");
            assert!(!ble.bt_off_triggered.load(Ordering::Acquire));
        }

        // 8 次切入 USB 仅在首次执行了 1 次 F31 op 0x08 + op 0x09，其余 7 次命中 RAM 缓存单包直发！
        assert_eq!(ble.f31_boot_read_count.load(Ordering::Acquire), 1);
        assert_eq!(ble.f31_boot_write_count.load(Ordering::Acquire), 1);
        assert_eq!(ctrl.transport_status().await, (false, true));
        assert!(ctrl.is_in_input_switch_quiet_window());
    }

    #[tokio::test]
    async fn pure_ble_switch_immediately_returns_disconnected_when_link_drops() {
        use std::sync::atomic::AtomicUsize;

        use mm3a_transport::{BleDeviceIdentity, BoxFuture};

        struct DroppingBleTransport {
            inner: InMemoryMockTransport,
            connected: AtomicBool,
            f23_write_count: AtomicUsize,
        }

        impl DroppingBleTransport {
            fn new() -> Self {
                Self {
                    inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
                    connected: AtomicBool::new(true),
                    f23_write_count: AtomicUsize::new(0),
                }
            }
        }

        impl BleTransport for DroppingBleTransport {
            fn write_gaia<'a>(
                &'a self,
                pdu: &'a [u8],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                let pdu_vec = pdu.to_vec();
                Box::pin(async move {
                    if !self.connected.load(Ordering::Acquire) {
                        return Err(TransportError::Disconnected);
                    }
                    if pdu_vec.len() >= 4
                        && pdu_vec[2] == mm3a_protocol::GaiaFeature::AudioResource.request_byte()
                    {
                        self.f23_write_count.fetch_add(1, Ordering::AcqRel);
                        // 模拟发送 F23 后底层链路立即断开（无响应且 connected 翻 false）。
                        self.connected.store(false, Ordering::Release);
                        return Ok(());
                    }
                    BleTransport::write_gaia(&self.inner, &pdu_vec).await
                })
            }

            fn read_gaia_notification(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
                Box::pin(async move {
                    if !self.connected.load(Ordering::Acquire) {
                        return Ok(None);
                    }
                    BleTransport::read_gaia_notification(&self.inner, timeout_ms).await
                })
            }

            fn write_ota<'a>(
                &'a self,
                data: &'a [u8],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                BleTransport::write_ota(&self.inner, data)
            }

            fn read_ota_notification(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
                BleTransport::read_ota_notification(&self.inner, timeout_ms)
            }

            fn identity(&self) -> Option<&BleDeviceIdentity> {
                BleTransport::identity(&self.inner)
            }

            fn negotiated_mtu(&self) -> usize {
                BleTransport::negotiated_mtu(&self.inner)
            }

            fn is_connected(&self) -> bool {
                self.connected.load(Ordering::Acquire)
            }

            fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
                Box::pin(async move {
                    self.connected.store(false, Ordering::Release);
                    Ok(())
                })
            }
        }

        let ble = Arc::new(DroppingBleTransport::new());
        let ctrl = Mm3aController::with_timing(
            None,
            Some(ble.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();

        let err = ctrl.set_input_source(InputSource::Aux).await.unwrap_err();
        assert!(matches!(
            err,
            CoreError::Transport(TransportError::Disconnected)
        ));
        assert_eq!(
            ble.f23_write_count.load(Ordering::Acquire),
            1,
            "底层已真断连时必须立刻中止，严禁盲目重试"
        );
        assert_eq!(ctrl.transport_status().await, (false, false));
    }

    #[tokio::test]
    async fn apply_peq_bands_with_pre_gain_writes_conservative_pre_gain_before_usb_flash_save() {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();

        let mut bands: Vec<PeqBand> = (0..18)
            .map(|idx| PeqBand::flat(idx, 60 + u16::from(idx) * 200))
            .collect();
        bands[0].gain_db = 4.0;

        let applied = ctrl
            .apply_peq_bands_with_pre_gain(&bands, 48_000.0, Some(-10.0), true)
            .await
            .unwrap();
        assert!((applied - (-10.0)).abs() < 1e-4);
        assert_eq!(mock.current_pre_gain_60th(), -600);

        // 严格核验线序：最终 -10.0 dB PRE_GAIN 写入必须早于单次 HID 0x01 EqSaveFlash 落盘。
        let tx = mock.hid_tx_log();
        let save_positions: Vec<usize> = tx
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                f[1] == mm3a_protocol::constants::HID_OP_WRITE
                    && f[2] == mm3a_protocol::HidCommand::EqSaveFlash.as_u8()
            })
            .map(|(i, _)| i)
            .collect();
        assert_eq!(save_positions.len(), 1, "应仅发送单次 HID 0x01 落盘");
        let save_pos = save_positions[0];

        let final_pg_write_pos = tx
            .iter()
            .enumerate()
            .rev()
            .find(|(_, f)| {
                f[1] == mm3a_protocol::constants::HID_OP_WRITE
                    && f[2] == mm3a_protocol::HidCommand::PreGain.as_u8()
            })
            .map(|(i, _)| i)
            .expect("必须存在 PRE_GAIN 写入帧");
        assert!(
            final_pg_write_pos < save_pos,
            "最终 PRE_GAIN ({final_pg_write_pos}) 必须在 HID 0x01 ({save_pos}) 之前写入"
        );
    }

    #[tokio::test]
    async fn apply_peq_bands_ble_18band_ducks_index7_and_applies_conservative_pre_gain_on_final_frame()
     {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            None,
            Some(mock.clone()),
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();

        let mut bands: Vec<PeqBand> = (0..18)
            .map(|idx| PeqBand::flat(idx, 60 + u16::from(idx) * 200))
            .collect();
        bands[0].gain_db = 4.0;

        let applied = ctrl
            .apply_peq_bands_with_pre_gain(&bands, 48_000.0, Some(-10.0), true)
            .await
            .unwrap();
        assert!((applied - (-10.0)).abs() < 1e-4);
        assert_eq!(mock.current_pre_gain_60th(), -600);

        let f5_frames: Vec<(f32, PeqBand, bool)> = mock
            .gaia_tx_log()
            .into_iter()
            .filter_map(|pdu| mm3a_protocol::gaia::decode_f5_peq_band_request_ext(&pdu).ok())
            .collect();
        assert_eq!(f5_frames.len(), 18, "纯 BLE 应连续下发全部 18 段 PEQ");

        // 越过触发固件 stock_eq_apply 的第 8 段（index=7）及前 17 段期间必须携带防削波预闪避预增益。
        let (pg_idx7, band_idx7, _) = f5_frames[7];
        assert_eq!(band_idx7.index, 7);
        assert!(
            pg_idx7 <= -22.0,
            "index=7 中间帧应携带预闪避预增益（<= -22 dB），实际为 {pg_idx7} dB"
        );
        for (idx, (pg, band, _)) in f5_frames.iter().enumerate().take(17) {
            assert_eq!(usize::from(band.index), idx);
            assert!(
                *pg <= -22.0,
                "第 {idx} 段中间帧应携带预闪避预增益，实际为 {pg} dB"
            );
        }

        // 末帧（index=17）恢复最终保守手动预增益 -10.0 dB，绝不静默丢弃。
        let (pg_last, band_last, _) = f5_frames[17];
        assert_eq!(band_last.index, 17);
        assert!(
            (pg_last - (-10.0)).abs() < 0.05,
            "末帧必须恢复最终 -10.0 dB 预增益，实际为 {pg_last} dB"
        );
    }

    #[tokio::test]
    async fn hid_i2c_reinit_commands_use_extended_read_timeout() {
        use mm3a_transport::{BoxFuture, PhysicalDeviceIdentity};

        struct TimeoutSpyHid {
            inner: InMemoryMockTransport,
            observed_timeouts: Mutex<Vec<u64>>,
        }

        impl HidTransport for TimeoutSpyHid {
            fn write_report<'a>(
                &'a self,
                frame: &'a [u8; HID_REPORT_LEN],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                HidTransport::write_report(&self.inner, frame)
            }

            fn read_report(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
                self.observed_timeouts
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(timeout_ms);
                HidTransport::read_report(&self.inner, timeout_ms)
            }

            fn drain_stale_reports(
                &self,
                max_reads: usize,
            ) -> BoxFuture<'_, Result<usize, TransportError>> {
                HidTransport::drain_stale_reports(&self.inner, max_reads)
            }

            fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
                HidTransport::identity(&self.inner)
            }
        }

        let spy = Arc::new(TimeoutSpyHid {
            inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
            observed_timeouts: Mutex::new(Vec::new()),
        });
        let timing = ControllerTiming {
            query_gap_ms: 0,
            peq_band_delay_ms: 0,
            eq_preset_settle_ms: 0,
            flash_commit_settle_ms: 0,
            open_or_wake_settle_ms: 0,
            ..ControllerTiming::default()
        };
        let ctrl = Mm3aController::with_timing(Some(spy.clone()), None, timing);
        ctrl.probe_capabilities().await.unwrap();

        spy.observed_timeouts.lock().unwrap().clear();
        let mono = ctrl.set_mono_downmix(true).await.unwrap();
        assert!(mono);
        let mono_timeouts = spy.observed_timeouts.lock().unwrap().clone();
        assert!(
            mono_timeouts.iter().any(|&t| t >= 1_200),
            "USB HID mono_downmix 读回超时必须 >= 1,200 ms，实际：{mono_timeouts:?}"
        );

        spy.observed_timeouts.lock().unwrap().clear();
        ctrl.set_lr_reverse(true).await.unwrap();
        let lr_timeouts = spy.observed_timeouts.lock().unwrap().clone();
        assert!(
            lr_timeouts.iter().any(|&t| t >= 1_200),
            "USB HID lr_reverse 读回超时必须 >= 1,200 ms，实际：{lr_timeouts:?}"
        );
    }

    #[tokio::test]
    async fn debug_acm_i2c_write_tolerates_concurrent_c15_ep0_event_after_0xd1_and_still_rejects_nack()
     {
        use mm3a_transport::{BoxFuture, PhysicalDeviceIdentity};

        struct ConcurrentEp0Hid {
            inner: InMemoryMockTransport,
            inject_ep0_after_i2c_write: AtomicBool,
        }

        impl HidTransport for ConcurrentEp0Hid {
            fn write_report<'a>(
                &'a self,
                frame: &'a [u8; HID_REPORT_LEN],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                let is_i2c_write = frame[1] == mm3a_protocol::constants::HID_OP_WRITE
                    && frame[2] == mm3a_protocol::HidCommand::AcousticCalib.as_u8()
                    && frame[4] == crate::debug_guard::HID_DEBUG_SUBOP_ACM_I2C_WRITE;
                let frame_copy = *frame;
                Box::pin(async move {
                    HidTransport::write_report(&self.inner, &frame_copy).await?;
                    if is_i2c_write && self.inject_ep0_after_i2c_write.load(Ordering::Acquire) {
                        // 模拟并发 USB C15 EP0 事件（0xC1）紧随 0xD1/0xDE 入环。
                        self.inner.push_debug_ring_event_for_test(0xC1);
                    }
                    Ok(())
                })
            }

            fn read_report(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
                HidTransport::read_report(&self.inner, timeout_ms)
            }

            fn drain_stale_reports(
                &self,
                max_reads: usize,
            ) -> BoxFuture<'_, Result<usize, TransportError>> {
                HidTransport::drain_stale_reports(&self.inner, max_reads)
            }

            fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
                HidTransport::identity(&self.inner)
            }
        }

        let hid = Arc::new(ConcurrentEp0Hid {
            inner: InMemoryMockTransport::new(FirmwareTrack::V2Debug),
            inject_ep0_after_i2c_write: AtomicBool::new(true),
        });
        let ctrl = Mm3aController::with_timing(
            Some(hid.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        );
        ctrl.probe_capabilities().await.unwrap();

        let req = AcmI2cWriteRequest {
            chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
            page: 0x00,
            reg: 0x40,
            data: vec![0x12],
            acknowledge_crossover_guard: true,
        };
        let res = ctrl
            .debug_acm_i2c_write(&req)
            .await
            .expect("0xD1 后紧跟并发 C15 0xC1 时仍应判定写成功");
        assert!(res.audited);

        // 若窗口内出现 0xDE NACK（即使紧跟 0xC1），仍必须严格报 AcmI2cNack。
        hid.inner
            .inject_acm_i2c_nack(ACM8625S_ADDR_MASTER_RIGHT, 0x00, 0x41);
        let nack_req = AcmI2cWriteRequest {
            chip_addr: ACM8625S_ADDR_MASTER_RIGHT,
            page: 0x00,
            reg: 0x41,
            data: vec![0x34],
            acknowledge_crossover_guard: true,
        };
        let nack_err = ctrl.debug_acm_i2c_write(&nack_req).await.unwrap_err();
        assert!(nack_err.is_acm_i2c_nack());
    }

    #[tokio::test]
    async fn hid_debug_only_error_message_specifies_usb_without_self_contradiction() {
        let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Debug));
        let ctrl = Mm3aController::with_timing(None, Some(ble), ControllerTiming::fast_for_tests());
        ctrl.probe_capabilities().await.unwrap();

        let err = ctrl.debug_agent_status().await.unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("USB-C"),
            "纯 BLE 调调试代理必须明确提示需要 USB-C 连接，实际：{msg}"
        );
        assert!(
            !msg.contains("需要固件轨道 V2Debug"),
            "不得出现自相矛盾的轨道提示，实际：{msg}"
        );
    }

    #[tokio::test]
    async fn cold_start_usb_probe_dedups_concurrent_and_ble_supplement_but_reprobes_after_hotplug()
    {
        use std::sync::atomic::AtomicUsize;

        use mm3a_transport::{BoxFuture, HidTransport, PhysicalDeviceIdentity};

        struct CountingHidTransport {
            inner: InMemoryMockTransport,
            fw_version_reads: AtomicUsize,
        }

        impl CountingHidTransport {
            fn new(track: FirmwareTrack) -> Self {
                Self {
                    inner: InMemoryMockTransport::new(track),
                    fw_version_reads: AtomicUsize::new(0),
                }
            }

            fn probe_count(&self) -> usize {
                self.fw_version_reads.load(Ordering::Acquire)
            }
        }

        impl HidTransport for CountingHidTransport {
            fn write_report<'a>(
                &'a self,
                frame: &'a [u8; HID_REPORT_LEN],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                if frame[0] == 0x4B && frame[2] == HidCommand::FirmwareVersion as u8 {
                    self.fw_version_reads.fetch_add(1, Ordering::AcqRel);
                }
                self.inner.write_report(frame)
            }

            fn read_report(
                &self,
                timeout_ms: u64,
            ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
                self.inner.read_report(timeout_ms)
            }

            fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
                HidTransport::identity(&self.inner)
            }
        }

        let hid1 = Arc::new(CountingHidTransport::new(FirmwareTrack::V2Full));
        let ctrl = Arc::new(Mm3aController::with_timing(
            Some(hid1.clone()),
            None,
            ControllerTiming::fast_for_tests(),
        ));

        // 1. 冷启动并发调用 probe_capabilities_if_needed：锁内双重检查仅执行 1 次 USB 探测。
        let (c1, c2) = tokio::join!(
            ctrl.probe_capabilities_if_needed(),
            ctrl.probe_capabilities_if_needed()
        );
        assert_eq!(c1.unwrap().track, FirmwareTrack::V2Full);
        assert_eq!(c2.unwrap().track, FirmwareTrack::V2Full);
        assert_eq!(hid1.probe_count(), 1, "并发冷启探测必须严格去重为 1 次");
        assert!(!ctrl.needs_capability_probe());

        // 2. 双链路补挂 BLE 与后续卸载 BLE：USB 句柄未变，严禁重复打断重探 USB 轨道。
        let ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        ctrl.attach_ble(ble).await;
        assert!(
            !ctrl.needs_capability_probe(),
            "已有已探测 USB 句柄时补挂 BLE 不得标记能力失效"
        );
        let after_ble = ctrl.probe_capabilities_if_needed().await.unwrap();
        assert_eq!(after_ble.track, FirmwareTrack::V2Full);
        assert_eq!(hid1.probe_count(), 1, "BLE 补链后不得重复执行 USB 探测");

        ctrl.detach_ble().await;
        assert!(!ctrl.needs_capability_probe());
        let _ = ctrl.probe_capabilities_if_needed().await.unwrap();
        assert_eq!(hid1.probe_count(), 1);

        // 3. 系统休眠唤醒后必须重新探测，绝不盲信休眠前缓存。
        ctrl.invalidate_for_sleep();
        assert!(ctrl.needs_capability_probe());
        let _ = ctrl.reactivate();
        let _ = ctrl.probe_capabilities_if_needed().await.unwrap();
        assert_eq!(hid1.probe_count(), 2, "休眠唤醒后必须重新执行 1 次探测");

        // 4. 物理热插拔 / 重启升级固件轨道后（detach_hid -> attach_hid）必须重探新句柄，绝不读脏缓存。
        ctrl.detach_hid().await;
        assert!(ctrl.needs_capability_probe());
        let hid2 = Arc::new(CountingHidTransport::new(FirmwareTrack::V2Debug));
        ctrl.attach_hid(hid2.clone()).await;
        assert!(ctrl.needs_capability_probe());
        let upgraded = ctrl.probe_capabilities_if_needed().await.unwrap();
        assert_eq!(upgraded.track, FirmwareTrack::V2Debug);
        assert_eq!(hid2.probe_count(), 1);
    }
}
