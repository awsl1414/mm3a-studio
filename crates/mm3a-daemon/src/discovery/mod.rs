//! 守护进程真实硬件发现源（`NativeDiscoverySource`）与热插拔增量刷新辅助。
//!
//! 委托 `mm3a-transport` 的原生 USB HID（`hidapi`）与 BLE GATT（`btleplug`）发现接口，
//! 严格执行 ADR-007 两级 Fail-Closed 身份校验：无设备、权限受限或适配器不可用时安全降级为空列表，
//! 绝不伪造假连接或静默回退 Mock。

use std::sync::Arc;
use std::time::{Duration, Instant};

mod settle;
#[cfg(test)]
mod tests;

pub use settle::{
    DEFAULT_USB_ATTACH_SETTLE_MS, UsbAttachSettleDecision, UsbAttachSettleGate,
    compute_next_discovery_poll_interval, pending_usb_attach_settle_wait,
};
use settle::{evaluate_global_usb_settle, reset_global_usb_settle};

use mm3a_core::{
    CoreError, DeviceDiscoverySource, DiscoveredDeviceInfo, DiscoveredTransports,
    DiscoveryTransportKind, Mm3aController, ReconnectCoordinator, ReconnectPolicy,
};
use mm3a_transport::{BleTransport, BoxFuture, HidTransport};

/// 原生 BLE GATT 扫描默认持续时长（平衡发现率与启动延迟）。
pub const DEFAULT_NATIVE_BLE_SCAN_TIMEOUT: Duration = Duration::from_millis(1_500);

/// 单次 BLE 外设连接与 GATT 服务发现的硬超时保护。
#[cfg(feature = "native-ble")]
const NATIVE_BLE_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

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
        }
    }

    pub const fn with_ble_scan_timeout(ble_scan_timeout: Duration) -> Self {
        Self { ble_scan_timeout }
    }

    pub const fn ble_scan_timeout(&self) -> Duration {
        self.ble_scan_timeout
    }
}

impl DeviceDiscoverySource for NativeDiscoverySource {
    fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
        let ble_timeout = self.ble_scan_timeout;
        Box::pin(async move {
            let hid_list = discover_and_open_native_hid().await;
            let ble_list = discover_and_open_native_ble(ble_timeout).await;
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
    let Ok(result) = tokio::task::spawn_blocking(|| {
        let Ok(devices) = mm3a_transport::native_hid::discover_mm3a_hid_devices() else {
            return Vec::new();
        };
        let mut opened = Vec::new();
        for dev in devices {
            if dev.identity.verify_usb_device_fail_closed().is_err() {
                continue;
            }
            let Ok(transport) =
                mm3a_transport::native_hid::NativeHidTransport::open_discovered(&dev)
            else {
                continue;
            };
            let unit_key = dev.identity.hid_usb_ancestor_path.as_deref().map_or_else(
                || format!("hid-path:{}", dev.info.path),
                |p| format!("usb-path:{p}"),
            );
            let advertised_name = dev
                .identity
                .advertised_name
                .clone()
                .or_else(|| dev.info.product_string.clone());
            opened.push(OpenedNativeHid {
                unit_key,
                advertised_name,
                transport: Arc::new(transport),
            });
        }
        opened
    })
    .await
    else {
        return Vec::new();
    };
    result
}

#[cfg(not(feature = "native-hid"))]
async fn discover_and_open_native_hid() -> Vec<OpenedNativeHid> {
    Vec::new()
}

#[cfg(feature = "native-ble")]
async fn discover_and_open_native_ble(scan_timeout: Duration) -> Vec<OpenedNativeBle> {
    let total_timeout = scan_timeout.saturating_add(NATIVE_BLE_SCAN_OVERHEAD);
    let Ok(Ok(peripherals)) = tokio::time::timeout(
        total_timeout,
        mm3a_transport::native_ble::scan_mm3a_ble_peripherals(scan_timeout),
    )
    .await
    else {
        return Vec::new();
    };

    let mut opened = Vec::new();
    for item in peripherals {
        if item.identity.verify_ble_fail_closed().is_err() {
            mm3a_transport::native_ble::disconnect_discovered_peripheral(&item.peripheral).await;
            continue;
        }
        let advertised_name = item.identity.advertised_name.clone();
        let unit_key = item
            .identity
            .peripheral_id
            .as_deref()
            .map_or_else(|| "ble-mm3a".to_owned(), |id| format!("ble-id:{id}"));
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
async fn discover_and_open_native_ble(_scan_timeout: Duration) -> Vec<OpenedNativeBle> {
    Vec::new()
}

#[cfg(feature = "native-hid")]
async fn first_mm3a_hid_candidate_key() -> Option<String> {
    tokio::task::spawn_blocking(|| {
        mm3a_transport::native_hid::enumerate_mm3a_hid_devices()
            .ok()
            .and_then(|list| {
                list.into_iter()
                    .map(|dev| {
                        if !dev.path.is_empty() {
                            dev.path
                        } else if let Some(serial) = dev.serial_number {
                            format!("serial:{serial}")
                        } else {
                            format!("iface:{}:{}", dev.interface_number, dev.usage_page)
                        }
                    })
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

#[cfg(feature = "native-hid")]
async fn is_any_mm3a_hid_present() -> Option<bool> {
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
async fn is_any_mm3a_hid_present() -> Option<bool> {
    None
}

async fn attach_first_native_ble(controller: &Arc<Mm3aController>, scan_timeout: Duration) {
    let mut ble_list = discover_and_open_native_ble(scan_timeout).await;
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
pub async fn refresh_native_transports_with_settle(
    controller: &Arc<Mm3aController>,
    source: &NativeDiscoverySource,
    allow_ble_scan: bool,
    bypass_usb_settle: bool,
) -> (bool, Option<Duration>) {
    let (had_hid, had_ble) = controller.transport_status().await;
    let prev_track = controller.track();

    // 1. 清理已断开的 BLE 句柄，并用非侵入式枚举检测已挂载 USB HID 是否被物理拔出。
    let _ = controller.prune_disconnected_ble().await;
    if had_hid && is_any_mm3a_hid_present().await == Some(false) {
        controller.detach_hid().await;
        reset_global_usb_settle();
    }

    let (cur_hid, cur_ble) = controller.transport_status().await;
    let mut attempted_probe = false;
    let hid_candidate = if cur_hid {
        None
    } else {
        first_mm3a_hid_candidate_key().await
    };
    let settle_decision = evaluate_global_usb_settle(
        Instant::now(),
        hid_candidate.as_deref(),
        cur_hid,
        bypass_usb_settle,
    );
    let mut next_settle_remaining = None;

    // 2. 全断开态：按避让闸门决定立即挂载 USB HID 或仅延迟 USB 探测（BLE 可照常扫描）。
    if !cur_hid && !cur_ble {
        match settle_decision {
            UsbAttachSettleDecision::Settling { remaining } => {
                next_settle_remaining = Some(remaining);
                if allow_ble_scan {
                    attach_first_native_ble(controller, source.ble_scan_timeout()).await;
                }
            }
            UsbAttachSettleDecision::Ready => {
                if allow_ble_scan {
                    let coordinator = ReconnectCoordinator::new(
                        Arc::clone(controller),
                        Arc::new(*source),
                        ReconnectPolicy {
                            wake_settle_ms: 0,
                            max_attempts: 1,
                            ..ReconnectPolicy::default()
                        },
                    );
                    let _ = coordinator.scan_and_attach_once().await;
                    attempted_probe = true;
                } else if let Some(first) = discover_and_open_native_hid().await.into_iter().next()
                {
                    controller.attach_hid(first.transport).await;
                    let _ = controller.reactivate();
                }
                if controller.transport_status().await.0 {
                    reset_global_usb_settle();
                }
            }
            UsbAttachSettleDecision::Absent => {
                if allow_ble_scan {
                    attach_first_native_ble(controller, source.ble_scan_timeout()).await;
                }
            }
        }
    } else {
        // 3. 半连接态补齐缺失通道（如先插 USB 后开蓝牙，或纯 BLE 后补插 USB）。
        if !cur_hid {
            match settle_decision {
                UsbAttachSettleDecision::Settling { remaining } => {
                    next_settle_remaining = Some(remaining);
                }
                UsbAttachSettleDecision::Ready => {
                    if let Some(first) = discover_and_open_native_hid().await.into_iter().next() {
                        controller.attach_hid(first.transport).await;
                        reset_global_usb_settle();
                    }
                }
                UsbAttachSettleDecision::Absent => {}
            }
        }
        if !cur_ble && allow_ble_scan {
            attach_first_native_ble(controller, source.ble_scan_timeout()).await;
        }
    }

    let (after_hid, after_ble) = controller.transport_status().await;
    let transport_changed = after_hid != had_hid || after_ble != had_ble;
    if (after_hid || after_ble) && !attempted_probe && controller.needs_capability_probe() {
        // 仅在本次调用尚未探测且能力矩阵失效（新挂 USB / 切回纯 BLE / 上次探针瞬时失败）时补探一次。
        let _ = controller.probe_capabilities_if_needed().await;
    }
    (
        transport_changed || controller.track() != prev_track,
        next_settle_remaining,
    )
}
