//! 非泛型、单拥有者串行调度的统一双轨 MM3A 硬件控制器核心与生命周期管理。

mod audio;
mod debug;
mod system;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use mm3a_protocol::{DeviceCapabilities, FirmwareTrack, InputSource};
use mm3a_transport::{ActivationFence, BleTransport, HidTransport, TransportError};
use tokio::time::Instant;

use crate::commands;
use crate::error::CoreError;
use crate::probe;
use crate::session::{self, ControllerTiming, SessionGeneration, SessionManager};

/// 最近一次探测到的只读设备身份元数据（随传输句柄热插拔清空）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ProbedDeviceMeta {
    model_name: Option<String>,
    firmware_version: Option<String>,
}

/// 纯 BLE 连续切源冷却状态（独立于 `session.state` 异步锁，避免冷却等待阻塞并发操作）。
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct BleInputSwitchCooldown {
    pub last_switch_at: Option<Instant>,
    pub last_target: Option<InputSource>,
}

/// 非泛型、单拥有者串行调度的统一双轨 MM3A 硬件控制器。
///
/// 持有 `Option<Arc<dyn HidTransport>>` 与 `Option<Arc<dyn BleTransport>>`，支持运行时热插拔替换，
/// 并通过异步互斥锁确保所有 USB HID / BLE GAIA / OTA 事务严格串行执行。
pub struct Mm3aController {
    pub(super) session: SessionManager,
    pub(super) timing: ControllerTiming,
    capabilities: Mutex<DeviceCapabilities>,
    probed_meta: Mutex<ProbedDeviceMeta>,
    /// 运行时热插拔挂载的 USB HID / BLE 句柄无锁原子镜像（供 OTA 独占期间 `transport_status()` 零阻塞读取）。
    pub(super) hid_attached: AtomicBool,
    pub(super) ble_attached: AtomicBool,
    /// 热插拔挂载或传输拓扑变更后置位，提示守护进程尽快复探真实固件轨道。
    pub(super) capabilities_stale: AtomicBool,
    /// 已有经探测确认的健康 BLE 会话时二次挂载 HID 后置位，指示按需非破坏性验证 HID 而不降级能力矩阵。
    pub(super) hid_probe_pending: AtomicBool,
    /// 本控制器实例最近一次成功执行输入源切换的 Unix 毫秒时间戳（用于实例级切源静默保护窗，零跨测试污染）。
    pub(super) last_input_switch_ms: AtomicU64,
    /// 纯 BLE 连续切源冷却追踪器（锁外读取剩余等待时长，绝不持有 `session.state` 睡眠）。
    pub(super) ble_switch_cooldown: Mutex<BleInputSwitchCooldown>,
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
            .field("hid_attached", &self.hid_attached.load(Ordering::Acquire))
            .field("ble_attached", &self.ble_attached.load(Ordering::Acquire))
            .field("capabilities_stale", &self.needs_capability_probe())
            .field(
                "hid_probe_pending",
                &self.hid_probe_pending.load(Ordering::Acquire),
            )
            .field(
                "last_input_switch_ms",
                &self.last_input_switch_ms.load(Ordering::Acquire),
            )
            .field("ble_switch_cooldown", &self.ble_switch_cooldown_snapshot())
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
        let hid_attached = hid.is_some();
        let ble_attached = ble.as_ref().is_some_and(|b| b.is_connected());
        Self {
            session: SessionManager::new(hid, ble),
            timing,
            capabilities: Mutex::new(DeviceCapabilities::for_track(FirmwareTrack::Stock125)),
            probed_meta: Mutex::new(ProbedDeviceMeta::default()),
            hid_attached: AtomicBool::new(hid_attached),
            ble_attached: AtomicBool::new(ble_attached),
            capabilities_stale: AtomicBool::new(true),
            hid_probe_pending: AtomicBool::new(false),
            last_input_switch_ms: AtomicU64::new(0),
            ble_switch_cooldown: Mutex::new(BleInputSwitchCooldown::default()),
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
        self.hid_probe_pending.store(false, Ordering::Release);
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
        let mut st = self.session.state.lock().await;
        if self.session.verify_current_live().is_err() {
            return false;
        }
        let caps = self.capabilities();
        let (alive, evicted) =
            match commands::probe_ble_liveness_locked(&st, &caps, self.timing).await {
                Ok(alive) => (alive, self.take_disconnected_ble_locked(&mut st)),
                Err(err) => (false, self.evict_ble_if_disconnected(&mut st, &err)),
            };
        drop(st);
        if let Some(ble) = evicted {
            let _ = ble.disconnect().await;
        }
        alive
    }

    pub(super) fn clear_ble_switch_cooldown(&self) {
        *self
            .ble_switch_cooldown
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = BleInputSwitchCooldown::default();
    }

    pub(super) fn sync_ble_switch_cooldown(
        &self,
        last_switch_at: Option<Instant>,
        last_target: Option<InputSource>,
    ) {
        *self
            .ble_switch_cooldown
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = BleInputSwitchCooldown {
            last_switch_at,
            last_target,
        };
    }

    pub(super) fn ble_switch_cooldown_snapshot(&self) -> BleInputSwitchCooldown {
        *self
            .ble_switch_cooldown
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn reset_capabilities_conservative(&self) {
        *self
            .capabilities
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            DeviceCapabilities::for_track(FirmwareTrack::Stock125);
        self.clear_probed_meta();
        self.clear_ble_switch_cooldown();
        self.capabilities_stale.store(true, Ordering::Release);
        self.hid_probe_pending.store(false, Ordering::Release);
    }

    pub(super) fn sync_transport_mirrors_locked(&self, st: &session::SessionState) {
        self.hid_attached.store(st.hid.is_some(), Ordering::Release);
        self.ble_attached.store(
            st.ble.as_ref().is_some_and(|ble| ble.is_connected()),
            Ordering::Release,
        );
    }

    pub(super) async fn lock_session_state(
        &self,
    ) -> tokio::sync::MutexGuard<'_, session::SessionState> {
        let mut st = self.session.state.lock().await;
        st.ble_static_cache
            .ensure_generation(self.session.current_bound_generation());
        st
    }

    /// 显式清空纯 BLE 静态配置缓存，使下一次快照读取强制从固件重新拉取静态/低频配置项。
    pub async fn invalidate_ble_static_cache(&self) {
        let mut st = self.lock_session_state().await;
        st.invalidate_ble_static_cache();
    }

    #[cfg(test)]
    pub(crate) async fn volatile_bt_session_state_for_test(&self) -> (bool, bool, Option<bool>) {
        let st = self.session.state.lock().await;
        (
            st.usb_keepalive_ram_armed,
            st.multipoint_labs_enabled,
            st.ldac_enabled,
        )
    }

    /// 运行时热插拔替换 USB HID 传输句柄。
    ///
    /// - 当已有经实机探测确认的健康 BLE 会话（`!needs_capability_probe()`）时，保留既有能力矩阵与元数据
    ///   （杜绝二次挂载异常 HID 引发 `V2Full -> Stock125` 降级闪烁），仅标记 `hid_probe_pending` 待按需核验；
    /// - 否则将能力矩阵重置为保守 `Stock125` 等待实机探测。
    pub async fn attach_hid(&self, hid: Arc<dyn HidTransport>) {
        let mut st = self.session.state.lock().await;
        st.hid = Some(hid);
        st.reset_volatile_bt_session_state();
        st.hid_vu_v21_support
            .store(session::HID_VU_V21_UNKNOWN, Ordering::Release);
        self.sync_transport_mirrors_locked(&st);
        let has_verified_ble =
            st.ble.as_ref().is_some_and(|ble| ble.is_connected()) && !self.needs_capability_probe();
        if has_verified_ble {
            self.hid_probe_pending.store(true, Ordering::Release);
        } else {
            self.reset_capabilities_conservative();
        }
    }

    pub async fn detach_hid(&self) {
        let mut st = self.session.state.lock().await;
        st.hid = None;
        st.reset_volatile_bt_session_state();
        st.hid_vu_v21_support
            .store(session::HID_VU_V21_UNKNOWN, Ordering::Release);
        self.hid_probe_pending.store(false, Ordering::Release);
        self.sync_transport_mirrors_locked(&st);
        if st.ble.is_none() {
            self.reset_capabilities_conservative();
        } else {
            self.clear_probed_meta();
            self.capabilities_stale.store(true, Ordering::Release);
        }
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
            self.clear_ble_switch_cooldown();
            st.reset_volatile_bt_session_state();
            self.sync_transport_mirrors_locked(&st);
            if st.hid.is_none() {
                self.reset_capabilities_conservative();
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
            self.clear_ble_switch_cooldown();
            st.reset_volatile_bt_session_state();
            if st.hid.is_none() {
                self.reset_capabilities_conservative();
            }
            self.last_input_switch_ms.store(0, Ordering::Release);
            let prev = st.ble.take();
            self.sync_transport_mirrors_locked(&st);
            prev
        };
        if let Some(ble) = prev {
            let _ = ble.disconnect().await;
        }
    }

    pub(super) fn take_disconnected_ble_locked(
        &self,
        st: &mut session::SessionState,
    ) -> Option<Arc<dyn BleTransport>> {
        if st.ble.as_ref().is_some_and(|ble| !ble.is_connected()) {
            st.last_ble_input_switch_at = None;
            st.last_ble_input_switch_target = None;
            self.clear_ble_switch_cooldown();
            st.reset_volatile_bt_session_state();
            if st.hid.is_none() {
                self.reset_capabilities_conservative();
            }
            self.last_input_switch_ms.store(0, Ordering::Release);
            let prev = st.ble.take();
            self.sync_transport_mirrors_locked(st);
            prev
        } else {
            None
        }
    }

    /// 当控制命令遇到真实 BLE 断连时，立即从会话槽位驱逐陈旧外设句柄并返回供锁外 `disconnect()` 清理。
    pub(super) fn evict_ble_if_disconnected(
        &self,
        st: &mut session::SessionState,
        err: &CoreError,
    ) -> Option<Arc<dyn BleTransport>> {
        // 严禁将 USB HID 通道传输错误误判为 BLE 断连而连杀健康 BLE 句柄。
        if err.is_hid_transport_error() {
            return self.take_disconnected_ble_locked(st);
        }
        if matches!(err, CoreError::Transport(TransportError::Disconnected)) {
            let prev = st.ble.take();
            st.last_ble_input_switch_at = None;
            st.last_ble_input_switch_target = None;
            self.clear_ble_switch_cooldown();
            st.reset_volatile_bt_session_state();
            if st.hid.is_none() {
                self.reset_capabilities_conservative();
            }
            self.last_input_switch_ms.store(0, Ordering::Release);
            self.sync_transport_mirrors_locked(st);
            prev
        } else {
            self.take_disconnected_ble_locked(st)
        }
    }

    /// 统一收尾可走 BLE 通道的控制/查询操作：在持锁期内同步无锁镜像并驱逐失效 BLE 句柄，锁外调用幂等 `disconnect()`。
    pub(super) async fn finish_ble_op<T>(
        &self,
        mut st: tokio::sync::MutexGuard<'_, session::SessionState>,
        res: Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let evicted = match &res {
            Err(err) => self.evict_ble_if_disconnected(&mut st, err),
            Ok(_) => self.take_disconnected_ble_locked(&mut st),
        };
        if st.hid.is_none() {
            self.hid_probe_pending.store(false, Ordering::Release);
        }
        self.sync_transport_mirrors_locked(&st);
        drop(st);
        if let Some(ble) = evicted {
            let _ = ble.disconnect().await;
        }
        res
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
    ///
    /// 在 OTA 或长事务独占会话锁时，直接返回无锁原子镜像以避免阻塞 Daemon `DeviceList` 与保活探针。
    pub fn transport_status(&self) -> impl Future<Output = (bool, bool)> {
        if let Ok(st) = self.session.state.try_lock() {
            self.sync_transport_mirrors_locked(&st);
            return std::future::ready((
                st.hid.is_some(),
                st.ble.as_ref().is_some_and(|ble| ble.is_connected()),
            ));
        }
        std::future::ready((
            self.hid_attached.load(Ordering::Acquire),
            self.ble_attached.load(Ordering::Acquire),
        ))
    }

    async fn probe_capabilities_locked(
        &self,
        st: &mut session::SessionState,
        preserve_verified_ble_on_hid_fail: bool,
    ) -> Result<DeviceCapabilities, CoreError> {
        let current_gen = self.session.current_bound_generation();
        st.ble_static_cache.ensure_generation(current_gen);
        st.invalidate_ble_static_cache();

        let outcome = if let Some(hid) = st.hid.as_deref() {
            st.hid_vu_v21_support
                .store(session::HID_VU_V21_UNKNOWN, Ordering::Release);
            match probe::probe_via_usb(hid, self.timing).await {
                Ok(outcome) => outcome,
                Err(hid_err)
                    if commands::is_recoverable_hid_transport_error(&hid_err)
                        && st.ble.as_ref().is_some_and(|ble| ble.is_connected()) =>
                {
                    tracing::warn!(
                        error = %hid_err,
                        "USB HID 能力探测失败，仅驱逐异常 HID 句柄并保持健康 BLE 在线"
                    );
                    st.evict_hid();
                    self.hid_probe_pending.store(false, Ordering::Release);
                    self.sync_transport_mirrors_locked(st);
                    if preserve_verified_ble_on_hid_fail && !self.needs_capability_probe() {
                        return Ok(self.capabilities());
                    }
                    let ble = st.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
                    probe::probe_via_ble(ble, self.timing).await?
                }
                Err(err) => return Err(err),
            }
        } else if let Some(ble) = st.ble.as_deref() {
            if preserve_verified_ble_on_hid_fail && !self.needs_capability_probe() {
                self.hid_probe_pending.store(false, Ordering::Release);
                return Ok(self.capabilities());
            }
            probe::probe_via_ble(ble, self.timing).await?
        } else {
            return Err(CoreError::NoTransportConnected);
        };

        st.probed_snapshot = outcome
            .initial_snapshot
            .map(|snapshot| probe::ProbedSnapshotCache {
                generation: current_gen,
                snapshot,
                probed_at: Instant::now(),
                from_ble_compact: outcome.initial_snapshot_from_ble_compact,
            });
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
        self.hid_probe_pending.store(false, Ordering::Release);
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
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let res = self.probe_capabilities_locked(&mut st, false).await;
        self.finish_ble_op(st, res).await
    }

    /// 仅在当前连接代际尚未完成有效能力探测（`needs_capability_probe() == true`）
    /// 或二次挂载 HID 尚待核验时执行探测；通过会话锁内双重检查消除冷启动并发刷新与热插拔补链触发的重复探测。
    pub async fn probe_capabilities_if_needed(&self) -> Result<DeviceCapabilities, CoreError> {
        self.session.verify_current_live()?;
        if !self.needs_capability_probe() && !self.hid_probe_pending.load(Ordering::Acquire) {
            return Ok(self.capabilities());
        }
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let stale = self.needs_capability_probe();
        let hid_pending = self.hid_probe_pending.load(Ordering::Acquire);
        if !stale && !hid_pending {
            return Ok(self.capabilities());
        }
        let res = self
            .probe_capabilities_locked(&mut st, !stale && hid_pending)
            .await;
        self.finish_ble_op(st, res).await
    }

    /// 当已连接的自定义 `v2` 设备尚未核验 `firmware_build_rev`（例如此前在非蓝牙背景态经纯 BLE 探测跳过 `F23 op 0x03`）时，
    /// 安全补探构建修订号并回写控制器能力缓存：
    /// - 优先经健康 USB HID 读取 `HID 0x26 page=1` 尾部构建信息（零 ATT 风险）；
    /// - 否则仅在 BLE 在线且最近实测输入源确认为 [`InputSource::Bluetooth`] 时发送单次 `F23 op 0x03`，
    ///   避免非蓝牙背景态触发旧版 Guard v2 ATT `0x08` 断连，并将断连类错误经 `finish_ble_op` 安全清理与透传。
    pub async fn probe_ble_build_rev_if_unverified(
        &self,
        observed_source: Option<InputSource>,
    ) -> Result<Option<u16>, CoreError> {
        self.session.verify_current_live()?;
        if self.needs_capability_probe() {
            return Ok(None);
        }
        {
            let caps = self.capabilities();
            if caps.track == FirmwareTrack::Stock125 {
                return Ok(None);
            }
            if let Some(rev) = caps.firmware_build_rev {
                return Ok(Some(rev));
            }
        }
        let st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        if self.needs_capability_probe() {
            return Ok(None);
        }
        let caps = self.capabilities();
        if caps.track == FirmwareTrack::Stock125 {
            return Ok(None);
        }
        if let Some(rev) = caps.firmware_build_rev {
            return Ok(Some(rev));
        }

        if let Some(hid) = st.hid.as_deref() {
            match probe::probe_usb_v2_build_rev_once(hid, self.timing.hid_read_timeout_ms).await {
                Ok(Some(rev)) => {
                    self.capabilities
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .firmware_build_rev = Some(rev);
                    return Ok(Some(rev));
                }
                Ok(None) => {}
                Err(err)
                    if commands::is_recoverable_hid_transport_error(&err)
                        && observed_source == Some(InputSource::Bluetooth)
                        && st.ble.as_ref().is_some_and(|b| b.is_connected()) => {}
                Err(err) => return Err(err),
            }
        }

        if observed_source != Some(InputSource::Bluetooth) {
            return Ok(None);
        }
        let Some(ble) = st.ble.as_deref() else {
            return Ok(None);
        };
        if !ble.is_connected() {
            return self
                .finish_ble_op(st, Err(CoreError::Transport(TransportError::Disconnected)))
                .await;
        }
        let mandatory_timeout_ms =
            probe::ble_mandatory_read_timeout_ms(self.timing.hid_read_timeout_ms);
        let res = probe::probe_ble_v2_build_rev(ble, mandatory_timeout_ms).await;
        if let Ok(Some(rev)) = res {
            self.capabilities
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .firmware_build_rev = Some(rev);
        }
        self.finish_ble_op(st, res).await
    }
}
