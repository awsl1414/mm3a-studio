//! 热插拔设备发现抽象与系统休眠/唤醒退避重连协调器。
//!
//! - 通过对象安全 [`DeviceDiscoverySource`] 解耦底层 USB/BLE 枚举，便于 100% 离线确定性单测；
//! - 严格遵循 ADR-007 两级 Fail-Closed 物理/BLE 身份门控，拒绝伪造名称或缺失身份的设备；
//! - 休眠前推进 `ActivationFence` 代际使在途旧请求立即失效，唤醒后等待稳定窗口（默认 `1_000 ms`）
//!   再重采物理身份、重新激活围栏并探测固件能力。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mm3a_protocol::DeviceCapabilities;
use mm3a_transport::{
    BleTransport, BoxFuture, DeactivateOutcome, HidTransport, IdentityRejection, TransportError,
};
use serde::{Deserialize, Serialize};

use crate::Mm3aController;
use crate::error::{CoreError, TransportChannel};
use crate::session::{DEFAULT_OPEN_OR_WAKE_SETTLE_MS, SessionGeneration};

/// 发现到的传输拓扑类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryTransportKind {
    UsbHid,
    Ble,
    Dual,
}

/// 供 UI/CLI/守护进程展示的已发现 MM3A 设备摘要信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredDeviceInfo {
    pub unit_key: String,
    pub transport_kind: DiscoveryTransportKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advertised_name: Option<String>,
    pub hid_available: bool,
    pub ble_available: bool,
}

/// 单台候选 MM3A 设备及其已打开的动态传输句柄。
pub struct DiscoveredTransports {
    pub info: DiscoveredDeviceInfo,
    pub hid: Option<Arc<dyn HidTransport>>,
    pub ble: Option<Arc<dyn BleTransport>>,
}

impl std::fmt::Debug for DiscoveredTransports {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiscoveredTransports")
            .field("info", &self.info)
            .field("has_hid", &self.hid.is_some())
            .field("has_ble", &self.ble.is_some())
            .finish()
    }
}

/// 热插拔与系统电源生命周期事件。
#[derive(Debug)]
pub enum DiscoveryEvent {
    Attached(DiscoveredTransports),
    Detached { unit_key: String },
    SystemSleep,
    SystemWake,
}

/// 对象安全的跨平台设备发现源抽象（支持 USB HID、BLE GATT 与离线测试实现）。
pub trait DeviceDiscoverySource: Send + Sync {
    /// 扫描当前系统可见的候选 MM3A 设备列表。
    fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>>;
}

/// 空发现源（保守 Fail-Closed 默认值，用于无真机/待机环境）。
#[derive(Debug, Default, Clone, Copy)]
pub struct EmptyDiscoverySource;

impl DeviceDiscoverySource for EmptyDiscoverySource {
    fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// 休眠唤醒与热插拔重连策略配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReconnectPolicy {
    /// 系统唤醒后重采物理 USB/BLE 身份前的稳定等待时长（默认 `1_000 ms`）。
    pub wake_settle_ms: u64,
    /// 首次重试退避时长（ms）。
    pub initial_backoff_ms: u64,
    /// 最大退避上限（ms）。
    pub max_backoff_ms: u64,
    /// 单轮唤醒/重连最大探测尝试次数（至少 1 次）。
    pub max_attempts: u32,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            wake_settle_ms: DEFAULT_OPEN_OR_WAKE_SETTLE_MS,
            initial_backoff_ms: 250,
            max_backoff_ms: 5_000,
            max_attempts: 5,
        }
    }
}

impl ReconnectPolicy {
    /// 计算第 `attempt` 次失败后的指数退避等待时长（`attempt` 从 0 起算）。
    pub fn backoff_for_attempt(&self, attempt: u32) -> Duration {
        let shift = attempt.min(16);
        let factor = 1_u64.checked_shl(shift).unwrap_or(u64::MAX);
        let ms = self
            .initial_backoff_ms
            .saturating_mul(factor)
            .min(self.max_backoff_ms);
        Duration::from_millis(ms)
    }
}

/// 重连或热插拔事件处理结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconnectOutcome {
    Connected {
        unit_key: String,
        generation: SessionGeneration,
        capabilities: DeviceCapabilities,
    },
    Disconnected {
        previous_unit_key: Option<String>,
        generation: u64,
    },
    Suspended {
        generation: u64,
    },
    NoEligibleDevice {
        attempts: u32,
    },
}

/// 热插拔发现与休眠/唤醒恢复调度器。
///
/// 协调唯一 [`Mm3aController`] 与 [`DeviceDiscoverySource`]：
/// - 校验所有候选句柄满足两级 Fail-Closed 物理/BLE 身份门控；
/// - 休眠/断连时幂等失活围栏并推进代际；
/// - 唤醒后等待稳定窗口并执行指数退避重连与能力复探。
pub struct ReconnectCoordinator {
    controller: Arc<Mm3aController>,
    source: Arc<dyn DeviceDiscoverySource>,
    policy: ReconnectPolicy,
    active_unit_key: Mutex<Option<String>>,
    /// 序列化热插拔挂载/卸载与休眠事件状态迁移，避免并发探测与休眠交错导致状态撕裂。
    lifecycle_lock: tokio::sync::Mutex<()>,
}

impl std::fmt::Debug for ReconnectCoordinator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReconnectCoordinator")
            .field("policy", &self.policy)
            .field("active_unit_key", &self.active_unit_key())
            .finish_non_exhaustive()
    }
}

impl ReconnectCoordinator {
    pub fn new(
        controller: Arc<Mm3aController>,
        source: Arc<dyn DeviceDiscoverySource>,
        policy: ReconnectPolicy,
    ) -> Self {
        Self {
            controller,
            source,
            policy,
            active_unit_key: Mutex::new(None),
            lifecycle_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn policy(&self) -> ReconnectPolicy {
        self.policy
    }

    pub fn active_unit_key(&self) -> Option<String> {
        self.active_unit_key
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 幂等失活指定旧代际围栏（macOS/Linux 休眠钩子与拔出回调重复触发时安全无副作用）。
    pub fn deactivate_generation(&self, old_gen: SessionGeneration) -> DeactivateOutcome {
        self.controller.fence().deactivate(old_gen.0)
    }

    /// 处理系统休眠事件：立即推进围栏代际并挂起在途旧请求。
    pub fn handle_sleep(&self) -> ReconnectOutcome {
        let generation = self.controller.invalidate_for_sleep();
        tracing::info!(generation, "系统休眠，已推进会话围栏代际");
        ReconnectOutcome::Suspended { generation }
    }

    /// 处理系统唤醒事件：等待 `wake_settle_ms` 后执行退避重连并重采物理身份。
    pub async fn handle_wake_and_reconnect(&self) -> Result<ReconnectOutcome, CoreError> {
        tracing::info!(
            wake_settle_ms = self.policy.wake_settle_ms,
            "系统唤醒，准备等待硬件稳定并执行重连"
        );
        if self.policy.wake_settle_ms > 0 {
            tokio::time::sleep(Duration::from_millis(self.policy.wake_settle_ms)).await;
        }
        self.reconnect_with_backoff().await
    }

    /// 执行一次热插拔或电源生命周期事件调度。
    pub async fn handle_event(&self, event: DiscoveryEvent) -> Result<ReconnectOutcome, CoreError> {
        match event {
            DiscoveryEvent::Attached(bundle) => self.attach_and_probe(bundle).await,
            DiscoveryEvent::Detached { unit_key } => {
                let _lifecycle = self.lifecycle_lock.lock().await;
                let prev = {
                    let mut active = self
                        .active_unit_key
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if active.as_deref() == Some(unit_key.as_str()) {
                        active.take()
                    } else {
                        None
                    }
                };
                if prev.is_none() {
                    return Ok(ReconnectOutcome::Disconnected {
                        previous_unit_key: None,
                        generation: self.controller.fence().state().generation,
                    });
                }

                self.controller.detach_hid().await;
                self.controller.detach_ble().await;
                let generation = self.controller.invalidate_for_sleep();
                Ok(ReconnectOutcome::Disconnected {
                    previous_unit_key: prev,
                    generation,
                })
            }
            DiscoveryEvent::SystemSleep => {
                let _lifecycle = self.lifecycle_lock.lock().await;
                Ok(self.handle_sleep())
            }
            DiscoveryEvent::SystemWake => self.handle_wake_and_reconnect().await,
        }
    }

    /// 扫描发现源并按指数退避策略尝试绑定首个通过 Fail-Closed 身份校验的 MM3A 设备。
    pub async fn reconnect_with_backoff(&self) -> Result<ReconnectOutcome, CoreError> {
        let max_attempts = self.policy.max_attempts.max(1);
        let mut last_err: Option<CoreError> = None;

        for attempt in 0..max_attempts {
            tracing::debug!(
                attempt = attempt + 1,
                max_attempts,
                "扫描并尝试重连 MM3A 设备"
            );
            match self.scan_and_attach_once().await {
                Ok(Some(connected)) => return Ok(connected),
                Ok(None) => {}
                Err(err) => {
                    tracing::warn!(
                        attempt = attempt + 1,
                        error = %err,
                        "MM3A 重连尝试失败"
                    );
                    last_err = Some(err);
                }
            }
            if attempt + 1 < max_attempts {
                let delay = self.policy.backoff_for_attempt(attempt);
                if !delay.is_zero() {
                    tracing::debug!(
                        backoff_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
                        "等待退避后再次重连 MM3A 设备"
                    );
                    tokio::time::sleep(delay).await;
                }
            }
        }

        if let Some(err) = last_err {
            return Err(err);
        }
        Ok(ReconnectOutcome::NoEligibleDevice {
            attempts: max_attempts,
        })
    }

    /// 立即扫描一次发现源并连接首个合法设备（不做退避等待）。
    pub async fn scan_and_attach_once(&self) -> Result<Option<ReconnectOutcome>, CoreError> {
        let candidates = self.source.scan_devices().await?;
        let mut last_identity_err: Option<CoreError> = None;
        for candidate in candidates {
            match verify_candidate_fail_closed(&candidate) {
                Ok(()) => return self.attach_and_probe(candidate).await.map(Some),
                Err(err) => {
                    last_identity_err = Some(err);
                }
            }
        }
        if let Some(err) = last_identity_err {
            return Err(err);
        }
        Ok(None)
    }

    async fn attach_and_probe(
        &self,
        bundle: DiscoveredTransports,
    ) -> Result<ReconnectOutcome, CoreError> {
        verify_candidate_fail_closed(&bundle)?;
        let _lifecycle = self.lifecycle_lock.lock().await;

        match bundle.hid {
            Some(hid) => self.controller.attach_hid(hid).await,
            None => self.controller.detach_hid().await,
        }
        match bundle.ble {
            Some(ble) => self.controller.attach_ble(ble).await,
            None => self.controller.detach_ble().await,
        }

        let unit_key = bundle.info.unit_key;
        let generation = self.controller.reactivate();
        let capabilities = self.probe_with_selective_eviction(&unit_key).await?;

        *self
            .active_unit_key
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(unit_key.clone());
        tracing::info!(
            unit_key = %unit_key,
            generation = generation.0,
            track = ?capabilities.track,
            max_peq_bands = capabilities.max_peq_bands,
            "设备挂载并完成能力探测"
        );

        Ok(ReconnectOutcome::Connected {
            unit_key,
            generation,
            capabilities,
        })
    }

    /// 通道精准驱逐探测：若 `probe_capabilities()` 仍返回单通道错误，仅卸载故障通道并尝试在健康对端通道完成探测，
    /// 严禁因 USB HID 超时或 I/O 异常连杀健康 BLE 句柄（ADR-007 身份拒绝始终 Fail-Closed）。
    async fn probe_with_selective_eviction(
        &self,
        unit_key: &str,
    ) -> Result<DeviceCapabilities, CoreError> {
        let err = match self.controller.probe_capabilities().await {
            Ok(caps) => return Ok(caps),
            Err(err) => err,
        };

        let failed_channel = err.transport_channel();
        let (hid_live, ble_live) = self.controller.transport_status().await;

        if err.is_identity_rejected() {
            match failed_channel {
                Some(TransportChannel::Hid) => self.controller.detach_hid().await,
                Some(TransportChannel::Ble) => self.controller.detach_ble().await,
                None => {
                    self.controller.detach_hid().await;
                    self.controller.detach_ble().await;
                }
            }
            let (still_hid, still_ble) = self.controller.transport_status().await;
            if !still_hid && !still_ble {
                self.set_active_unit_key(None);
            }
            return Err(err);
        }

        if matches!(err, CoreError::BleResponseTimeout { .. }) && ble_live && !hid_live {
            // 仅对“BLE 仍在线且首次探测瞬态超时”保留句柄供下轮补探，并同步写入 active_unit_key，
            // 确保后续 Detached 事件能准确卸载，不会出现 active_unit_key=None 的句柄泄漏。
            self.set_active_unit_key(Some(unit_key.to_owned()));
            return Err(err);
        }

        match failed_channel {
            Some(TransportChannel::Hid) => {
                self.controller.detach_hid().await;
                let (_, ble_peer_live) = self.controller.transport_status().await;
                if ble_peer_live {
                    tracing::warn!(
                        unit_key = %unit_key,
                        error = %err,
                        "HID 探测失败，已精准驱逐 HID 并回落至健康 BLE 重试能力探测"
                    );
                    return self
                        .finalize_peer_probe_after_eviction(unit_key, false)
                        .await;
                }
                self.set_active_unit_key(None);
                Err(err)
            }
            Some(TransportChannel::Ble) => {
                self.controller.detach_ble().await;
                let (hid_peer_live, _) = self.controller.transport_status().await;
                if hid_peer_live {
                    tracing::warn!(
                        unit_key = %unit_key,
                        error = %err,
                        "BLE 探测失败，已精准驱逐 BLE 并保留健康 USB HID 重试能力探测"
                    );
                    return self
                        .finalize_peer_probe_after_eviction(unit_key, true)
                        .await;
                }
                self.set_active_unit_key(None);
                Err(err)
            }
            None => {
                self.controller.detach_hid().await;
                self.controller.detach_ble().await;
                self.set_active_unit_key(None);
                Err(err)
            }
        }
    }

    async fn finalize_peer_probe_after_eviction(
        &self,
        unit_key: &str,
        peer_is_hid: bool,
    ) -> Result<DeviceCapabilities, CoreError> {
        match self.controller.probe_capabilities().await {
            Ok(caps) => Ok(caps),
            Err(peer_err) => {
                let (_, ble_live) = self.controller.transport_status().await;
                if !peer_is_hid
                    && matches!(peer_err, CoreError::BleResponseTimeout { .. })
                    && ble_live
                {
                    self.set_active_unit_key(Some(unit_key.to_owned()));
                } else {
                    if peer_is_hid {
                        self.controller.detach_hid().await;
                    } else {
                        self.controller.detach_ble().await;
                    }
                    self.set_active_unit_key(None);
                }
                Err(peer_err)
            }
        }
    }

    fn set_active_unit_key(&self, key: Option<String>) {
        *self
            .active_unit_key
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = key;
    }
}

/// 严格按 ADR-007 校验候选传输句柄的物理/BLE 身份，缺失或伪造时 Fail-Closed 拒绝。
fn verify_candidate_fail_closed(bundle: &DiscoveredTransports) -> Result<(), CoreError> {
    if bundle.hid.is_none() && bundle.ble.is_none() {
        return Err(CoreError::NoTransportConnected);
    }
    if let Some(hid) = bundle.hid.as_deref() {
        let id = hid.identity().ok_or(TransportError::IdentityRejected(
            IdentityRejection::MissingIdentity,
        ))?;
        id.verify_usb_device_fail_closed()
            .map_err(TransportError::IdentityRejected)?;
    }
    if let Some(ble) = bundle.ble.as_deref() {
        let id = ble.identity().ok_or(TransportError::IdentityRejected(
            IdentityRejection::MissingIdentity,
        ))?;
        id.verify_ble_fail_closed()
            .map_err(TransportError::IdentityRejected)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use mm3a_protocol::FirmwareTrack;
    use mm3a_transport::InMemoryMockTransport;

    use super::*;
    use crate::ControllerTiming;

    struct ScriptedDiscoverySource {
        calls: AtomicU32,
        ready_after_calls: u32,
        track: FirmwareTrack,
        strip_identity: bool,
    }

    impl DeviceDiscoverySource for ScriptedDiscoverySource {
        fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            let ready = n >= self.ready_after_calls;
            let track = self.track;
            let strip = self.strip_identity;
            Box::pin(async move {
                if !ready {
                    return Ok(Vec::new());
                }
                let mut mock = InMemoryMockTransport::new(track);
                if strip {
                    mock = mock.with_hid_identity(None).with_ble_identity(None);
                }
                let arc = Arc::new(mock);
                Ok(vec![DiscoveredTransports {
                    info: DiscoveredDeviceInfo {
                        unit_key: "usb-path:/mock/usb/mm3a/port1".to_owned(),
                        transport_kind: DiscoveryTransportKind::Dual,
                        advertised_name: Some("MOONDROP MM3A".to_owned()),
                        hid_available: true,
                        ble_available: true,
                    },
                    hid: Some(arc.clone()),
                    ble: Some(arc),
                }])
            })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn sleep_wake_backoff_reconnects_and_upgrades_generation_fence() {
        let ctrl = Arc::new(Mm3aController::with_timing(
            None,
            None,
            ControllerTiming::fast_for_tests(),
        ));
        let source = Arc::new(ScriptedDiscoverySource {
            calls: AtomicU32::new(0),
            ready_after_calls: 2, // 前 2 次扫描为空，第 3 次返回真实设备
            track: FirmwareTrack::V2Full,
            strip_identity: false,
        });
        let policy = ReconnectPolicy {
            wake_settle_ms: 1_000,
            initial_backoff_ms: 200,
            max_backoff_ms: 800,
            max_attempts: 4,
        };
        let coord = ReconnectCoordinator::new(ctrl.clone(), source.clone(), policy);

        let initial_gen = ctrl.session_generation();
        let suspended = coord.handle_sleep();
        assert!(matches!(suspended, ReconnectOutcome::Suspended { .. }));

        // 幂等失活旧代际围栏。
        assert!(matches!(
            coord.deactivate_generation(initial_gen),
            DeactivateOutcome::AlreadyInactive { .. }
        ));

        // 唤醒后自动等待 1000 ms 并退避重连成功。
        let outcome = coord.handle_wake_and_reconnect().await.unwrap();
        match outcome {
            ReconnectOutcome::Connected {
                unit_key,
                generation,
                capabilities,
            } => {
                assert_eq!(unit_key, "usb-path:/mock/usb/mm3a/port1");
                assert!(generation.0 > initial_gen.0);
                assert_eq!(capabilities.track, FirmwareTrack::V2Full);
            }
            other => panic!("预期重连成功，实际为 {other:?}"),
        }
        assert_eq!(source.calls.load(Ordering::SeqCst), 3);

        // 拔出事件应卸载句柄并推进围栏代际。
        let detached = coord
            .handle_event(DiscoveryEvent::Detached {
                unit_key: "usb-path:/mock/usb/mm3a/port1".to_owned(),
            })
            .await
            .unwrap();
        assert!(matches!(
            detached,
            ReconnectOutcome::Disconnected {
                previous_unit_key: Some(_),
                ..
            }
        ));
        assert!(coord.active_unit_key().is_none());
    }

    #[tokio::test]
    async fn rejects_spoofed_or_identityless_candidates_fail_closed() {
        let ctrl = Arc::new(Mm3aController::with_timing(
            None,
            None,
            ControllerTiming::fast_for_tests(),
        ));
        let source = Arc::new(ScriptedDiscoverySource {
            calls: AtomicU32::new(0),
            ready_after_calls: 0,
            track: FirmwareTrack::V2Full,
            strip_identity: true,
        });
        let coord = ReconnectCoordinator::new(
            ctrl,
            source,
            ReconnectPolicy {
                wake_settle_ms: 0,
                initial_backoff_ms: 0,
                max_backoff_ms: 0,
                max_attempts: 1,
            },
        );
        let err = coord.scan_and_attach_once().await.unwrap_err();
        assert!(err.is_identity_rejected());
    }
}
