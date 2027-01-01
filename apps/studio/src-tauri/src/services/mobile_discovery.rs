//! 移动端原生 BLE 发现与挂载服务。
//!
//! iOS 目标通过 `mm3a-transport/native-ble`（`CoreBluetooth` / `btleplug`）执行两阶段 Fail-Closed
//! GATT 扫描并挂载至 `Mm3aController`；Android 端原生 BLE/USB OTG JNI 驱动尚未接线，
//! 在此显式返回 `false` 保持离线诚实态，绝不伪造已连接状态。

#[cfg(not(desktop))]
use std::sync::Arc;
use std::time::Duration;

#[cfg(not(desktop))]
use mm3a_core::Mm3aController;

/// 移动端后台单次 BLE 扫描窗口（兼顾发现率与功耗）。
#[cfg_attr(desktop, allow(dead_code))]
pub(crate) const DEFAULT_MOBILE_BLE_SCAN_TIMEOUT: Duration = Duration::from_secs(4);

/// iOS 原生 BLE 外设连接与特征发现上限超时。
#[cfg(target_os = "ios")]
pub(crate) const MOBILE_BLE_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// 移动端后台 BLE 扫描门控输入上下文。
#[derive(Debug, Clone, Copy)]
#[cfg_attr(desktop, allow(dead_code))]
pub(crate) struct MobileBleScanContext {
    pub ota_active: bool,
    pub preview_active: bool,
    pub backoff_active: bool,
    pub has_ble: bool,
}

/// 判断当前移动端后台轮询周期是否允许发起 BLE 扫描（OTA、预览、退避期或已有 BLE 链路时跳过）。
#[cfg_attr(desktop, allow(dead_code))]
pub(crate) const fn should_run_mobile_ble_scan(ctx: MobileBleScanContext) -> bool {
    !ctx.ota_active && !ctx.preview_active && !ctx.backoff_active && !ctx.has_ble
}

/// 刷新移动端原生 BLE 传输句柄；返回 BLE 挂载态或固件轨道是否发生变化。
#[cfg(target_os = "ios")]
pub(crate) async fn refresh_mobile_ble_transports(
    controller: &Arc<Mm3aController>,
    scan_timeout: Duration,
) -> bool {
    let (_, had_ble) = controller.transport_status().await;
    let prev_track = controller.track();

    let _ = controller.prune_disconnected_ble().await;
    let (_, cur_ble) = controller.transport_status().await;

    if !cur_ble {
        let total_timeout = scan_timeout.saturating_add(Duration::from_secs(5));
        if let Ok(Ok(peripherals)) = tokio::time::timeout(
            total_timeout,
            mm3a_transport::native_ble::scan_mm3a_ble_peripherals(scan_timeout),
        )
        .await
        {
            let mut attached = false;
            for item in peripherals {
                if attached || item.identity.verify_ble_fail_closed().is_err() {
                    mm3a_transport::native_ble::disconnect_discovered_peripheral(&item.peripheral)
                        .await;
                    continue;
                }
                let advertised_name = item.identity.advertised_name.clone();
                match tokio::time::timeout(
                    MOBILE_BLE_CONNECT_TIMEOUT,
                    mm3a_transport::native_ble::NativeBleTransport::connect(
                        item.peripheral.clone(),
                        advertised_name,
                    ),
                )
                .await
                {
                    Ok(Ok(transport)) => {
                        controller.attach_ble(Arc::new(transport)).await;
                        attached = true;
                    }
                    Ok(Err(err)) => {
                        tracing::warn!(error = %err, "iOS BLE 外设连接失败，已安全断开");
                        mm3a_transport::native_ble::disconnect_discovered_peripheral(
                            &item.peripheral,
                        )
                        .await;
                    }
                    Err(_) => {
                        tracing::warn!("iOS BLE 外设连接超时，已安全断开");
                        mm3a_transport::native_ble::disconnect_discovered_peripheral(
                            &item.peripheral,
                        )
                        .await;
                    }
                }
            }
        }
    }

    let (_, after_ble) = controller.transport_status().await;
    if after_ble && controller.needs_capability_probe() {
        let _ = controller.probe_capabilities_if_needed().await;
    }
    after_ble != had_ble || controller.track() != prev_track
}

/// 非 iOS 移动端占位实现：Android 原生 BLE GATT / USB OTG 插件尚未实现，保持诚实未连接态。
#[cfg(all(not(desktop), not(target_os = "ios")))]
pub(crate) async fn refresh_mobile_ble_transports(
    _controller: &Arc<Mm3aController>,
    _scan_timeout: Duration,
) -> bool {
    tracing::debug!("当前移动平台尚未接线原生 BLE/USB OTG 传输驱动，保持离线诚实态");
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::PlatformCapabilities;

    #[test]
    fn mobile_ble_scan_gate_blocks_ota_preview_backoff_and_connected() {
        let base = MobileBleScanContext {
            ota_active: false,
            preview_active: false,
            backoff_active: false,
            has_ble: false,
        };
        assert!(should_run_mobile_ble_scan(base));
        assert!(!should_run_mobile_ble_scan(MobileBleScanContext {
            ota_active: true,
            ..base
        }));
        assert!(!should_run_mobile_ble_scan(MobileBleScanContext {
            preview_active: true,
            ..base
        }));
        assert!(!should_run_mobile_ble_scan(MobileBleScanContext {
            backoff_active: true,
            ..base
        }));
        assert!(!should_run_mobile_ble_scan(MobileBleScanContext {
            has_ble: true,
            ..base
        }));
    }

    #[test]
    fn android_and_ios_capabilities_do_not_overclaim_usb_hid() {
        assert!(!PlatformCapabilities::for_os("android").supports_usb_hid);
        assert!(!PlatformCapabilities::for_os("ios").supports_usb_hid);
    }
}
