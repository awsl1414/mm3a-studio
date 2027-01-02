//! BLE GATT 连接、服务表缓存校验、按需订阅与错误语义映射。

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use btleplug::api::{CharPropFlags, Peripheral as _, WriteType};
use btleplug::platform::Peripheral;
use mm3a_protocol::constants::{
    BLE_ATT_ERR_INSUFFICIENT_AUTH, GAIA_SERVICE_UUID, OTA_SERVICE_UUID,
};
use tokio::sync::Mutex as AsyncMutex;
use tokio::time::timeout;

use super::io::{await_ble_is_connected_with_timeout, duration_to_timeout_ms};
use crate::traits::TransportError;

/// BLE 规范最小合法 ATT MTU（协商未完成或平台返回 0 时保守回退值）。
pub const BLE_MIN_ATT_MTU: usize = 23;
/// 两阶段发现中对空广播服务候选外设执行限时 GATT 探针的单步超时上限。
pub(super) const BLE_GATT_PROBE_TIMEOUT: Duration = Duration::from_millis(3_000);
/// GATT 探针结束后安全断开未通过校验外设的收尾超时上限。
pub(super) const BLE_GATT_PROBE_DISCONNECT_TIMEOUT: Duration = Duration::from_millis(500);
/// BLE `is_connected()` 状态查询硬超时上限。
pub const BLE_IS_CONNECTED_TIMEOUT: Duration = Duration::from_secs(3);
/// BLE 连接、服务发现与特征订阅单步操作硬超时上限。
pub const BLE_CONNECT_OP_TIMEOUT: Duration = Duration::from_secs(5);
/// BLE 显式断开连接硬超时上限。
pub const BLE_DISCONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// FOTA 服务 16-bit 短 UUID（用于向 `CoreBluetooth` 查询系统已连接的 MM3A 外设）。
pub(super) const OTA_SERVICE_UUID_SHORT: u16 = 0xFF12;

/// 将平台报告的 ATT MTU 归一化为有效 MTU（低于 `23 B` 时保守回退 `23 B`）。
pub const fn effective_ble_mtu(reported_mtu: u16) -> usize {
    let mtu = reported_mtu as usize;
    if mtu < BLE_MIN_ATT_MTU {
        BLE_MIN_ATT_MTU
    } else {
        mtu
    }
}

/// 纯函数：判断给定 GATT Service UUID 集合是否包含 MM3A 的 GAIA 服务（`1100`）与 OTA 服务（`FF12`）。
///
/// 返回 `(has_gaia_service, has_ota_service)`；绝不检查广播名称，确保 Fail-Closed。
pub fn filter_mm3a_ble_services(service_uuids: &[&str]) -> (bool, bool) {
    let mut has_gaia = false;
    let mut has_ota = false;
    for uuid in service_uuids {
        let trimmed = uuid.trim();
        if trimmed.eq_ignore_ascii_case(GAIA_SERVICE_UUID) {
            has_gaia = true;
        }
        if trimmed.eq_ignore_ascii_case(OTA_SERVICE_UUID) {
            has_ota = true;
        }
    }
    (has_gaia, has_ota)
}

/// 纯函数：判断已连接外设的本地 GATT 缓存是否已完整包含目标 MM3A 服务与特征，从而跳过重复的 `discover_services`。
pub fn has_cached_mm3a_gatt_table(service_uuids: &[&str], characteristic_count: usize) -> bool {
    if characteristic_count == 0 {
        return false;
    }
    let (has_gaia, has_ota) = filter_mm3a_ble_services(service_uuids);
    has_gaia || has_ota
}

/// 本地 OS 蓝牙连接态探测结果（零射频，仅读本机蓝牙栈内存状态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PeripheralLiveness {
    Connected,
    Disconnected,
    TransientError,
}

pub(super) async fn check_peripheral_is_connected(peripheral: &Peripheral) -> bool {
    await_ble_is_connected_with_timeout(peripheral.is_connected(), BLE_IS_CONNECTED_TIMEOUT).await
}

pub(super) async fn probe_peripheral_liveness(peripheral: &Peripheral) -> PeripheralLiveness {
    match timeout(BLE_IS_CONNECTED_TIMEOUT, peripheral.is_connected()).await {
        Ok(Ok(true)) => PeripheralLiveness::Connected,
        Ok(Ok(false)) => PeripheralLiveness::Disconnected,
        Ok(Err(err)) if is_ble_disconnect_error(&err) => PeripheralLiveness::Disconnected,
        Ok(Err(_)) | Err(_) => PeripheralLiveness::TransientError,
    }
}

pub(super) async fn disconnect_peripheral_best_effort(peripheral: &Peripheral, limit: Duration) {
    let _ = timeout(limit, peripheral.disconnect()).await;
}

pub(super) async fn connect_peripheral_with_timeout(
    peripheral: &Peripheral,
) -> Result<(), TransportError> {
    match timeout(BLE_CONNECT_OP_TIMEOUT, peripheral.connect()).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(TransportError::Io {
            message: format!("BLE 连接外设失败：{err}"),
        }),
        Err(_) => {
            disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT).await;
            Err(TransportError::Timeout {
                timeout_ms: duration_to_timeout_ms(BLE_CONNECT_OP_TIMEOUT),
            })
        }
    }
}

/// 若两阶段探针已保持连接并完成 GATT 服务发现，直接复用本地缓存避免冗余握手；否则强制执行发现。
pub(super) async fn ensure_gatt_services_discovered(
    peripheral: &Peripheral,
    already_connected: bool,
) -> Result<(), TransportError> {
    let cached_service_uuids: Vec<String> = peripheral
        .services()
        .into_iter()
        .map(|svc| svc.uuid.to_string())
        .collect();
    let cached_refs: Vec<&str> = cached_service_uuids.iter().map(String::as_str).collect();
    let cached_char_count = peripheral.characteristics().len();

    if !already_connected || !has_cached_mm3a_gatt_table(&cached_refs, cached_char_count) {
        match timeout(BLE_CONNECT_OP_TIMEOUT, peripheral.discover_services()).await {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT)
                    .await;
                return Err(TransportError::Io {
                    message: format!("BLE 发现 GATT 服务失败：{err}"),
                });
            }
            Err(_) => {
                disconnect_peripheral_best_effort(peripheral, BLE_GATT_PROBE_DISCONNECT_TIMEOUT)
                    .await;
                return Err(TransportError::Timeout {
                    timeout_ms: duration_to_timeout_ms(BLE_CONNECT_OP_TIMEOUT),
                });
            }
        }
    }
    Ok(())
}

pub(super) async fn subscribe_connect_characteristics<GF, GE, DF>(
    subscribe_gaia: Option<GF>,
    limit: Duration,
    on_failure_disconnect: DF,
) -> Result<(), TransportError>
where
    GF: Future<Output = Result<(), GE>>,
    GE: std::fmt::Display,
    DF: Future<Output = ()>,
{
    if let Some(gaia_fut) = subscribe_gaia {
        match timeout(limit, gaia_fut).await {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                on_failure_disconnect.await;
                return Err(TransportError::Io {
                    message: format!("订阅 BLE GAIA TX (1102) 通知失败：{err}"),
                });
            }
            Err(_) => {
                on_failure_disconnect.await;
                return Err(TransportError::Timeout {
                    timeout_ms: duration_to_timeout_ms(limit),
                });
            }
        }
    }
    Ok(())
}

pub(super) async fn ensure_ota_tx_subscribed_with<F, E>(
    connected: &AtomicBool,
    ota_tx_subscribed: &AtomicBool,
    subscribe_lock: &AsyncMutex<()>,
    has_ota_tx: bool,
    limit: Duration,
    subscribe_once: impl FnOnce() -> F,
    map_err: impl FnOnce(&E) -> TransportError,
) -> Result<(), TransportError>
where
    F: Future<Output = Result<(), E>>,
{
    if !connected.load(Ordering::Acquire) {
        return Err(TransportError::Disconnected);
    }
    if ota_tx_subscribed.load(Ordering::Acquire) {
        return Ok(());
    }
    let _guard = subscribe_lock.lock().await;
    if !connected.load(Ordering::Acquire) {
        return Err(TransportError::Disconnected);
    }
    if ota_tx_subscribed.load(Ordering::Acquire) {
        return Ok(());
    }
    if !has_ota_tx {
        return Err(TransportError::Io {
            message: "当前 BLE 外设未暴露 OTA TX (FF14) 特征".to_owned(),
        });
    }
    match timeout(limit, subscribe_once()).await {
        Ok(Ok(())) => {
            ota_tx_subscribed.store(true, Ordering::Release);
            Ok(())
        }
        Ok(Err(err)) => Err(map_err(&err)),
        Err(_) => Err(TransportError::Timeout {
            timeout_ms: duration_to_timeout_ms(limit),
        }),
    }
}

/// 当特征支持 `WRITE` 时优先选用 `WriteType::WithResponse`，确保固件 Guard v2 的 ATT `0x08` 拒绝能被宿主感知。
pub(super) fn select_gaia_write_type(properties: CharPropFlags) -> WriteType {
    if properties.contains(CharPropFlags::WRITE) {
        WriteType::WithResponse
    } else {
        WriteType::WithoutResponse
    }
}

/// 在 `haystack` 中按词尾非字母数字边界匹配 `needle`，防止 `code=8` 误吞 `code=80070490` 等 `WinRT` HRESULT。
fn contains_bounded_token(haystack: &str, needle: &str) -> bool {
    let mut start = 0_usize;
    while let Some(rel) = haystack[start..].find(needle) {
        let abs = start + rel;
        let end = abs + needle.len();
        let next_is_boundary = haystack[end..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_');
        if next_is_boundary {
            return true;
        }
        start = end;
    }
    false
}

/// 识别跨平台 BLE GATT 协议栈（BlueZ / `CoreBluetooth` / WinRT）在 `GAIA_RX (1101)` 写入时返回的
/// Guard v2 非蓝牙背景态 ATT 安全拒绝（ATT `0x08` Insufficient Authorization 及 macOS 上偶尔伴随的
/// ATT `0x05`/`0x0F` Encryption/Authentication 提示）。
///
/// 仅用于已建立连接后的特征写入错误映射，避免误匹配系统级蓝牙隐私权限拒绝文案。
pub(super) fn is_att_insufficient_authorization_error(raw_message: &str) -> bool {
    let lower = raw_message.to_ascii_lowercase();
    lower.contains("insufficient authorization")
        || lower.contains("authorization is insufficient")
        || lower.contains("insufficient encryption")
        || lower.contains("encryption is insufficient")
        || lower.contains("not authorized")
        || lower.contains("notauthorized")
        || contains_bounded_token(&lower, "att error 0x08")
        || contains_bounded_token(&lower, "att 0x08")
        || contains_bounded_token(&lower, "att_err=0x08")
        || contains_bounded_token(&lower, "status: 0x08")
        || contains_bounded_token(&lower, "code: 0x08")
        || contains_bounded_token(&lower, "code=0x08")
        || contains_bounded_token(&lower, "code 8")
        || contains_bounded_token(&lower, "code=8")
}

/// 识别 `btleplug`（`CoreBluetooth` / `BlueZ` / `WinRT`）在外设已断开或句柄失效时返回的断连错误，
/// 使传输层立即翻转连接态并驱逐陈旧外设句柄，避免持续向死句柄写入。
pub(super) fn is_ble_disconnect_error(err: &btleplug::Error) -> bool {
    if matches!(
        err,
        btleplug::Error::NotConnected | btleplug::Error::DeviceNotFound
    ) {
        return true;
    }
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("not connected")
        || lower.contains("disconnected")
        || lower.contains("no longer available")
        || lower.contains("connection closed")
        || lower.contains("connection has timed out")
        || lower.contains("connection was reset")
        || lower.contains("connection aborted")
        || lower.contains("connection abort")
        || lower.contains("peer removed pairing")
        || lower.contains("channel closed")
        || lower.contains("powered off")
        || lower.contains("not powered")
        || lower.contains("radio is off")
        || lower.contains("bluetooth is turned off")
        || lower.contains("bluetooth is off")
        || lower.contains("adapter not available")
        || lower.contains("resetting")
        || lower.contains("unreachable")
        || lower.contains("peripheral is unknown")
        || lower.contains("invalid handle")
        || lower.contains("broken pipe")
}

pub(super) fn map_ota_subscribe_error(err: &btleplug::Error) -> TransportError {
    let raw = err.to_string();
    if is_att_insufficient_authorization_error(&raw) {
        return TransportError::BleAttRejected {
            att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
            operation: "OTA_TX_FF14",
            hint: "设备当前处于非蓝牙输入源背景态，固件 Guard v2 拒绝订阅 OTA TX (FF14) 通知（ATT 0x08）；请先切换至蓝牙模式再启动 OTA",
        };
    }
    if is_ble_disconnect_error(err) {
        return TransportError::Disconnected;
    }
    TransportError::Io {
        message: format!("按需订阅 BLE OTA TX (FF14) 通知失败：{raw}"),
    }
}

pub(super) fn map_gaia_write_error(err: &btleplug::Error) -> TransportError {
    let raw = err.to_string();
    if is_att_insufficient_authorization_error(&raw) {
        return TransportError::BleAttRejected {
            att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
            operation: "GAIA_RX_1101",
            hint: "设备当前处于非蓝牙输入源背景态，固件 Guard v2 拒绝经 BLE 执行蓝牙控制操作（ATT 0x08）；请先切换至蓝牙输入源或通过 USB-C 执行",
        };
    }
    if is_ble_disconnect_error(err) {
        return TransportError::Disconnected;
    }
    TransportError::Io {
        message: format!("写入 BLE GAIA RX (1101) 失败：{raw}"),
    }
}

pub(super) fn map_ota_write_error(err: &btleplug::Error) -> TransportError {
    if is_ble_disconnect_error(err) {
        return TransportError::Disconnected;
    }
    TransportError::Io {
        message: format!("写入 BLE OTA RX (FF15) 失败：{err}"),
    }
}
