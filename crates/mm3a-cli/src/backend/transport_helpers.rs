//! 原生传输发现、通用十六进制编码、调试环形日志格式化与离线降级快照辅助函数。

use std::fmt::Write as _;
use std::sync::Arc;
#[cfg(any(feature = "native-ble", feature = "native-hid", test))]
use std::time::Duration;

use mm3a_protocol::{
    DebugRingLog, DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, InputSource,
    LedConfig, SleepConfig,
};
use mm3a_transport::{BleTransport, HidTransport};
use serde_json::{Value, json};

use crate::error::CliError;

/// 原生 BLE 扫描短超时（ms），兼顾 macOS `CoreBluetooth` 广播间隔与离线快速返回。
#[cfg(feature = "native-ble")]
pub const DIRECT_BLE_SCAN_TIMEOUT: Duration = Duration::from_millis(2_000);

pub fn native_discovery_disabled() -> bool {
    matches!(
        std::env::var_os("MM3A_DISABLE_NATIVE_DISCOVERY")
            .as_deref()
            .and_then(std::ffi::OsStr::to_str),
        Some("1" | "true")
    )
}

/// 对候选 USB HID 传输句柄按序执行只读 `HID 0x03` 预挂载健康探活，跳过卡死/异常句柄并返回首个健康设备。
#[cfg(any(feature = "native-hid", test))]
pub(super) async fn select_first_healthy_hid(
    candidates: Vec<Arc<dyn HidTransport>>,
    health_timeout: Duration,
) -> Option<Arc<dyn HidTransport>> {
    for transport in candidates {
        if mm3a_daemon::discovery::check_hid_pre_attach_health(transport.as_ref(), health_timeout)
            .await
            .is_ok()
        {
            return Some(transport);
        }
    }
    None
}

#[cfg(feature = "native-hid")]
pub async fn discover_first_native_hid() -> Option<Arc<dyn HidTransport>> {
    // USB HID 枚举与单次打开属于同步系统调用，卸载至 blocking 池避免阻塞异步运行时工作线程。
    let candidates = tokio::task::spawn_blocking(|| {
        let Ok(devices) = mm3a_transport::discover_and_open_mm3a_hid_devices() else {
            return Vec::new();
        };
        devices
            .into_iter()
            .filter(|dev| {
                dev.discovered
                    .identity
                    .verify_usb_device_fail_closed()
                    .is_ok()
            })
            .map(|dev| Arc::new(dev.transport) as Arc<dyn HidTransport>)
            .collect::<Vec<_>>()
    })
    .await
    .ok()?;

    select_first_healthy_hid(
        candidates,
        mm3a_daemon::discovery::DEFAULT_HID_PRE_ATTACH_HEALTH_TIMEOUT,
    )
    .await
}

#[cfg(not(feature = "native-hid"))]
pub async fn discover_first_native_hid() -> Option<Arc<dyn HidTransport>> {
    None
}

/// 单次 BLE 外设建连与 GATT 服务发现的硬超时上限（取消时由 `NativeBleTransport::connect` RAII 守卫清理）。
#[cfg(feature = "native-ble")]
const DIRECT_BLE_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(feature = "native-ble")]
async fn discover_first_native_ble_with_mode(
    mode: mm3a_transport::BleScanMode,
    scan_timeout: Duration,
) -> Option<Arc<dyn BleTransport>> {
    let effective_duration = match mode {
        mm3a_transport::BleScanMode::PassiveCachedOnly => Duration::ZERO,
        mm3a_transport::BleScanMode::Active => scan_timeout,
    };
    let scan_total = effective_duration.saturating_add(Duration::from_secs(8));
    let Ok(Ok(peripherals)) = tokio::time::timeout(
        scan_total,
        mm3a_transport::native_ble::scan_mm3a_ble_peripherals_with_mode(mode, effective_duration),
    )
    .await
    else {
        return None;
    };

    let mut selected: Option<Arc<dyn BleTransport>> = None;
    for item in peripherals {
        if selected.is_some() || item.identity.verify_ble_fail_closed().is_err() {
            mm3a_transport::native_ble::disconnect_discovered_peripheral(&item.peripheral).await;
            continue;
        }
        item.disarm_probe_keepalive();
        if let Ok(Ok(transport)) = tokio::time::timeout(
            DIRECT_BLE_CONNECT_TIMEOUT,
            mm3a_transport::native_ble::NativeBleTransport::connect(
                item.peripheral.clone(),
                item.identity.advertised_name.clone(),
            ),
        )
        .await
        {
            selected = Some(Arc::new(transport) as Arc<dyn BleTransport>);
        } else {
            mm3a_transport::native_ble::disconnect_discovered_peripheral(&item.peripheral).await;
        }
    }
    selected
}

/// 零射频被动检索：优先直接复用 OS 蓝牙栈已连接/缓存的 MM3A BLE 外设（`retrieve_peripherals`），不触发主动扫描。
#[cfg(feature = "native-ble")]
pub async fn discover_first_cached_native_ble() -> Option<Arc<dyn BleTransport>> {
    discover_first_native_ble_with_mode(
        mm3a_transport::BleScanMode::PassiveCachedOnly,
        Duration::ZERO,
    )
    .await
}

#[cfg(not(feature = "native-ble"))]
pub async fn discover_first_cached_native_ble() -> Option<Arc<dyn BleTransport>> {
    None
}

/// 仅在 USB HID 与零射频缓存均未命中时回退至有限时长主动 BLE 扫描（内部仍先检索缓存并用 RAII 守卫停扫）。
#[cfg(feature = "native-ble")]
pub async fn discover_first_active_native_ble() -> Option<Arc<dyn BleTransport>> {
    discover_first_native_ble_with_mode(
        mm3a_transport::BleScanMode::Active,
        DIRECT_BLE_SCAN_TIMEOUT,
    )
    .await
}

#[cfg(not(feature = "native-ble"))]
pub async fn discover_first_active_native_ble() -> Option<Arc<dyn BleTransport>> {
    None
}

pub const fn firmware_label(track: FirmwareTrack) -> &'static str {
    match track {
        FirmwareTrack::Stock125 => "1.2.5",
        FirmwareTrack::V2Lite => "1.2.5-v2-lite",
        FirmwareTrack::V2Full => "1.2.5-v2-full",
        FirmwareTrack::V2Debug => "1.2.5-v2-debug",
    }
}

pub fn conservative_stock_snapshot(track: FirmwareTrack, fw_version: &str) -> DeviceSnapshot {
    let caps = DeviceCapabilities::for_track(track);
    DeviceSnapshot {
        track,
        firmware_version: fw_version.to_owned(),
        source: InputSource::Usb,
        internal_mode: InputSource::Usb.internal_mode(),
        master_volume: 10,
        master_volume_max: caps.master_vol_max,
        muted: false,
        eq_preset: EqPreset::Monitor,
        pre_gain_db: 0.0,
        lr_reverse: false,
        led: LedConfig::default(),
        led_state: None,
        sleep: SleepConfig {
            auto_sleep_enabled: false,
            timeout_sec: 0,
            off_timer_enabled: false,
            off_timer_minutes: 0,
        },
        sample_rate_hz: None,
        ldac_hires: false,
        prompt_tone_muted: false,
        boot_default_source: None,
        usb_keepalive_enabled: false,
        awake: true,
        active_boot_slot: None,
        max_peq_bands: Some(caps.max_peq_bands),
        vu: None,
    }
}

pub fn attach_backend_rev(val: &mut Value, backend: &str, revision: u64) {
    if let Some(obj) = val.as_object_mut() {
        obj.entry("backend".to_owned())
            .or_insert_with(|| json!(backend));
        obj.insert("revision".to_owned(), json!(revision));
    }
}

pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[cfg(feature = "mock")]
pub const fn track_label(track: FirmwareTrack) -> &'static str {
    match track {
        FirmwareTrack::Stock125 => "stock_125",
        FirmwareTrack::V2Lite => "custom_v2_lite",
        FirmwareTrack::V2Full => "custom_v2_full",
        FirmwareTrack::V2Debug => "custom_v2_debug",
    }
}

/// 统一构造 `HID 0x05` 危险操作未确认错误（勘误 E-11）。
pub fn clear_bt_pair_unconfirmed_error() -> CliError {
    CliError::invalid_args(
        "原厂 HID 0x05 会清空蓝牙配对表并立即关机（勘误 E-11），必须传入 --confirm-clear-and-power-off",
        Some(json!({
            "errataRef": "E-11",
            "requiredFlag": "--confirm-clear-and-power-off",
        })),
    )
}

/// 统一将 `HID 0x3E sub 1` 环形日志格式化为 JSON 对象（供直连与 Mock 共享）。
pub fn format_debug_ring_log(backend: &str, ring: DebugRingLog) -> Value {
    let decoded_events: Vec<Value> = ring
        .chronological_entries()
        .into_iter()
        .map(|(slot, raw, evt)| {
            json!({
                "slot": slot,
                "rawByte": raw,
                "rawHex": format!("0x{raw:02X}"),
                "category": evt.category(),
                "name": evt.code_name(),
                "event": evt,
            })
        })
        .collect();
    json!({
        "backend": backend,
        "head": ring.head,
        "entries": ring.entries,
        "entriesHex": bytes_to_hex(&ring.entries),
        "decodedEvents": decoded_events,
    })
}
