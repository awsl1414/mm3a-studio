//! 守护进程真实硬件发现源（`NativeDiscoverySource`）与热插拔增量刷新辅助。
//!
//! 委托 `mm3a-transport` 的原生 USB HID（`hidapi`）与 BLE GATT（`btleplug`）发现接口，
//! 严格执行 ADR-007 两级 Fail-Closed 身份校验：无设备、权限受限或适配器不可用时安全降级为空列表，
//! 绝不伪造假连接或静默回退 Mock。

use std::sync::Arc;
use std::time::Duration;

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
/// - 物理 USB 拔出或 BLE 链路断开时立即清理失效句柄，确保 `device.list` 返回真实连接态且允许安全 BLE OTA；
/// - 断开态或半连接态时按需重扫并挂载新接入的原生传输句柄，仅在能力矩阵失效时执行唯一一次探测，
///   彻底消除冷启动 USB 建链与 BLE 补链阶段的重复 USB HID 探测。
pub async fn refresh_native_transports(
    controller: &Arc<Mm3aController>,
    source: &NativeDiscoverySource,
    allow_ble_scan: bool,
) -> bool {
    let (had_hid, had_ble) = controller.transport_status().await;
    let prev_track = controller.track();

    // 1. 清理已断开的 BLE 句柄，并用非侵入式枚举检测已挂载 USB HID 是否被物理拔出。
    let _ = controller.prune_disconnected_ble().await;
    if had_hid && is_any_mm3a_hid_present().await == Some(false) {
        controller.detach_hid().await;
    }

    let (cur_hid, cur_ble) = controller.transport_status().await;
    let mut attempted_probe = false;

    // 2. 全断开态：按需通过 ReconnectCoordinator 执行单次探测挂载，或仅挂载快速 USB HID。
    if !cur_hid && !cur_ble {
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
        } else if is_any_mm3a_hid_present().await == Some(true)
            && let Some(first) = discover_and_open_native_hid().await.into_iter().next()
        {
            controller.attach_hid(first.transport).await;
            let _ = controller.reactivate();
        }
    } else {
        // 3. 半连接态补齐缺失通道（如先插 USB 后开蓝牙，或纯 BLE 后补插 USB）。
        if !cur_hid
            && is_any_mm3a_hid_present().await == Some(true)
            && let Some(first) = discover_and_open_native_hid().await.into_iter().next()
        {
            controller.attach_hid(first.transport).await;
        }
        if !cur_ble && allow_ble_scan {
            let mut ble_list = discover_and_open_native_ble(source.ble_scan_timeout()).await;
            if !ble_list.is_empty() {
                let first = ble_list.remove(0);
                controller.attach_ble(first.transport).await;
                for extra in ble_list {
                    let _ = extra.transport.disconnect().await;
                }
            }
        }
    }

    let (after_hid, after_ble) = controller.transport_status().await;
    let transport_changed = after_hid != had_hid || after_ble != had_ble;
    if (after_hid || after_ble) && !attempted_probe && controller.needs_capability_probe() {
        // 仅在本次调用尚未探测且能力矩阵失效（新挂 USB / 切回纯 BLE / 上次探针瞬时失败）时补探一次。
        let _ = controller.probe_capabilities_if_needed().await;
    }
    transport_changed || controller.track() != prev_track
}

#[cfg(test)]
mod tests {
    use mm3a_protocol::FirmwareTrack;
    use mm3a_transport::InMemoryMockTransport;

    use super::*;

    #[test]
    fn combine_pairs_single_hid_and_ble_into_dual_bundle() {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let bundles = combine_discovered_transports(
            vec![OpenedNativeHid {
                unit_key: "usb-path:/sys/devices/usb1/1-2".to_owned(),
                advertised_name: Some("MOONDROP MM3A".to_owned()),
                transport: mock.clone(),
            }],
            vec![OpenedNativeBle {
                unit_key: "ble-id:aa:bb:cc:dd:ee:ff".to_owned(),
                advertised_name: Some("MOONDROP MM3A".to_owned()),
                transport: mock,
            }],
        );
        assert_eq!(bundles.len(), 1);
        assert_eq!(bundles[0].info.transport_kind, DiscoveryTransportKind::Dual);
        assert!(bundles[0].hid.is_some());
        assert!(bundles[0].ble.is_some());
    }

    #[test]
    fn combine_preserves_single_transport_and_empty_fail_closed() {
        assert_eq!(
            combine_discovered_transports(Vec::new(), Vec::new()).len(),
            0
        );

        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ble_only = combine_discovered_transports(
            Vec::new(),
            vec![OpenedNativeBle {
                unit_key: "ble-id:11:22:33:44:55:66".to_owned(),
                advertised_name: Some("MOONDROP MM3A".to_owned()),
                transport: mock,
            }],
        );
        assert_eq!(ble_only.len(), 1);
        assert_eq!(ble_only[0].info.transport_kind, DiscoveryTransportKind::Ble);
        assert!(ble_only[0].hid.is_none());
        assert!(ble_only[0].ble.is_some());
    }

    #[tokio::test]
    async fn hotplug_reconnect_immediately_refreshes_upgraded_firmware_track() {
        use std::sync::Mutex as StdMutex;

        use mm3a_core::ControllerTiming;

        struct DynamicTrackSource {
            next_ble: StdMutex<Option<Arc<InMemoryMockTransport>>>,
        }

        impl DeviceDiscoverySource for DynamicTrackSource {
            fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
                let maybe = self
                    .next_ble
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone();
                Box::pin(async move {
                    let Some(ble) = maybe else {
                        return Ok(Vec::new());
                    };
                    Ok(vec![DiscoveredTransports {
                        info: DiscoveredDeviceInfo {
                            unit_key: "ble-id:mock-mm3a".to_owned(),
                            transport_kind: DiscoveryTransportKind::Ble,
                            advertised_name: Some("MOONDROP MM3A".to_owned()),
                            hid_available: false,
                            ble_available: true,
                        },
                        hid: None,
                        ble: Some(ble),
                    }])
                })
            }
        }

        // 1. 初始连接 Stock125 纯 BLE 设备。
        let stock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let ctrl = Arc::new(Mm3aController::with_timing(
            None,
            Some(stock.clone()),
            ControllerTiming::fast_for_tests(),
        ));
        assert_eq!(
            ctrl.probe_capabilities().await.unwrap().track,
            FirmwareTrack::Stock125
        );

        // 2. 模拟 OTA 重启：旧 Stock125 断开，重启后设备上线为 V2Lite。
        BleTransport::disconnect(&*stock).await.unwrap();
        let lite = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
        let source = Arc::new(DynamicTrackSource {
            next_ble: StdMutex::new(Some(lite.clone())),
        });
        assert!(refresh_transports_with_source(&ctrl, source.clone()).await);
        assert_eq!(ctrl.track(), FirmwareTrack::V2Lite);
        assert!(!ctrl.needs_capability_probe());

        // 3. 模拟再次重启至 V2Full，且首次探针瞬时超时：挂载后标记 capabilities_stale，
        //    下一轮热插拔刷新立即补探并升级至 V2Full（18 段 PEQ）。
        BleTransport::disconnect(&*lite).await.unwrap();
        let full = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        full.set_ble_gaia_timeout(true);
        *source
            .next_ble
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(full.clone());

        let _ = refresh_transports_with_source(&ctrl, source.clone()).await;
        assert!(ctrl.needs_capability_probe());

        full.set_ble_gaia_timeout(false);
        assert!(refresh_transports_with_source(&ctrl, source).await);
        assert_eq!(ctrl.track(), FirmwareTrack::V2Full);
        assert_eq!(ctrl.capabilities().max_peq_bands, 18);
        assert!(!ctrl.needs_capability_probe());
    }

    #[tokio::test]
    async fn refresh_transports_probes_usb_hid_only_once_on_cold_start() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use mm3a_core::ControllerTiming;
        use mm3a_protocol::HidCommand;
        use mm3a_protocol::constants::HID_REPORT_LEN;
        use mm3a_transport::{PhysicalDeviceIdentity, TransportError};

        struct CountingUsbHid {
            inner: InMemoryMockTransport,
            fw_reads: AtomicUsize,
        }

        impl CountingUsbHid {
            fn new(track: FirmwareTrack) -> Self {
                Self {
                    inner: InMemoryMockTransport::new(track),
                    fw_reads: AtomicUsize::new(0),
                }
            }
        }

        impl HidTransport for CountingUsbHid {
            fn write_report<'a>(
                &'a self,
                frame: &'a [u8; HID_REPORT_LEN],
            ) -> BoxFuture<'a, Result<(), TransportError>> {
                if frame[0] == 0x4B && frame[2] == HidCommand::FirmwareVersion as u8 {
                    self.fw_reads.fetch_add(1, Ordering::AcqRel);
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

        struct FixedUsbSource {
            hid: Arc<CountingUsbHid>,
        }

        impl DeviceDiscoverySource for FixedUsbSource {
            fn scan_devices(&self) -> BoxFuture<'_, Result<Vec<DiscoveredTransports>, CoreError>> {
                let hid = Arc::clone(&self.hid);
                Box::pin(async move {
                    Ok(vec![DiscoveredTransports {
                        info: DiscoveredDeviceInfo {
                            unit_key: "usb-path:/mock/usb/mm3a/coldstart".to_owned(),
                            transport_kind: DiscoveryTransportKind::UsbHid,
                            advertised_name: Some("MOONDROP MM3A".to_owned()),
                            hid_available: true,
                            ble_available: false,
                        },
                        hid: Some(hid),
                        ble: None,
                    }])
                })
            }
        }

        let hid = Arc::new(CountingUsbHid::new(FirmwareTrack::V2Full));
        let ctrl = Arc::new(Mm3aController::with_timing(
            None,
            None,
            ControllerTiming::fast_for_tests(),
        ));
        let source = Arc::new(FixedUsbSource {
            hid: Arc::clone(&hid),
        });

        // 冷启动首次挂载：只允许执行 1 次 USB HID 固件轨道探测（消除此前 transport_changed 引发的二次重探）。
        assert!(refresh_transports_with_source(&ctrl, source.clone()).await);
        assert_eq!(ctrl.track(), FirmwareTrack::V2Full);
        assert_eq!(
            hid.fw_reads.load(Ordering::Acquire),
            1,
            "冷启动首次挂载必须仅执行 1 次 USB 探测"
        );

        // 稳态重复刷新与补挂 BLE：均不得再次触发 USB 探测。
        assert!(!refresh_transports_with_source(&ctrl, source.clone()).await);
        ctrl.attach_ble(Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full)))
            .await;
        assert!(!refresh_transports_with_source(&ctrl, source).await);
        assert_eq!(
            hid.fw_reads.load(Ordering::Acquire),
            1,
            "稳态刷新与 BLE 补链后累计 USB 探测次数仍须为 1"
        );
    }
}
