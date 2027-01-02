//! 守护进程真实硬件发现源（`NativeDiscoverySource`）与热插拔增量刷新辅助。
//!
//! 委托 `mm3a-transport` 的原生 USB HID（`hidapi`）与 BLE GATT（`btleplug`）发现接口，
//! 严格执行 ADR-007 两级 Fail-Closed 身份校验：无设备、权限受限或适配器不可用时安全降级为空列表，
//! 绝不伪造假连接或静默回退 Mock。

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

mod ble_policy;
mod hid_quarantine;
mod settle;
#[cfg(test)]
mod tests;

pub use ble_policy::{
    BleDiscoveryAction, BleDiscoveryInput, DISCONNECTED_BLE_BACKOFF_INITIAL,
    DISCONNECTED_BLE_BACKOFF_MAX, DisconnectedBleBackoff, USB_CONNECTED_PASSIVE_BLE_INTERVAL,
    decide_ble_discovery_action,
};
pub use hid_quarantine::{
    DEFAULT_HID_PRE_ATTACH_HEALTH_TIMEOUT, HID_QUARANTINE_BACKOFF_SECS, HidHealthQuarantine,
    canonical_hid_quarantine_key, check_hid_pre_attach_health, clear_hid_health_quarantine,
    is_any_hid_health_quarantined, is_global_hid_quarantined, observe_global_hid_present_keys,
    record_global_hid_failure, record_global_hid_success,
};
pub use settle::{
    DEFAULT_USB_ATTACH_SETTLE_MS, UsbAttachSettleDecision, UsbAttachSettleGate,
    compute_next_discovery_poll_interval, pending_usb_attach_settle_wait,
};
use settle::{evaluate_global_usb_settle, reset_global_usb_settle};

use mm3a_core::{
    CoreError, DeviceDiscoverySource, DiscoveredDeviceInfo, DiscoveredTransports,
    DiscoveryTransportKind, Mm3aController, ReconnectCoordinator, ReconnectPolicy,
};
#[cfg(feature = "native-ble")]
use mm3a_transport::BleScanMode;
use mm3a_transport::{BleTransport, BoxFuture, HidTransport};

/// 原生 BLE GATT 扫描默认持续时长（平衡发现率与启动延迟）。
pub const DEFAULT_NATIVE_BLE_SCAN_TIMEOUT: Duration = Duration::from_millis(1_500);

/// 单次 BLE 外设连接与 GATT 服务发现的硬超时保护（留足建连+服务发现+通知订阅余量，取消时由 RAII 守卫清理）。
#[cfg(feature = "native-ble")]
const NATIVE_BLE_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// BLE 扫描总超时附加余量（含两阶段 GATT 探针，防止系统蓝牙栈阻塞导致守护进程挂起）。
#[cfg(feature = "native-ble")]
const NATIVE_BLE_SCAN_OVERHEAD: Duration = Duration::from_secs(8);

struct OpenedNativeHid {
    unit_key: String,
    advertised_name: Option<String>,
    transport: Arc<dyn HidTransport>,
}

struct OpenedNativeBle {
    unit_key: String,
    advertised_name: Option<String>,
    transport: Arc<dyn BleTransport>,
}

/// 基于 `hidapi` 与 `btleplug` 的跨平台真实 MM3A 设备发现源。
#[derive(Debug, Clone, Copy)]
pub struct NativeDiscoverySource {
    ble_scan_timeout: Duration,
    /// 已发现 USB HID 时是否仍允许发起主动 BLE 扫描（默认 `false`：仅做零射频被动检索）。
    active_ble_even_with_hid: bool,
}

impl Default for NativeDiscoverySource {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeDiscoverySource {
    pub const fn new() -> Self {
        Self {
            ble_scan_timeout: DEFAULT_NATIVE_BLE_SCAN_TIMEOUT,
            active_ble_even_with_hid: false,
        }
    }

    pub const fn with_ble_scan_timeout(ble_scan_timeout: Duration) -> Self {
        Self {
            ble_scan_timeout,
            active_ble_even_with_hid: false,
        }
    }

    pub const fn ble_scan_timeout(&self) -> Duration {
        self.ble_scan_timeout
    }
}

impl DeviceDiscoverySource for NativeDiscoverySource {
    fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
        let ble_timeout = self.ble_scan_timeout;
        let active_ble_even_with_hid = self.active_ble_even_with_hid;
        Box::pin(async move {
            // 先非阻塞检测是否存在未被隔离的 USB HID 候选：若无可用 USB（未插或处于故障隔离期），
            // 直接并发拉起主动 BLE 扫描，严禁将 BLE 串行阻塞在可能卡死的 USB HID 之后。
            let has_unquarantined_hid = first_mm3a_hid_candidate_key().await.is_some();
            let initial_ble_action = if active_ble_even_with_hid || !has_unquarantined_hid {
                BleDiscoveryAction::ActiveScan
            } else {
                BleDiscoveryAction::PassiveCachedOnly
            };
            let (hid_list, mut ble_list) = tokio::join!(
                async {
                    if has_unquarantined_hid {
                        discover_and_open_native_hid().await
                    } else {
                        Vec::new()
                    }
                },
                discover_and_open_native_ble_for_action(initial_ble_action, ble_timeout),
            );
            // 若 USB 候选预挂载探活失败并进入隔离（hid_list 为空），且此前仅执行被动 BLE 检索未命中，
            // 立刻补发一次主动 BLE 扫描，确保秒级回退蓝牙而绝不卡死在离线态。
            if hid_list.is_empty()
                && ble_list.is_empty()
                && initial_ble_action != BleDiscoveryAction::ActiveScan
            {
                ble_list = discover_and_open_native_ble_for_action(
                    BleDiscoveryAction::ActiveScan,
                    ble_timeout,
                )
                .await;
            }
            Ok(combine_discovered_transports(hid_list, ble_list))
        })
    }
}

fn combine_discovered_transports(
    mut hid_list: Vec<OpenedNativeHid>,
    mut ble_list: Vec<OpenedNativeBle>,
) -> Vec<DiscoveredTransports> {
    // 典型单台 MM3A 桌面双模连接（USB HID + BLE GATT 同时在线）合并为一个 Dual 句柄，
    // 确保 `ReconnectCoordinator` 同时挂载双通道而非丢弃 BLE。
    if hid_list.len() == 1 && ble_list.len() == 1 {
        let (Some(hid), Some(ble)) = (hid_list.pop(), ble_list.pop()) else {
            return Vec::new();
        };
        return vec![DiscoveredTransports {
            info: DiscoveredDeviceInfo {
                unit_key: hid.unit_key,
                transport_kind: DiscoveryTransportKind::Dual,
                advertised_name: hid.advertised_name.or(ble.advertised_name),
                hid_available: true,
                ble_available: true,
            },
            hid: Some(hid.transport),
            ble: Some(ble.transport),
        }];
    }

    let mut out = Vec::with_capacity(hid_list.len() + ble_list.len());
    for hid in hid_list {
        out.push(DiscoveredTransports {
            info: DiscoveredDeviceInfo {
                unit_key: hid.unit_key,
                transport_kind: DiscoveryTransportKind::UsbHid,
                advertised_name: hid.advertised_name,
                hid_available: true,
                ble_available: false,
            },
            hid: Some(hid.transport),
            ble: None,
        });
    }
    for ble in ble_list {
        out.push(DiscoveredTransports {
            info: DiscoveredDeviceInfo {
                unit_key: ble.unit_key,
                transport_kind: DiscoveryTransportKind::Ble,
                advertised_name: ble.advertised_name,
                hid_available: false,
                ble_available: true,
            },
            hid: None,
            ble: Some(ble.transport),
        });
    }
    out
}

#[cfg(feature = "native-hid")]
async fn discover_and_open_native_hid() -> Vec<OpenedNativeHid> {
    let Ok(candidates) = tokio::task::spawn_blocking(|| {
        let Ok(devices) = mm3a_transport::discover_and_open_mm3a_hid_devices() else {
            return Vec::new();
        };
        let present_keys: Vec<String> = devices
            .iter()
            .map(|dev| {
                canonical_hid_quarantine_key(
                    &dev.discovered.info.path,
                    dev.discovered.info.serial_number.as_deref(),
                )
            })
            .collect();
        observe_global_hid_present_keys(&present_keys);

        let mut opened = Vec::new();
        for (dev, quarantine_key) in devices.into_iter().zip(present_keys) {
            if is_global_hid_quarantined(&quarantine_key) {
                continue;
            }
            if dev
                .discovered
                .identity
                .verify_usb_device_fail_closed()
                .is_err()
            {
                continue;
            }
            let unit_key = dev
                .discovered
                .identity
                .hid_usb_ancestor_path
                .as_deref()
                .map_or_else(
                    || format!("hid-path:{}", dev.discovered.info.path),
                    |p| format!("usb-path:{p}"),
                );
            let advertised_name = dev
                .discovered
                .identity
                .advertised_name
                .clone()
                .or_else(|| dev.discovered.info.product_string.clone());
            opened.push((
                quarantine_key,
                OpenedNativeHid {
                    unit_key,
                    advertised_name,
                    transport: Arc::new(dev.transport),
                },
            ));
        }
        opened
    })
    .await
    else {
        return Vec::new();
    };

    let mut healthy = Vec::with_capacity(candidates.len());
    for (quarantine_key, opened) in candidates {
        match check_hid_pre_attach_health(
            opened.transport.as_ref(),
            DEFAULT_HID_PRE_ATTACH_HEALTH_TIMEOUT,
        )
        .await
        {
            Ok(()) => {
                record_global_hid_success(&quarantine_key);
                healthy.push(opened);
            }
            Err(_) => {
                let _ = record_global_hid_failure(&quarantine_key);
            }
        }
    }
    healthy
}

#[cfg(not(feature = "native-hid"))]
async fn discover_and_open_native_hid() -> Vec<OpenedNativeHid> {
    Vec::new()
}

#[cfg(feature = "native-ble")]
async fn discover_and_open_native_ble_for_action(
    action: BleDiscoveryAction,
    scan_timeout: Duration,
) -> Vec<OpenedNativeBle> {
    let mode = match action {
        BleDiscoveryAction::Skip => return Vec::new(),
        BleDiscoveryAction::PassiveCachedOnly => BleScanMode::PassiveCachedOnly,
        BleDiscoveryAction::ActiveScan => BleScanMode::Active,
    };
    let effective_duration = match mode {
        BleScanMode::PassiveCachedOnly => Duration::ZERO,
        BleScanMode::Active => scan_timeout,
    };
    let total_timeout = effective_duration.saturating_add(NATIVE_BLE_SCAN_OVERHEAD);
    let Ok(Ok(peripherals)) = tokio::time::timeout(
        total_timeout,
        mm3a_transport::native_ble::scan_mm3a_ble_peripherals_with_mode(mode, effective_duration),
    )
    .await
    else {
        return Vec::new();
    };

    let mut opened = Vec::new();
    for item in peripherals {
        // 单拥有者守护进程仅挂载首个合法 BLE 句柄，其余候选立即显式断连释放，避免空开多余连接。
        if !opened.is_empty() || item.identity.verify_ble_fail_closed().is_err() {
            mm3a_transport::native_ble::disconnect_discovered_peripheral(&item.peripheral).await;
            continue;
        }
        let advertised_name = item.identity.advertised_name.clone();
        let unit_key = item
            .identity
            .peripheral_id
            .as_deref()
            .map_or_else(|| "ble-mm3a".to_owned(), |id| format!("ble-id:{id}"));
        item.disarm_probe_keepalive();
        let Ok(Ok(transport)) = tokio::time::timeout(
            NATIVE_BLE_CONNECT_TIMEOUT,
            mm3a_transport::native_ble::NativeBleTransport::connect(
                item.peripheral.clone(),
                advertised_name.clone(),
            ),
        )
        .await
        else {
            mm3a_transport::native_ble::disconnect_discovered_peripheral(&item.peripheral).await;
            continue;
        };
        opened.push(OpenedNativeBle {
            unit_key,
            advertised_name,
            transport: Arc::new(transport),
        });
    }
    opened
}

#[cfg(not(feature = "native-ble"))]
async fn discover_and_open_native_ble_for_action(
    _action: BleDiscoveryAction,
    _scan_timeout: Duration,
) -> Vec<OpenedNativeBle> {
    Vec::new()
}

#[cfg(feature = "native-hid")]
async fn first_mm3a_hid_candidate_key() -> Option<String> {
    tokio::task::spawn_blocking(|| {
        mm3a_transport::native_hid::enumerate_mm3a_hid_devices()
            .ok()
            .and_then(|list| {
                let all_keys: Vec<String> = list
                    .into_iter()
                    .map(|dev| {
                        let base_path = if dev.path.is_empty() {
                            format!("iface:{}:{}", dev.interface_number, dev.usage_page)
                        } else {
                            dev.path
                        };
                        canonical_hid_quarantine_key(&base_path, dev.serial_number.as_deref())
                    })
                    .collect();
                observe_global_hid_present_keys(&all_keys);
                // 隔离期内的故障 USB HID 视为不可用，立刻解锁 BLE 主动扫描并防止每 3 秒重复挂载。
                all_keys
                    .into_iter()
                    .filter(|key| !is_global_hid_quarantined(key))
                    .min()
            })
    })
    .await
    .ok()
    .flatten()
}

#[cfg(not(feature = "native-hid"))]
async fn first_mm3a_hid_candidate_key() -> Option<String> {
    None
}

/// 非侵入式检查当前操作系统枚举表中是否存在任意 MM3A USB HID 接口（供单链超时判别物理拔出）。
#[cfg(feature = "native-hid")]
pub async fn is_any_mm3a_hid_present() -> Option<bool> {
    tokio::task::spawn_blocking(|| {
        mm3a_transport::native_hid::enumerate_mm3a_hid_devices()
            .ok()
            .map(|list| !list.is_empty())
    })
    .await
    .ok()
    .flatten()
}

#[cfg(not(feature = "native-hid"))]
pub async fn is_any_mm3a_hid_present() -> Option<bool> {
    None
}

async fn attach_first_native_ble_for_action(
    controller: &Arc<Mm3aController>,
    action: BleDiscoveryAction,
    scan_timeout: Duration,
) {
    if action == BleDiscoveryAction::Skip {
        return;
    }
    let mut ble_list = discover_and_open_native_ble_for_action(action, scan_timeout).await;
    if !ble_list.is_empty() {
        let first = ble_list.remove(0);
        controller.attach_ble(first.transport).await;
        for extra in ble_list {
            let _ = extra.transport.disconnect().await;
        }
    }
}

/// 通过通用发现源执行一次断连清理、重连挂载与能力轨道复探，返回连接态或固件轨道是否发生变化。
///
/// 供离线热插拔重连测试与真实硬件热插拔轮询共用，确保设备重启切换轨道（如 `1.2.5 -> v2-lite -> v2-full`）
/// 后无需等待手动 `device.probe` 即可立即刷新最新轨道。
pub async fn refresh_transports_with_source(
    controller: &Arc<Mm3aController>,
    source: Arc<dyn DeviceDiscoverySource>,
) -> bool {
    let (had_hid, had_ble) = controller.transport_status().await;
    let prev_track = controller.track();

    let _ = controller.prune_disconnected_ble().await;
    let (cur_hid, cur_ble) = controller.transport_status().await;

    let mut attempted_probe = false;
    if !cur_hid && !cur_ble {
        let coordinator = ReconnectCoordinator::new(
            Arc::clone(controller),
            source,
            ReconnectPolicy {
                wake_settle_ms: 0,
                max_attempts: 1,
                ..ReconnectPolicy::default()
            },
        );
        let _ = coordinator.scan_and_attach_once().await;
        attempted_probe = true;
    }

    let (after_hid, after_ble) = controller.transport_status().await;
    let transport_changed = after_hid != had_hid || after_ble != had_ble;
    if (after_hid || after_ble) && !attempted_probe && controller.needs_capability_probe() {
        let _ = controller.probe_capabilities_if_needed().await;
    }

    transport_changed || controller.track() != prev_track
}

/// 按当前传输挂载态增量刷新真实 USB HID / BLE 连接，返回挂载状态或固件轨道是否发生变化。
///
/// 后台自动发现默认启用 `800 ms` 非阻塞 USB 建流避让窗口，避免与系统音频驱动启动竞争单核 RV32 主循环。
pub async fn refresh_native_transports(
    controller: &Arc<Mm3aController>,
    source: &NativeDiscoverySource,
    allow_ble_scan: bool,
) -> bool {
    refresh_native_transports_with_settle(controller, source, allow_ble_scan, false)
        .await
        .0
}

/// 与 [`refresh_native_transports`] 相同，但支持显式 `bypass_usb_settle`（供用户手动重连/刷新立即跳过等待），
/// 并返回 `(changed, next_usb_settle_remaining)` 以便调用方缩短下次唤醒间隔。
///
/// BLE 扫描卫生策略（BUG-H1）：
/// - 当 USB HID 已连接且处于常规后台轮询（`cur_hid && !cur_ble && !bypass_usb_settle`）时，
///   仅尝试零射频 OS 缓存检索（`retrieve_peripherals`），绝不触发主动 `start_scan`；
/// - 仅在全断开态（`!cur_hid && !cur_ble && allow_ble_scan`）或显式用户刷新/主动交接
///   （`bypass_usb_settle && allow_ble_scan`）时允许主动扫描。
pub async fn refresh_native_transports_with_settle(
    controller: &Arc<Mm3aController>,
    source: &NativeDiscoverySource,
    allow_ble_scan: bool,
    bypass_usb_settle: bool,
) -> (bool, Option<Duration>) {
    let scan_timeout = source.ble_scan_timeout();
    refresh_native_transports_with_hooks(
        controller,
        allow_ble_scan,
        bypass_usb_settle,
        is_any_mm3a_hid_present,
        first_mm3a_hid_candidate_key,
        |candidate, cur_hid, bypass| {
            evaluate_global_usb_settle(Instant::now(), candidate, cur_hid, bypass)
        },
        reset_global_usb_settle,
        || async {
            discover_and_open_native_hid()
                .await
                .into_iter()
                .next()
                .map(|h| h.transport)
        },
        |action| attach_first_native_ble_for_action(controller, action, scan_timeout),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn refresh_native_transports_with_hooks<
    Hp,
    HpF,
    Hc,
    HcF,
    Ev,
    Rs,
    Dh,
    DhF,
    Ab,
    AbF,
>(
    controller: &Arc<Mm3aController>,
    allow_ble_scan: bool,
    bypass_usb_settle: bool,
    check_hid_present: Hp,
    find_hid_candidate: Hc,
    mut eval_usb_settle: Ev,
    mut reset_usb_settle: Rs,
    discover_first_hid: Dh,
    mut attach_ble_with_action: Ab,
) -> (bool, Option<Duration>)
where
    Hp: FnOnce() -> HpF,
    HpF: Future<Output = Option<bool>>,
    Hc: FnOnce() -> HcF,
    HcF: Future<Output = Option<String>>,
    Ev: FnMut(Option<&str>, bool, bool) -> UsbAttachSettleDecision,
    Rs: FnMut(),
    Dh: FnOnce() -> DhF,
    DhF: Future<Output = Option<Arc<dyn HidTransport>>>,
    Ab: FnMut(BleDiscoveryAction) -> AbF,
    AbF: Future<Output = ()>,
{
    let (had_hid, had_ble) = controller.transport_status().await;
    let prev_track = controller.track();

    // 1. 清理已断开的 BLE 句柄，并用非侵入式枚举检测已挂载 USB HID 是否被物理拔出。
    let _ = controller.prune_disconnected_ble().await;
    if had_hid && check_hid_present().await == Some(false) {
        controller.detach_hid().await;
        reset_usb_settle();
    }

    let (cur_hid, cur_ble) = controller.transport_status().await;
    let ble_action = decide_ble_discovery_action(BleDiscoveryInput {
        cur_hid,
        cur_ble,
        allow_ble_scan,
        bypass_usb_settle,
    });
    let hid_candidate = if cur_hid {
        None
    } else {
        find_hid_candidate().await
    };
    let settle_decision = eval_usb_settle(hid_candidate.as_deref(), cur_hid, bypass_usb_settle);
    let mut next_settle_remaining = None;

    // 2. 全断开态：USB HID 预挂载探活与 BLE 发现并发执行（tokio::join!），
    //    严禁让卡死的 USB HID 串行阻塞 BLE 连接；USB 被隔离或探活失败时立即放行 BLE ActiveScan。
    if !cur_hid && !cur_ble {
        match settle_decision {
            UsbAttachSettleDecision::Settling { remaining } => {
                next_settle_remaining = Some(remaining);
                if ble_action != BleDiscoveryAction::Skip {
                    attach_ble_with_action(ble_action).await;
                }
            }
            UsbAttachSettleDecision::Ready => {
                let (hid_opt, ()) = tokio::join!(discover_first_hid(), async {
                    if ble_action != BleDiscoveryAction::Skip {
                        attach_ble_with_action(ble_action).await;
                    }
                });
                if let Some(hid) = hid_opt {
                    controller.attach_hid(hid).await;
                    let _ = controller.reactivate();
                    reset_usb_settle();
                } else if controller.transport_status().await.1 {
                    let _ = controller.reactivate();
                }
            }
            UsbAttachSettleDecision::Absent => {
                if ble_action != BleDiscoveryAction::Skip {
                    attach_ble_with_action(ble_action).await;
                }
                if controller.transport_status().await.1 {
                    let _ = controller.reactivate();
                }
            }
        }
    } else {
        // 3. 半连接态补齐缺失通道：USB 在线常规轮询仅允许 PassiveCachedOnly，严禁主动射频扫描；
        //    纯 BLE 在线时若 USB 候选已隔离则 `settle_decision == Absent`，保持 BLE 零抖动稳定在线。
        if !cur_hid {
            match settle_decision {
                UsbAttachSettleDecision::Settling { remaining } => {
                    next_settle_remaining = Some(remaining);
                }
                UsbAttachSettleDecision::Ready => {
                    if let Some(hid) = discover_first_hid().await {
                        controller.attach_hid(hid).await;
                        reset_usb_settle();
                    }
                }
                UsbAttachSettleDecision::Absent => {}
            }
        }
        if !cur_ble && ble_action != BleDiscoveryAction::Skip {
            attach_ble_with_action(ble_action).await;
        }
    }

    let (after_hid, after_ble) = controller.transport_status().await;
    let transport_changed = after_hid != had_hid || after_ble != had_ble;
    (
        transport_changed || controller.track() != prev_track,
        next_settle_remaining,
    )
}
