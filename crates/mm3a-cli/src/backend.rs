//! `DeviceBackend` 抽象与三种实现：`DirectBackend`、`DaemonRpcBackend`（复用 `mm3a-daemon` 跨平台客户端）与 `MockBackend`。

use std::fmt::Write as _;
use std::future::Future;
use std::path::PathBuf;
#[cfg(any(feature = "native-hid", feature = "native-ble"))]
use std::sync::Arc;
#[cfg(feature = "native-ble")]
use std::time::Duration;

use clap::ValueEnum;
use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, ClearBtPairConfirmation, Mm3aController,
    PreGainWritePurpose, RamSnapshotRegion, validate_acm_i2c_read, validate_acm_i2c_write_request,
};
use mm3a_daemon::{DaemonRpcBackend as InnerDaemonRpcBackend, default_daemon_endpoint};
#[cfg(feature = "mock")]
use mm3a_protocol::constants::{HID_DEBUG_AGENT_RING_LOG_LEN, HID_REPORT_LEN, MASTER_VOL_MAX};
#[cfg(test)]
use mm3a_protocol::switch_persistence_policy;
use mm3a_protocol::{
    BootConfig, DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, InputSource,
    LedConfig, MuteAction, PeqBand, PersistenceMode, SleepConfig, StereoVuTelemetry, VolumeCommand,
    gaia, hid,
};
#[cfg(any(test, feature = "mock"))]
use mm3a_protocol::{SwitchFeature, switch_persistence_policy_for_track};
#[cfg(feature = "mock")]
use mm3a_protocol::{
    V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_PROMPT_TONE_MUTED,
    encode_pre_gain_q88_strict, recommended_pre_gain_db,
};
#[cfg(feature = "native-ble")]
use mm3a_transport::BleTransport;
#[cfg(feature = "native-hid")]
use mm3a_transport::HidTransport;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::CliError;

// 避免未在常量模块中公开的字面量魔数重复书写。
#[cfg(feature = "mock")]
mod local_consts {
    pub const BT_GAME_MODE_LATENCY_MS: u16 = 60;
    pub const BT_NORMAL_MODE_LATENCY_MS: u16 = 180;
}

/// 在单线程 Tokio 运行时中执行异步调用（无 `unsafe` / 无 `unwrap` / 支持网络与 UDS/NamedPipe I/O）。
pub fn run_async<F: Future>(future: F) -> Result<F::Output, CliError> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| CliError::internal_error(format!("初始化异步运行时失败：{err}")))?;
    Ok(rt.block_on(future))
}

/// 后端接入模式（`--backend`）。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BackendMode {
    #[default]
    Auto,
    Direct,
    Daemon,
    Mock,
}

/// 离线 `MockBackend` 可模拟的固件能力轨道。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum MockTrackArg {
    Stock125,
    V2lite,
    #[default]
    V2full,
    V2debug,
}

impl From<MockTrackArg> for FirmwareTrack {
    fn from(arg: MockTrackArg) -> Self {
        match arg {
            MockTrackArg::Stock125 => Self::Stock125,
            MockTrackArg::V2lite => Self::V2Lite,
            MockTrackArg::V2full => Self::V2Full,
            MockTrackArg::V2debug => Self::V2Debug,
        }
    }
}

/// `device set-pre-gain --purpose` 写入意图，对应 `mm3a-core::PreGainWritePurpose`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PreGainPurposeArg {
    Volume,
    PeqHeadroom,
}

impl From<PreGainPurposeArg> for PreGainWritePurpose {
    fn from(value: PreGainPurposeArg) -> Self {
        match value {
            PreGainPurposeArg::Volume => Self::InteractiveVolume,
            PreGainPurposeArg::PeqHeadroom => Self::PeqHeadroom,
        }
    }
}

/// 输入源 CLI 参数（同时兼容 `bluetooth` 与历史简写 `bt`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SourceArg {
    #[value(alias = "bt")]
    Bluetooth,
    Usb,
    Aux,
    Optical,
    Coax,
}

impl From<SourceArg> for InputSource {
    fn from(value: SourceArg) -> Self {
        match value {
            SourceArg::Bluetooth => Self::Bluetooth,
            SourceArg::Usb => Self::Usb,
            SourceArg::Aux => Self::Aux,
            SourceArg::Optical => Self::Optical,
            SourceArg::Coax => Self::Coax,
        }
    }
}

/// `peq preset` CLI 参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum EqPresetArg {
    Monitor,
    Music,
    Cinema,
    Game,
    Custom,
}

impl From<EqPresetArg> for EqPreset {
    fn from(value: EqPresetArg) -> Self {
        match value {
            EqPresetArg::Monitor => Self::Monitor,
            EqPresetArg::Music => Self::Music,
            EqPresetArg::Cinema => Self::Cinema,
            EqPresetArg::Game => Self::Game,
            EqPresetArg::Custom => Self::CustomPeq,
        }
    }
}

/// 通用 `on` / `off` 开关参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ToggleArg {
    On,
    Off,
}

impl ToggleArg {
    pub const fn as_bool(self) -> bool {
        matches!(self, Self::On)
    }
}

/// 静音状态 CLI 参数（支持 `on` / `off` / `toggle`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum MuteArg {
    On,
    Off,
    Toggle,
}

impl From<MuteArg> for MuteAction {
    fn from(value: MuteArg) -> Self {
        match value {
            MuteArg::On => Self::Mute,
            MuteArg::Off => Self::Unmute,
            MuteArg::Toggle => Self::Toggle,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceProbeResult {
    pub backend: String,
    pub track: FirmwareTrack,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware_version: Option<String>,
    pub capabilities: DeviceCapabilities,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatusResult {
    pub backend: String,
    pub track: FirmwareTrack,
    pub connected: bool,
    pub capabilities: DeviceCapabilities,
    pub snapshot: DeviceSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceMutationResult {
    pub backend: String,
    pub track: FirmwareTrack,
    pub action: String,
    pub applied: bool,
    pub transport_frame_hex: String,
    pub snapshot: DeviceSnapshot,
}

/// 面向 CLI 与本地守护进程的统一同步设备访问后端抽象。
#[allow(clippy::too_many_arguments)]
pub trait DeviceBackend {
    fn name(&self) -> &'static str;
    fn probe(&mut self) -> Result<DeviceProbeResult, CliError>;
    fn status(&mut self) -> Result<DeviceStatusResult, CliError> {
        let probe = self.probe()?;
        let snapshot = self.snapshot()?;
        Ok(DeviceStatusResult {
            backend: probe.backend,
            track: probe.track,
            connected: true,
            capabilities: probe.capabilities,
            snapshot,
        })
    }
    fn snapshot(&mut self) -> Result<DeviceSnapshot, CliError>;
    fn read_vu_telemetry(&mut self) -> Result<StereoVuTelemetry, CliError>;
    fn set_source(&mut self, source: InputSource) -> Result<DeviceMutationResult, CliError>;
    #[cfg(test)]
    fn set_lr(&mut self, reversed: bool) -> Result<DeviceMutationResult, CliError> {
        self.set_lr_with_persistence(
            reversed,
            switch_persistence_policy(SwitchFeature::LrReverse).default_mode(),
        )
    }
    fn set_lr_with_persistence(
        &mut self,
        reversed: bool,
        persistence: PersistenceMode,
    ) -> Result<DeviceMutationResult, CliError>;
    fn set_lr_balance(
        &mut self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> Result<Value, CliError>;
    fn set_mono_downmix(&mut self, enabled: bool) -> Result<Value, CliError>;
    fn set_pre_gain(
        &mut self,
        db: f32,
        purpose: PreGainPurposeArg,
    ) -> Result<DeviceMutationResult, CliError>;
    fn apply_volume_command(
        &mut self,
        cmd: VolumeCommand,
    ) -> Result<DeviceMutationResult, CliError>;
    #[cfg(test)]
    fn set_volume(
        &mut self,
        volume: u8,
        mute: Option<bool>,
    ) -> Result<DeviceMutationResult, CliError> {
        self.apply_volume_command(VolumeCommand::Absolute {
            level: volume,
            mute: MuteAction::from_opt_bool(mute),
            persistence: switch_persistence_policy(SwitchFeature::MasterVolume).default_mode(),
        })
    }
    #[cfg(test)]
    fn set_mute(&mut self, muted: bool) -> Result<DeviceMutationResult, CliError> {
        self.apply_volume_command(VolumeCommand::MuteOnly(MuteAction::from_opt_bool(Some(
            muted,
        ))))
    }
    #[cfg(test)]
    fn set_auto_sleep(&mut self, enabled: bool) -> Result<DeviceMutationResult, CliError> {
        self.set_auto_sleep_with_persistence(
            enabled,
            switch_persistence_policy(SwitchFeature::AutoSleep).default_mode(),
        )
    }
    fn set_auto_sleep_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<DeviceMutationResult, CliError>;
    #[cfg(test)]
    fn set_sleep(&mut self, enabled: bool, timeout_sec: u16) -> Result<Value, CliError> {
        self.set_sleep_with_persistence(
            enabled,
            timeout_sec,
            switch_persistence_policy(SwitchFeature::AutoSleep).default_mode(),
        )
    }
    fn set_sleep_with_persistence(
        &mut self,
        enabled: bool,
        timeout_sec: u16,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError>;
    fn set_led_config(&mut self, cfg: LedConfig) -> Result<Value, CliError>;
    fn set_boot_config_with_persistence(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> Result<BootConfig, CliError>;
    fn set_ldac(&mut self, enabled: bool) -> Result<Value, CliError>;
    fn set_bt_game_mode_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError>;
    fn bt_enter_pairing(&mut self) -> Result<Value, CliError>;
    fn bt_clear_pdl(&mut self) -> Result<Value, CliError>;
    #[cfg(test)]
    fn set_multipoint_labs(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<Value, CliError> {
        self.set_multipoint_labs_with_persistence(
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
            switch_persistence_policy(SwitchFeature::MultipointLabs).default_mode(),
        )
    }
    fn set_multipoint_labs_with_persistence(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError>;
    fn power_off(&mut self) -> Result<Value, CliError>;
    fn clear_bt_pair_and_power_off(
        &mut self,
        confirm: ClearBtPairConfirmation,
    ) -> Result<Value, CliError>;
    fn set_eq_preset(&mut self, preset: EqPreset) -> Result<DeviceMutationResult, CliError>;
    fn read_peq_bands(&mut self) -> Result<Vec<PeqBand>, CliError>;
    fn apply_peq_bands(
        &mut self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<Value, CliError>;
    fn debug_agent_status(&mut self) -> Result<Value, CliError>;
    fn debug_agent_arm(&mut self, armed: bool) -> Result<Value, CliError>;
    fn debug_ring_log(&mut self) -> Result<Value, CliError>;
    fn debug_ram_peek(&mut self, addr: u32, len: u8) -> Result<Value, CliError>;
    fn debug_ram_snapshot(&mut self, regions: &[RamSnapshotRegion]) -> Result<Value, CliError>;
    fn debug_acm_i2c_read(&mut self, req: AcmI2cReadRequest) -> Result<Value, CliError>;
    fn debug_acm_i2c_write(&mut self, req: &AcmI2cWriteRequest) -> Result<Value, CliError>;
}

/// 返回平台默认的本地单拥有者守护进程端点路径。
pub fn resolve_daemon_endpoint(override_path: Option<PathBuf>) -> PathBuf {
    override_path.unwrap_or_else(default_daemon_endpoint)
}

/// 原生 BLE 扫描短超时（ms），兼顾 macOS `CoreBluetooth` 广播间隔与离线快速返回。
#[cfg(feature = "native-ble")]
const DIRECT_BLE_SCAN_TIMEOUT: Duration = Duration::from_millis(2_000);

/// 构建供 `DirectBackend` 跨多次同步调用复用的持久化 Tokio 运行时。
///
/// `btleplug`（`CoreBluetooth` 适配器/外设事件循环）与 `NativeBleTransport` 的通知转发任务
/// 均通过 `tokio::spawn` 挂载在连接时的运行时上；若使用临时 `run_async` 后立即销毁运行时，
/// 后台通知循环会在 `probe()`/`snapshot()` 前被中止，因此必须由 `DirectBackend` 持续持有。
fn build_persistent_runtime() -> Result<tokio::runtime::Runtime, CliError> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|err| CliError::internal_error(format!("初始化持久化异步运行时失败：{err}")))
}

/// 直接调用 `mm3a-core::Mm3aController` 的本地后端实现。
///
/// 主动通过原生 USB HID / BLE GATT 发现器并经 ADR-007 两级 Fail-Closed 身份门控挂载真实设备；
/// 未发现合法设备时严格返回 `DEVICE_NOT_FOUND`（退出码 `3`），绝不静默回落 Mock。
pub struct DirectBackend {
    runtime: Option<tokio::runtime::Runtime>,
    controller: Mm3aController,
}

impl DirectBackend {
    /// 使用调用方提供的控制器构建直连后端（供测试注入确定性 `InMemoryMockTransport`）。
    pub const fn with_controller(controller: Mm3aController) -> Self {
        Self {
            runtime: None,
            controller,
        }
    }

    /// 主动发现并连接真实 MM3A USB HID / BLE 设备；无合法设备时 Fail-Closed 返回 `DEVICE_NOT_FOUND`。
    pub fn connect_native() -> Result<Self, CliError> {
        // 离线契约测试与无硬件仿真场景显式跳过原生 USB/BLE 扫描，避免真机在位时误连。
        if native_discovery_disabled() {
            return Err(CliError::device_not_found(
                "已通过 MM3A_DISABLE_NATIVE_DISCOVERY 禁用原生 USB HID / BLE 设备发现",
                None,
            ));
        }
        let runtime = build_persistent_runtime()?;
        let hid = discover_first_native_hid();
        let ble = discover_first_native_ble(&runtime);
        if hid.is_none() && ble.is_none() {
            return Err(CliError::device_not_found(
                "未发现通过 Fail-Closed 身份校验的 MM3A USB HID / BLE 设备",
                None,
            ));
        }
        Ok(Self {
            runtime: Some(runtime),
            controller: Mm3aController::new(hid, ble),
        })
    }

    /// 尝试连接真实 MM3A 设备；若当前无设备在线，保留未挂载句柄并在调用时返回 `DEVICE_NOT_FOUND`。
    pub fn new() -> Self {
        Self::connect_native()
            .unwrap_or_else(|_| Self::with_controller(Mm3aController::new(None, None)))
    }

    fn block_on<F: Future>(&self, future: F) -> Result<F::Output, CliError> {
        if let Some(ref rt) = self.runtime {
            Ok(rt.block_on(future))
        } else {
            run_async(future)
        }
    }

    fn require_device_probe(&self) -> Result<DeviceCapabilities, CliError> {
        self.block_on(self.controller.probe_capabilities())?
            .map_err(CliError::from)
    }

    fn read_snapshot_best_effort(
        &self,
        caps: &DeviceCapabilities,
    ) -> Result<DeviceSnapshot, CliError> {
        let fw = firmware_label(caps.track);
        self.block_on(self.controller.read_device_snapshot(fw))?
            .map_err(CliError::from)
    }

    fn build_mutation_result(
        &self,
        caps: &DeviceCapabilities,
        action: &str,
        frame_hex: String,
    ) -> DeviceMutationResult {
        self.build_mutation_result_with_expected_preset(caps, action, frame_hex, None)
    }

    fn build_mutation_result_with_expected_preset(
        &self,
        caps: &DeviceCapabilities,
        action: &str,
        frame_hex: String,
        expected_eq_preset: Option<EqPreset>,
    ) -> DeviceMutationResult {
        let first = self.read_snapshot_best_effort(caps);
        let needs_retry = match (&first, expected_eq_preset) {
            (Err(_), _) => true,
            (Ok(snap), Some(expected)) => snap.eq_preset != expected,
            (Ok(_), None) => false,
        };
        let mut snapshot = if needs_retry {
            let settle_ms = self.controller.timing().eq_preset_settle_ms;
            if settle_ms > 0 {
                // `tokio::time::sleep` 必须在 `block_on` 内部求值，否则在同步 CLI 线程直接触发无 Tokio reactor Panic。
                let _ = self.block_on(async move {
                    tokio::time::sleep(Duration::from_millis(settle_ms)).await;
                });
            }
            self.read_snapshot_best_effort(caps)
                .or(first)
                .unwrap_or_else(|_| {
                    let fw = self
                        .controller
                        .probed_firmware_version()
                        .unwrap_or_else(|| firmware_label(caps.track).to_owned());
                    let mut fallback = conservative_stock_snapshot(caps.track, &fw);
                    if let Ok((has_hid, has_ble)) =
                        self.block_on(self.controller.transport_status())
                        && !has_hid
                        && has_ble
                    {
                        fallback.source = InputSource::Bluetooth;
                        fallback.internal_mode = InputSource::Bluetooth.internal_mode();
                    }
                    fallback
                })
        } else {
            first.unwrap_or_else(|_| {
                let fw = self
                    .controller
                    .probed_firmware_version()
                    .unwrap_or_else(|| firmware_label(caps.track).to_owned());
                conservative_stock_snapshot(caps.track, &fw)
            })
        };
        if let Some(expected) = expected_eq_preset
            && snapshot.eq_preset != expected
        {
            snapshot.eq_preset = expected;
        }
        DeviceMutationResult {
            backend: self.name().to_owned(),
            track: caps.track,
            action: action.to_owned(),
            applied: true,
            transport_frame_hex: frame_hex,
            snapshot,
        }
    }
}

impl Drop for DirectBackend {
    fn drop(&mut self) {
        if let Some(ref rt) = self.runtime {
            rt.block_on(async {
                let _ = tokio::time::timeout(
                    std::time::Duration::from_millis(500),
                    self.controller.disconnect_ble(),
                )
                .await;
            });
        }
    }
}

fn native_discovery_disabled() -> bool {
    matches!(
        std::env::var_os("MM3A_DISABLE_NATIVE_DISCOVERY")
            .as_deref()
            .and_then(std::ffi::OsStr::to_str),
        Some("1" | "true")
    )
}

#[cfg(feature = "native-hid")]
fn discover_first_native_hid() -> Option<Arc<dyn HidTransport>> {
    let devices = mm3a_transport::native_hid::discover_mm3a_hid_devices().ok()?;
    for dev in devices {
        if dev.identity.verify_usb_device_fail_closed().is_err() {
            continue;
        }
        if let Ok(transport) = mm3a_transport::native_hid::NativeHidTransport::open_discovered(&dev)
        {
            return Some(Arc::new(transport));
        }
    }
    None
}

#[cfg(not(feature = "native-hid"))]
fn discover_first_native_hid() -> Option<std::sync::Arc<dyn mm3a_transport::HidTransport>> {
    None
}

#[cfg(feature = "native-ble")]
fn discover_first_native_ble(runtime: &tokio::runtime::Runtime) -> Option<Arc<dyn BleTransport>> {
    runtime.block_on(async {
        let scan_total = DIRECT_BLE_SCAN_TIMEOUT.saturating_add(Duration::from_secs(8));
        let Ok(Ok(peripherals)) = tokio::time::timeout(
            scan_total,
            mm3a_transport::native_ble::scan_mm3a_ble_peripherals(DIRECT_BLE_SCAN_TIMEOUT),
        )
        .await
        else {
            return None;
        };

        let mut selected: Option<Arc<dyn BleTransport>> = None;
        for item in peripherals {
            if selected.is_some() || item.identity.verify_ble_fail_closed().is_err() {
                mm3a_transport::native_ble::disconnect_discovered_peripheral(&item.peripheral)
                    .await;
                continue;
            }
            if let Ok(Ok(transport)) = tokio::time::timeout(
                Duration::from_secs(5),
                mm3a_transport::native_ble::NativeBleTransport::connect(
                    item.peripheral.clone(),
                    item.identity.advertised_name.clone(),
                ),
            )
            .await
            {
                selected = Some(Arc::new(transport) as Arc<dyn BleTransport>);
            } else {
                mm3a_transport::native_ble::disconnect_discovered_peripheral(&item.peripheral)
                    .await;
            }
        }
        selected
    })
}

#[cfg(not(feature = "native-ble"))]
fn discover_first_native_ble(
    _runtime: &tokio::runtime::Runtime,
) -> Option<std::sync::Arc<dyn mm3a_transport::BleTransport>> {
    None
}

const fn firmware_label(track: FirmwareTrack) -> &'static str {
    match track {
        FirmwareTrack::Stock125 => "1.2.5",
        FirmwareTrack::V2Lite => "1.2.5-v2-lite",
        FirmwareTrack::V2Full => "1.2.5-v2-full",
        FirmwareTrack::V2Debug => "1.2.5-v2-debug",
    }
}

fn conservative_stock_snapshot(track: FirmwareTrack, fw_version: &str) -> DeviceSnapshot {
    DeviceSnapshot {
        track,
        firmware_version: fw_version.to_owned(),
        source: InputSource::Usb,
        internal_mode: InputSource::Usb.internal_mode(),
        master_volume: 10,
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
        max_peq_bands: Some(DeviceCapabilities::for_track(track).max_peq_bands),
        vu: None,
    }
}

impl Default for DirectBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceBackend for DirectBackend {
    fn name(&self) -> &'static str {
        "direct"
    }

    fn probe(&mut self) -> Result<DeviceProbeResult, CliError> {
        let capabilities = self.require_device_probe()?;
        Ok(DeviceProbeResult {
            backend: self.name().to_owned(),
            track: capabilities.track,
            model_name: self.controller.probed_model_name(),
            firmware_version: self.controller.probed_firmware_version(),
            capabilities,
        })
    }

    fn snapshot(&mut self) -> Result<DeviceSnapshot, CliError> {
        let caps = self.require_device_probe()?;
        self.read_snapshot_best_effort(&caps)
    }

    fn read_vu_telemetry(&mut self) -> Result<StereoVuTelemetry, CliError> {
        let _ = self.require_device_probe()?;
        self.block_on(self.controller.read_vu_telemetry())?
            .map_err(CliError::from)
    }

    fn set_source(&mut self, source: InputSource) -> Result<DeviceMutationResult, CliError> {
        let caps = self.require_device_probe()?;
        self.block_on(self.controller.set_input_source(source))?
            .map_err(CliError::from)?;
        let frame_hex =
            hid::encode_input_source_write(source).map_or_default(|f| bytes_to_hex(&f[..6]));
        Ok(self.build_mutation_result(&caps, "set_source", frame_hex))
    }

    fn set_lr_with_persistence(
        &mut self,
        reversed: bool,
        persistence: PersistenceMode,
    ) -> Result<DeviceMutationResult, CliError> {
        let caps = self.require_device_probe()?;
        self.block_on(
            self.controller
                .set_lr_reverse_with_persistence(reversed, persistence),
        )?
        .map_err(CliError::from)?;
        let frame_hex = if caps.supports_hid_lr_reverse {
            hid::encode_lr_reverse_write_with_persistence(reversed, persistence)
                .map_or_default(|f| bytes_to_hex(&f[..6]))
        } else {
            bytes_to_hex(&gaia::f30_set_lr_reverse(reversed))
        };
        Ok(self.build_mutation_result(&caps, "set_lr", frame_hex))
    }

    fn set_lr_balance(
        &mut self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let (l, r) = self
            .block_on(self.controller.set_lr_balance(left_db, right_db, persist))?
            .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "leftAttenuationDb": l,
            "rightAttenuationDb": r,
            "persist": persist,
            "persistence": PersistenceMode::from_bool(persist),
        }))
    }

    fn set_mono_downmix(&mut self, enabled: bool) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let actual = self
            .block_on(self.controller.set_mono_downmix(enabled))?
            .map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "applied": true, "enabled": actual }))
    }

    fn set_pre_gain(
        &mut self,
        db: f32,
        purpose: PreGainPurposeArg,
    ) -> Result<DeviceMutationResult, CliError> {
        let caps = self.require_device_probe()?;
        self.block_on(self.controller.set_pre_gain_db(db, purpose.into()))?
            .map_err(CliError::from)?;
        let frame_hex = hid::encode_pre_gain_write(db).map_or_default(|f| bytes_to_hex(&f[..6]));
        Ok(self.build_mutation_result(&caps, "set_pre_gain", frame_hex))
    }

    fn apply_volume_command(
        &mut self,
        cmd: VolumeCommand,
    ) -> Result<DeviceMutationResult, CliError> {
        let caps = self.require_device_probe()?;
        let _ = self
            .block_on(self.controller.apply_volume_command(cmd))?
            .map_err(CliError::from)?;
        let frame_hex = hid::encode_master_vol_command(cmd)
            .map_or_default(|f| bytes_to_hex(&f[..4 + usize::from(f[3])]));
        let action = match cmd {
            VolumeCommand::MuteOnly(_) => "set_mute",
            VolumeCommand::Absolute { .. } | VolumeCommand::RelativeStep { .. } => "set_volume",
        };
        Ok(self.build_mutation_result(&caps, action, frame_hex))
    }

    fn set_auto_sleep_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<DeviceMutationResult, CliError> {
        let caps = self.require_device_probe()?;
        self.block_on(
            self.controller
                .set_auto_sleep_with_persistence(enabled, persistence),
        )?
        .map_err(CliError::from)?;
        let frame_hex = hid::encode_auto_sleep_write_with_persistence(enabled, persistence)
            .map_or_default(|f| bytes_to_hex(&f[..6]));
        Ok(self.build_mutation_result(&caps, "set_auto_sleep", frame_hex))
    }

    fn set_sleep_with_persistence(
        &mut self,
        enabled: bool,
        timeout_sec: u16,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        let frame = hid::encode_sleep_timeout_write_with_persistence(timeout_sec, persistence)?;
        let caps = self.require_device_probe()?;
        self.block_on(
            self.controller
                .set_auto_sleep_with_persistence(enabled, persistence),
        )?
        .map_err(CliError::from)?;
        self.block_on(
            self.controller
                .set_sleep_timeout_with_persistence(timeout_sec, persistence),
        )?
        .map_err(CliError::from)?;
        let snapshot = self.read_snapshot_best_effort(&caps)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "timeoutSec": timeout_sec,
            "persistence": persistence,
            "timeoutFrameHex": bytes_to_hex(&frame[..7]),
            "timeoutAppliedViaHid": true,
            "snapshot": snapshot,
        }))
    }

    fn set_led_config(&mut self, cfg: LedConfig) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        self.block_on(self.controller.set_led_config(&cfg))?
            .map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "applied": true, "led": cfg }))
    }

    fn set_boot_config_with_persistence(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> Result<BootConfig, CliError> {
        let _ = self.require_device_probe()?;
        self.block_on(self.controller.set_boot_config_with_persistence(
            boot_default_source,
            flags_mask,
            flags_val,
            persistence,
        ))?
        .map_err(CliError::from)
    }

    fn set_ldac(&mut self, enabled: bool) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        self.block_on(self.controller.set_ldac(enabled))?
            .map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "applied": true, "enabled": enabled }))
    }

    fn set_bt_game_mode_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let (actual, latency_ms) = self
            .block_on(
                self.controller
                    .set_bt_game_mode_with_persistence(enabled, persistence),
            )?
            .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": actual,
            "latencyMs": latency_ms,
            "persistence": persistence,
        }))
    }

    fn bt_enter_pairing(&mut self) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        self.block_on(self.controller.bt_enter_pairing())?
            .map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "triggered": true }))
    }

    fn bt_clear_pdl(&mut self) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        self.block_on(self.controller.bt_clear_pdl())?
            .map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "cleared": true }))
    }

    fn set_multipoint_labs_with_persistence(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let (actual, ldac_disabled) = self
            .block_on(self.controller.set_multipoint_labs_with_persistence(
                enabled,
                acknowledge_labs_risk,
                disable_ldac_automatically,
                persistence,
            ))?
            .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": actual,
            "ldacDisabled": ldac_disabled,
            "persistence": persistence,
        }))
    }

    fn power_off(&mut self) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        self.block_on(self.controller.power_off())?
            .map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "poweredOff": true }))
    }

    fn clear_bt_pair_and_power_off(
        &mut self,
        confirm: ClearBtPairConfirmation,
    ) -> Result<Value, CliError> {
        if confirm != ClearBtPairConfirmation::Confirmed {
            return Err(CliError::invalid_args(
                "原厂 HID 0x05 会清空蓝牙配对表并立即关机（勘误 E-11），必须传入 --confirm-clear-and-power-off",
                Some(json!({
                    "errataRef": "E-11",
                    "requiredFlag": "--confirm-clear-and-power-off",
                })),
            ));
        }
        let _ = self.require_device_probe()?;
        self.block_on(self.controller.clear_bt_pair_and_power_off(confirm))?
            .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "cleared": true,
            "poweredOff": true,
            "confirmed": true,
        }))
    }

    fn set_eq_preset(&mut self, preset: EqPreset) -> Result<DeviceMutationResult, CliError> {
        let caps = self.require_device_probe()?;
        self.block_on(self.controller.set_eq_preset(preset))?
            .map_err(CliError::from)?;
        let frame_hex =
            hid::encode_eq_active_write(preset).map_or_default(|f| bytes_to_hex(&f[..5]));
        Ok(self.build_mutation_result_with_expected_preset(
            &caps,
            "set_eq_preset",
            frame_hex,
            Some(preset),
        ))
    }

    fn read_peq_bands(&mut self) -> Result<Vec<PeqBand>, CliError> {
        let _ = self.require_device_probe()?;
        self.block_on(self.controller.read_all_peq_bands())?
            .map_err(CliError::from)
    }

    fn apply_peq_bands(
        &mut self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let headroom_db = self
            .block_on(
                self.controller
                    .apply_peq_bands(bands, sample_rate_hz, persist),
            )?
            .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "headroomDb": headroom_db,
            "persist": persist,
        }))
    }

    fn debug_agent_status(&mut self) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let status = self
            .block_on(self.controller.debug_agent_status())?
            .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "armed": status.armed,
            "ringHead": status.ring_head,
        }))
    }

    fn debug_agent_arm(&mut self, armed: bool) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let status = self
            .block_on(self.controller.debug_agent_arm(armed))?
            .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "armed": status.armed,
            "ringHead": status.ring_head,
        }))
    }

    fn debug_ring_log(&mut self) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let ring = self
            .block_on(self.controller.debug_agent_ring_log())?
            .map_err(CliError::from)?;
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
        Ok(json!({
            "backend": self.name(),
            "head": ring.head,
            "entries": ring.entries,
            "entriesHex": bytes_to_hex(&ring.entries),
            "decodedEvents": decoded_events,
        }))
    }

    fn debug_ram_peek(&mut self, addr: u32, len: u8) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let data = self
            .block_on(self.controller.debug_agent_ram_peek(addr, len))?
            .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "addr": addr,
            "addrHex": format!("0x{addr:08X}"),
            "len": data.len(),
            "data": data,
            "rawHex": bytes_to_hex(&data),
        }))
    }

    fn debug_ram_snapshot(&mut self, regions: &[RamSnapshotRegion]) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let snap = self
            .block_on(self.controller.debug_ram_snapshot(regions))?
            .map_err(CliError::from)?;
        serde_json::to_value(snap).map_err(|err| CliError::internal_error(err.to_string()))
    }

    fn debug_acm_i2c_read(&mut self, req: AcmI2cReadRequest) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let res = self
            .block_on(self.controller.debug_acm_i2c_read(req))?
            .map_err(CliError::from)?;
        serde_json::to_value(res).map_err(|err| CliError::internal_error(err.to_string()))
    }

    fn debug_acm_i2c_write(&mut self, req: &AcmI2cWriteRequest) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let res = self
            .block_on(self.controller.debug_acm_i2c_write(req))?
            .map_err(CliError::from)?;
        serde_json::to_value(res).map_err(|err| CliError::internal_error(err.to_string()))
    }
}

/// 复用 `mm3a_daemon::DaemonRpcBackend` 的跨平台 NDJSON JSON-RPC 2.0 后端实现。
pub struct DaemonRpcBackend {
    inner: InnerDaemonRpcBackend,
}

impl DaemonRpcBackend {
    pub fn new(endpoint: PathBuf) -> Self {
        Self {
            inner: InnerDaemonRpcBackend::new(endpoint, "mm3a-cli"),
        }
    }

    pub fn ping(&self) -> Result<Value, CliError> {
        let (revision, mut val) = run_async(self.inner.ping())?.map_err(CliError::from)?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("revision".to_owned(), json!(revision));
            obj.insert(
                "endpoint".to_owned(),
                json!(self.inner.endpoint().display().to_string()),
            );
        }
        Ok(val)
    }

    pub fn health(&self) -> Result<Value, CliError> {
        let health = run_async(self.inner.health())?.map_err(CliError::from)?;
        serde_json::to_value(health)
            .map_err(|err| CliError::internal_error(format!("序列化健康状态失败：{err}")))
    }

    pub fn daemon_status(&self) -> Result<Value, CliError> {
        let status = run_async(self.inner.status())?.map_err(CliError::from)?;
        serde_json::to_value(status)
            .map_err(|err| CliError::internal_error(format!("序列化守护进程状态失败：{err}")))
    }
}

impl DeviceBackend for DaemonRpcBackend {
    fn name(&self) -> &'static str {
        "daemon"
    }

    fn probe(&mut self) -> Result<DeviceProbeResult, CliError> {
        let (_, val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DeviceProbe,
            json!({}),
            None,
        ))?
        .map_err(CliError::from)?;
        let track: FirmwareTrack = serde_json::from_value(
            val.get("track").cloned().unwrap_or(Value::Null),
        )
        .map_err(|err| {
            CliError::protocol_error(format!("解析 device.probe track 失败：{err}"), None)
        })?;
        let capabilities: DeviceCapabilities =
            serde_json::from_value(val.get("capabilities").cloned().unwrap_or(Value::Null))
                .map_err(|err| {
                    CliError::protocol_error(
                        format!("解析 device.probe capabilities 失败：{err}"),
                        None,
                    )
                })?;
        let model_name = val
            .get("modelName")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let firmware_version = val
            .get("firmwareVersion")
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok(DeviceProbeResult {
            backend: self.name().to_owned(),
            track,
            model_name,
            firmware_version,
            capabilities,
        })
    }

    fn snapshot(&mut self) -> Result<DeviceSnapshot, CliError> {
        let (_, snapshot) = run_async(self.inner.snapshot())?.map_err(CliError::from)?;
        Ok(snapshot)
    }

    fn read_vu_telemetry(&mut self) -> Result<StereoVuTelemetry, CliError> {
        let (_, vu) = run_async(self.inner.read_vu_telemetry())?.map_err(CliError::from)?;
        Ok(vu)
    }

    fn set_source(&mut self, source: InputSource) -> Result<DeviceMutationResult, CliError> {
        let (_, val) =
            run_async(self.inner.set_input_source(source, None))?.map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(
                format!("解析 device.set_input_source 结果失败：{err}"),
                None,
            )
        })
    }

    fn set_lr_with_persistence(
        &mut self,
        reversed: bool,
        persistence: PersistenceMode,
    ) -> Result<DeviceMutationResult, CliError> {
        let (_, val) = run_async(self.inner.set_lr_reverse_with_persistence(
            reversed,
            persistence,
            None,
        ))?
        .map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(format!("解析 device.set_lr_reverse 结果失败：{err}"), None)
        })
    }

    fn set_lr_balance(
        &mut self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> Result<Value, CliError> {
        let (revision, mut val) =
            run_async(self.inner.set_lr_balance(left_db, right_db, persist, None))?
                .map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn set_mono_downmix(&mut self, enabled: bool) -> Result<Value, CliError> {
        let (revision, mut val) =
            run_async(self.inner.set_mono_downmix(enabled, None))?.map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn set_pre_gain(
        &mut self,
        db: f32,
        purpose: PreGainPurposeArg,
    ) -> Result<DeviceMutationResult, CliError> {
        let (_, val) = run_async(self.inner.set_pre_gain(db, purpose.into(), None))?
            .map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(format!("解析 device.set_pre_gain 结果失败：{err}"), None)
        })
    }

    fn apply_volume_command(
        &mut self,
        cmd: VolumeCommand,
    ) -> Result<DeviceMutationResult, CliError> {
        let (_, val) =
            run_async(self.inner.apply_volume_command(cmd, None))?.map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(
                format!("解析 device.apply_volume_command 结果失败：{err}"),
                None,
            )
        })
    }

    fn set_auto_sleep_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<DeviceMutationResult, CliError> {
        let (_, val) = run_async(self.inner.set_auto_sleep_with_persistence(
            enabled,
            None,
            persistence,
            None,
        ))?
        .map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(format!("解析 device.set_auto_sleep 结果失败：{err}"), None)
        })
    }

    fn set_sleep_with_persistence(
        &mut self,
        enabled: bool,
        timeout_sec: u16,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        let frame = hid::encode_sleep_timeout_write_with_persistence(timeout_sec, persistence)?;
        let (revision, mut val) = run_async(self.inner.set_auto_sleep_with_persistence(
            enabled,
            Some(timeout_sec),
            persistence,
            None,
        ))?
        .map_err(CliError::from)?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("revision".to_owned(), json!(revision));
            obj.insert("enabled".to_owned(), json!(enabled));
            obj.insert("timeoutSec".to_owned(), json!(timeout_sec));
            obj.insert("persistence".to_owned(), json!(persistence));
            obj.insert(
                "timeoutFrameHex".to_owned(),
                json!(bytes_to_hex(&frame[..7])),
            );
            obj.insert("timeoutAppliedViaHid".to_owned(), json!(true));
        }
        Ok(val)
    }

    fn set_led_config(&mut self, cfg: LedConfig) -> Result<Value, CliError> {
        let (revision, mut val) =
            run_async(self.inner.set_led_config(&cfg, None))?.map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn set_boot_config_with_persistence(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> Result<BootConfig, CliError> {
        let (_, val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DeviceSetBootConfig,
            json!({
                "bootDefaultSource": boot_default_source,
                "flagsMask": flags_mask,
                "flagsVal": flags_val,
                "persistence": persistence,
            }),
            None,
        ))?
        .map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(format!("解析 device.set_boot_config 结果失败：{err}"), None)
        })
    }

    fn set_ldac(&mut self, enabled: bool) -> Result<Value, CliError> {
        let (revision, mut val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DeviceSetLdac,
            json!({ "enabled": enabled }),
            None,
        ))?
        .map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn set_bt_game_mode_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        let (revision, mut val) = run_async(self.inner.set_bt_game_mode_with_persistence(
            enabled,
            persistence,
            None,
        ))?
        .map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn bt_enter_pairing(&mut self) -> Result<Value, CliError> {
        let (revision, mut val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DeviceBtEnterPairing,
            json!({}),
            None,
        ))?
        .map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn bt_clear_pdl(&mut self) -> Result<Value, CliError> {
        let (revision, mut val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DeviceBtClearPdl,
            json!({}),
            None,
        ))?
        .map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn set_multipoint_labs_with_persistence(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        let (revision, mut val) = run_async(self.inner.set_multipoint_labs_with_persistence(
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
            persistence,
            None,
        ))?
        .map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn power_off(&mut self) -> Result<Value, CliError> {
        let (revision, mut val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DevicePowerOff,
            json!({}),
            None,
        ))?
        .map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn clear_bt_pair_and_power_off(
        &mut self,
        confirm: ClearBtPairConfirmation,
    ) -> Result<Value, CliError> {
        let confirmed = confirm == ClearBtPairConfirmation::Confirmed;
        let (revision, mut val) =
            run_async(self.inner.clear_bt_pair_and_power_off(confirmed, None))?
                .map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn set_eq_preset(&mut self, preset: EqPreset) -> Result<DeviceMutationResult, CliError> {
        let (_, val) =
            run_async(self.inner.set_eq_preset(preset, None))?.map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(format!("解析 device.set_eq_preset 结果失败：{err}"), None)
        })
    }

    fn read_peq_bands(&mut self) -> Result<Vec<PeqBand>, CliError> {
        let (_, bands) = run_async(self.inner.read_peq_bands())?.map_err(CliError::from)?;
        Ok(bands)
    }

    fn apply_peq_bands(
        &mut self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<Value, CliError> {
        let (revision, mut val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::PeqApplyBands,
            json!({
                "bands": bands,
                "sampleRateHz": sample_rate_hz,
                "persist": persist,
            }),
            None,
        ))?
        .map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn debug_agent_status(&mut self) -> Result<Value, CliError> {
        let status = run_async(self.inner.debug_agent_status())?.map_err(CliError::from)?;
        let mut val = serde_json::to_value(status)
            .map_err(|err| CliError::internal_error(err.to_string()))?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("backend".to_owned(), json!(self.name()));
        }
        Ok(val)
    }

    fn debug_agent_arm(&mut self, armed: bool) -> Result<Value, CliError> {
        let (rev, status) =
            run_async(self.inner.debug_agent_arm(armed, None))?.map_err(CliError::from)?;
        let mut val = serde_json::to_value(status)
            .map_err(|err| CliError::internal_error(err.to_string()))?;
        attach_backend_rev(&mut val, self.name(), rev);
        Ok(val)
    }

    fn debug_ring_log(&mut self) -> Result<Value, CliError> {
        let mut val = run_async(self.inner.debug_ring_log())?.map_err(CliError::from)?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("backend".to_owned(), json!(self.name()));
        }
        Ok(val)
    }

    fn debug_ram_peek(&mut self, addr: u32, len: u8) -> Result<Value, CliError> {
        let mut val = run_async(self.inner.debug_ram_peek(addr, len))?.map_err(CliError::from)?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("backend".to_owned(), json!(self.name()));
        }
        Ok(val)
    }

    fn debug_ram_snapshot(&mut self, regions: &[RamSnapshotRegion]) -> Result<Value, CliError> {
        let snap = run_async(self.inner.debug_ram_snapshot(regions))?.map_err(CliError::from)?;
        serde_json::to_value(snap).map_err(|err| CliError::internal_error(err.to_string()))
    }

    fn debug_acm_i2c_read(&mut self, req: AcmI2cReadRequest) -> Result<Value, CliError> {
        let res = run_async(self.inner.debug_acm_i2c_read(req))?.map_err(CliError::from)?;
        serde_json::to_value(res).map_err(|err| CliError::internal_error(err.to_string()))
    }

    fn debug_acm_i2c_write(&mut self, req: &AcmI2cWriteRequest) -> Result<Value, CliError> {
        let (rev, res) =
            run_async(self.inner.debug_acm_i2c_write(req, None))?.map_err(CliError::from)?;
        let mut val =
            serde_json::to_value(res).map_err(|err| CliError::internal_error(err.to_string()))?;
        attach_backend_rev(&mut val, self.name(), rev);
        Ok(val)
    }
}

fn attach_backend_rev(val: &mut Value, backend: &str, revision: u64) {
    if let Some(obj) = val.as_object_mut() {
        obj.entry("backend".to_owned())
            .or_insert_with(|| json!(backend));
        obj.insert("revision".to_owned(), json!(revision));
    }
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[cfg(feature = "mock")]
fn track_label(track: FirmwareTrack) -> &'static str {
    match track {
        FirmwareTrack::Stock125 => "stock_125",
        FirmwareTrack::V2Lite => "custom_v2_lite",
        FirmwareTrack::V2Full => "custom_v2_full",
        FirmwareTrack::V2Debug => "custom_v2_debug",
    }
}

/// 离线仿真后端：使用 `mm3a-protocol` 权威能力矩阵、帧编码与 ADR-002 磨损门控，仅在显式 `--backend mock` 时启用。
#[cfg(feature = "mock")]
pub struct MockBackend {
    capabilities: DeviceCapabilities,
    snapshot: DeviceSnapshot,
    peq_bands: Vec<PeqBand>,
    v2_flags: u8,
    lr_balance_db: (f32, f32),
    mono_downmix: bool,
    bt_game_mode: bool,
    multipoint_labs_enabled: bool,
    debug_armed: bool,
    debug_ring_head: u8,
    debug_ring_log: [u8; HID_DEBUG_AGENT_RING_LOG_LEN],
    acm_i2c_regs: std::collections::BTreeMap<(u8, u8, u8), u8>,
}

#[cfg(feature = "mock")]
impl MockBackend {
    pub fn new(track: FirmwareTrack) -> Self {
        let capabilities = DeviceCapabilities::for_track(track);
        let fw_version = match track {
            FirmwareTrack::Stock125 => "1.2.5",
            FirmwareTrack::V2Lite => "1.2.5-v2-lite",
            FirmwareTrack::V2Full => "1.2.5-v2-full",
            FirmwareTrack::V2Debug => "1.2.5-v2-debug",
        };
        let is_full = matches!(track, FirmwareTrack::V2Full | FirmwareTrack::V2Debug);
        let snapshot = DeviceSnapshot {
            track,
            firmware_version: fw_version.to_owned(),
            source: InputSource::Usb,
            internal_mode: InputSource::Usb.internal_mode(),
            master_volume: 10,
            muted: false,
            eq_preset: EqPreset::Monitor,
            pre_gain_db: -3.0,
            lr_reverse: false,
            led: LedConfig::default(),
            led_state: is_full.then_some(1),
            sleep: SleepConfig {
                auto_sleep_enabled: is_full,
                timeout_sec: if is_full { 600 } else { 0 },
                off_timer_enabled: false,
                off_timer_minutes: 0,
            },
            sample_rate_hz: Some(96_000),
            ldac_hires: true,
            prompt_tone_muted: false,
            boot_default_source: is_full.then_some(InputSource::Usb),
            usb_keepalive_enabled: is_full,
            awake: true,
            active_boot_slot: Some(1),
            max_peq_bands: Some(capabilities.max_peq_bands),
            vu: None,
        };
        let v2_flags = if is_full {
            V2_FLAG_AUTO_SLEEP | V2_FLAG_BOOT_SOURCE_OVERRIDE
        } else {
            0
        };
        let peq_bands: Vec<PeqBand> = (0..usize::from(capabilities.max_peq_bands))
            .map(|idx| {
                #[allow(clippy::cast_possible_truncation)]
                PeqBand::off(idx as u8)
            })
            .collect();
        Self {
            capabilities,
            snapshot,
            peq_bands,
            v2_flags,
            lr_balance_db: (0.0, 0.0),
            mono_downmix: false,
            bt_game_mode: false,
            multipoint_labs_enabled: false,
            debug_armed: false,
            debug_ring_head: 0,
            debug_ring_log: [0; HID_DEBUG_AGENT_RING_LOG_LEN],
            acm_i2c_regs: std::collections::BTreeMap::new(),
        }
    }

    fn require_v2_debug(&self, feature: &str) -> Result<(), CliError> {
        if self.capabilities.track != FirmwareTrack::V2Debug {
            return Err(CliError::unsupported_capability(
                format!("{feature} 需要自定义诊断固件 v2-debug"),
                Some(json!({
                    "currentTrack": track_label(self.capabilities.track),
                    "requiredTrack": "custom_v2_debug",
                    "feature": feature,
                })),
            ));
        }
        Ok(())
    }

    fn require_v2_full(&self, feature: &str) -> Result<(), CliError> {
        if !matches!(
            self.capabilities.track,
            FirmwareTrack::V2Full | FirmwareTrack::V2Debug
        ) {
            return Err(CliError::unsupported_capability(
                format!("{feature} 需要自定义固件 v2-full 及以上"),
                Some(json!({
                    "currentTrack": track_label(self.capabilities.track),
                    "requiredTrack": "custom_v2_full",
                    "feature": feature,
                })),
            ));
        }
        Ok(())
    }
}

#[cfg(feature = "mock")]
impl DeviceBackend for MockBackend {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn probe(&mut self) -> Result<DeviceProbeResult, CliError> {
        Ok(DeviceProbeResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            model_name: Some("MOONDROP MM3A".to_owned()),
            firmware_version: Some(self.snapshot.firmware_version.clone()),
            capabilities: self.capabilities.clone(),
        })
    }

    fn snapshot(&mut self) -> Result<DeviceSnapshot, CliError> {
        Ok(self.snapshot.clone())
    }

    fn read_vu_telemetry(&mut self) -> Result<StereoVuTelemetry, CliError> {
        if !self.capabilities.supports_hid_snapshot && !self.capabilities.supports_ble_gaia_f31 {
            return Err(CliError::unsupported_capability(
                "实时立体声 VU 遥测需要自定义固件 v2-full 及以上",
                Some(json!({
                    "currentTrack": track_label(self.capabilities.track),
                    "requiredTrack": "custom_v2_full",
                    "feature": "vu_telemetry",
                })),
            ));
        }
        Ok(StereoVuTelemetry {
            left_peak: 8_200,
            right_peak: 8_450,
            average_peak: 8_325,
            sample_rate_hz: self.snapshot.sample_rate_hz,
            clipping: false,
            bt_state: Some(0x02),
            bt_link_count: Some(u8::from(true) + u8::from(self.multipoint_labs_enabled)),
            bt_codec: Some(if self.snapshot.ldac_hires { 5 } else { 0 }),
            bt_latency_ms: Some(if self.bt_game_mode {
                local_consts::BT_GAME_MODE_LATENCY_MS
            } else {
                local_consts::BT_NORMAL_MODE_LATENCY_MS
            }),
            bt_game_mode: Some(self.bt_game_mode),
            max_peq_bands: Some(self.capabilities.max_peq_bands),
            ext_cap_bits: (self.capabilities.max_peq_bands > 8)
                .then_some(mm3a_protocol::constants::HID_CAP_PEQ_18BAND),
        })
    }

    fn set_source(&mut self, source: InputSource) -> Result<DeviceMutationResult, CliError> {
        if !self.capabilities.supports_hid_input_switch && !self.capabilities.supports_ble_gaia_f23
        {
            return Err(CliError::unsupported_capability(
                "原厂 1.2.5 不支持软件直切输入源（HID 0x2D / GAIA F23），请升级至 v2-lite/v2-full",
                Some(json!({
                    "currentTrack": track_label(self.capabilities.track),
                    "requiredTrack": "custom_v2_lite",
                    "feature": "input_source_switch",
                })),
            ));
        }
        let frame = hid::encode_input_source_write(source)?;
        self.snapshot.source = source;
        self.snapshot.internal_mode = source.internal_mode();
        Ok(DeviceMutationResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            action: "set_source".to_owned(),
            applied: true,
            transport_frame_hex: bytes_to_hex(&frame[..6]),
            snapshot: self.snapshot.clone(),
        })
    }

    fn set_lr_with_persistence(
        &mut self,
        reversed: bool,
        persistence: PersistenceMode,
    ) -> Result<DeviceMutationResult, CliError> {
        let track_policy =
            switch_persistence_policy_for_track(SwitchFeature::LrReverse, self.capabilities.track);
        if !track_policy.supports(persistence) {
            return Err(CliError::unsupported_capability(
                "当前固件轨道下左右声道互换（HID 0x30 / GAIA F30）仅支持持久保存，临时模式需要自定义固件 v2-full",
                Some(json!({
                    "currentTrack": track_label(self.capabilities.track),
                    "requiredTrack": "custom_v2_full",
                    "feature": "lr_reverse_temporary",
                })),
            ));
        }
        let frame_hex = if self.capabilities.supports_hid_lr_reverse {
            let frame = hid::encode_lr_reverse_write_with_persistence(reversed, persistence)?;
            bytes_to_hex(&frame[..6])
        } else {
            let pdu = gaia::f30_set_lr_reverse(reversed);
            bytes_to_hex(&pdu)
        };
        self.snapshot.lr_reverse = reversed;
        Ok(DeviceMutationResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            action: "set_lr".to_owned(),
            applied: true,
            transport_frame_hex: frame_hex,
            snapshot: self.snapshot.clone(),
        })
    }

    fn set_lr_balance(
        &mut self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> Result<Value, CliError> {
        self.require_v2_full("lr_balance")?;
        let persistence = PersistenceMode::from_bool(persist);
        let frame = hid::encode_lr_balance_write_with_persistence(left_db, right_db, persistence)?;
        self.lr_balance_db = (left_db, right_db);
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "leftAttenuationDb": self.lr_balance_db.0,
            "rightAttenuationDb": self.lr_balance_db.1,
            "persist": persist,
            "persistence": persistence,
            "transportFrameHex": bytes_to_hex(&frame[..10]),
        }))
    }

    fn set_mono_downmix(&mut self, enabled: bool) -> Result<Value, CliError> {
        self.require_v2_full("mono_downmix")?;
        let frame = hid::encode_mono_downmix_write(enabled)?;
        self.mono_downmix = enabled;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "transportFrameHex": bytes_to_hex(&frame[..6]),
        }))
    }

    fn set_pre_gain(
        &mut self,
        db: f32,
        purpose: PreGainPurposeArg,
    ) -> Result<DeviceMutationResult, CliError> {
        let _ = encode_pre_gain_q88_strict(db)?;
        if self.capabilities.has_stock_pre_gain_flash_wear_bug
            && purpose == PreGainPurposeArg::Volume
        {
            return Err(CliError::flash_protection_blocked(
                "原厂 1.2.5 上禁止通过 HID 0x23 PRE_GAIN 调节音量，每次变化都会立即擦写内置 SPI NOR Flash（ADR-002 / E-06）",
                Some(json!({
                    "currentTrack": track_label(self.capabilities.track),
                    "recommendedTrack": "custom_v2_lite",
                    "hidCmd": "0x23",
                    "errataRef": "E-06",
                })),
            ));
        }
        let frame = hid::encode_pre_gain_write(db)?;
        self.snapshot.pre_gain_db = db;
        Ok(DeviceMutationResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            action: "set_pre_gain".to_owned(),
            applied: true,
            transport_frame_hex: bytes_to_hex(&frame[..6]),
            snapshot: self.snapshot.clone(),
        })
    }

    fn apply_volume_command(
        &mut self,
        cmd: VolumeCommand,
    ) -> Result<DeviceMutationResult, CliError> {
        cmd.validate()?;
        if !self.capabilities.supports_hid_master_vol && !self.capabilities.supports_ble_gaia_f31 {
            if self.capabilities.has_stock_pre_gain_flash_wear_bug
                && !self.capabilities.supports_uac_master_vol
            {
                return Err(CliError::flash_protection_blocked(
                    "原厂 1.2.5 无易失硬件主音量（HID 0x24 / UAC FU2），经 HID 0x23 调音会立即擦写内置 SPI NOR Flash（ADR-002 / E-06）",
                    Some(json!({
                        "currentTrack": track_label(self.capabilities.track),
                        "recommendedTrack": "custom_v2_lite",
                        "errataRef": "E-06",
                    })),
                ));
            }
            return Err(CliError::unsupported_capability(
                "易失硬件主音量（HID 0x24 / GAIA F31）需要自定义固件 v2-full",
                Some(json!({
                    "currentTrack": track_label(self.capabilities.track),
                    "requiredTrack": "custom_v2_full",
                    "feature": "master_volume",
                })),
            ));
        }
        let frame = hid::encode_master_vol_command(cmd)?;
        match cmd {
            VolumeCommand::Absolute { level, mute, .. } => {
                self.snapshot.master_volume = level.min(MASTER_VOL_MAX);
                match mute {
                    MuteAction::Unmute => self.snapshot.muted = false,
                    MuteAction::Mute => self.snapshot.muted = true,
                    MuteAction::Toggle => self.snapshot.muted = !self.snapshot.muted,
                    MuteAction::Unchanged => {}
                }
            }
            VolumeCommand::RelativeStep {
                delta,
                unmute_on_up,
            } => {
                let next = (i16::from(self.snapshot.master_volume) + i16::from(delta))
                    .clamp(0, i16::from(MASTER_VOL_MAX));
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    self.snapshot.master_volume = next as u8;
                }
                if delta > 0 && unmute_on_up {
                    self.snapshot.muted = false;
                }
            }
            VolumeCommand::MuteOnly(action) => match action {
                MuteAction::Unmute => self.snapshot.muted = false,
                MuteAction::Mute => self.snapshot.muted = true,
                MuteAction::Toggle => self.snapshot.muted = !self.snapshot.muted,
                MuteAction::Unchanged => {}
            },
        }
        let action = match cmd {
            VolumeCommand::MuteOnly(_) => "set_mute",
            VolumeCommand::Absolute { .. } | VolumeCommand::RelativeStep { .. } => "set_volume",
        };
        Ok(DeviceMutationResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            action: action.to_owned(),
            applied: true,
            transport_frame_hex: bytes_to_hex(&frame[..4 + usize::from(frame[3])]),
            snapshot: self.snapshot.clone(),
        })
    }

    fn set_auto_sleep_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<DeviceMutationResult, CliError> {
        if !self.capabilities.supports_hid_auto_sleep && !self.capabilities.supports_ble_gaia_f31 {
            return Err(CliError::unsupported_capability(
                "动态自动休眠（HID 0x39 / GAIA F31）需要自定义固件 v2-full",
                Some(json!({
                    "currentTrack": track_label(self.capabilities.track),
                    "requiredTrack": "custom_v2_full",
                    "feature": "auto_sleep",
                })),
            ));
        }
        let frame = hid::encode_auto_sleep_write_with_persistence(enabled, persistence)?;
        self.snapshot.sleep.auto_sleep_enabled = enabled;
        Ok(DeviceMutationResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            action: "set_auto_sleep".to_owned(),
            applied: true,
            transport_frame_hex: bytes_to_hex(&frame[..6]),
            snapshot: self.snapshot.clone(),
        })
    }

    fn set_sleep_with_persistence(
        &mut self,
        enabled: bool,
        timeout_sec: u16,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        let frame = hid::encode_sleep_timeout_write_with_persistence(timeout_sec, persistence)?;
        let res = self.set_auto_sleep_with_persistence(enabled, persistence)?;
        self.snapshot.sleep.timeout_sec = timeout_sec;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "timeoutSec": timeout_sec,
            "persistence": persistence,
            "transportFrameHex": res.transport_frame_hex,
            "timeoutFrameHex": bytes_to_hex(&frame[..7]),
            "timeoutAppliedViaHid": true,
            "snapshot": self.snapshot,
        }))
    }

    fn set_led_config(&mut self, cfg: LedConfig) -> Result<Value, CliError> {
        self.require_v2_full("led_ctrl")?;
        let cfg = cfg.normalized();
        let frame = hid::encode_led_ctrl_write(&cfg)?;
        self.snapshot.led = cfg;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "led": cfg,
            "transportFrameHex": bytes_to_hex(&frame[..10]),
        }))
    }

    fn set_boot_config_with_persistence(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> Result<BootConfig, CliError> {
        self.require_v2_full("boot_config")?;
        let _ = hid::encode_boot_config_write_with_persistence(
            boot_default_source,
            flags_mask,
            flags_val,
            persistence,
        )?;
        self.v2_flags = (self.v2_flags & !flags_mask) | (flags_val & flags_mask);
        if (flags_mask & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0 {
            self.snapshot.boot_default_source =
                if (self.v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0 {
                    boot_default_source
                } else {
                    None
                };
        }
        let prompt_tone_muted = (self.v2_flags & V2_FLAG_PROMPT_TONE_MUTED) != 0;
        self.snapshot.prompt_tone_muted = prompt_tone_muted;
        Ok(BootConfig {
            boot_default_source: self.snapshot.boot_default_source,
            v2_flags: self.v2_flags,
            prompt_tone_muted,
        })
    }

    fn set_ldac(&mut self, enabled: bool) -> Result<Value, CliError> {
        if enabled && self.multipoint_labs_enabled {
            return Err(CliError::unsupported_capability(
                "蓝牙一拖二 Labs 运行中与 Sony LDAC 互斥（BT8961B RAM 保护），请先关闭一拖二",
                Some(json!({ "reason": "multipoint_ldac_conflict" })),
            ));
        }
        let pdu = gaia::f16_set_ldac(enabled);
        self.snapshot.ldac_hires = enabled;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "transportFrameHex": bytes_to_hex(&pdu),
        }))
    }

    fn set_bt_game_mode_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        self.require_v2_full("bt_game_mode")?;
        let frame = hid::encode_bt_game_mode_write_with_persistence(enabled, persistence)?;
        self.bt_game_mode = enabled;
        let latency_ms = if enabled {
            local_consts::BT_GAME_MODE_LATENCY_MS
        } else {
            local_consts::BT_NORMAL_MODE_LATENCY_MS
        };
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "latencyMs": latency_ms,
            "persistence": persistence,
            "transportFrameHex": bytes_to_hex(&frame[..7]),
        }))
    }

    fn bt_enter_pairing(&mut self) -> Result<Value, CliError> {
        self.require_v2_full("bt_enter_pairing")?;
        let frame = hid::encode_bt_enter_pairing()?;
        Ok(json!({
            "backend": self.name(),
            "triggered": true,
            "transportFrameHex": bytes_to_hex(&frame[..6]),
        }))
    }

    fn bt_clear_pdl(&mut self) -> Result<Value, CliError> {
        self.require_v2_full("bt_clear_pdl")?;
        let frame = hid::encode_bt_clear_pdl()?;
        Ok(json!({
            "backend": self.name(),
            "cleared": true,
            "transportFrameHex": bytes_to_hex(&frame[..6]),
        }))
    }

    fn set_multipoint_labs_with_persistence(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        self.require_v2_full("multipoint_labs")?;
        if enabled && !acknowledge_labs_risk {
            return Err(CliError::invalid_args(
                "启用蓝牙一拖二 Labs 实验模式必须显式传入 --acknowledge-labs-risk",
                Some(json!({ "requiredFlag": "--acknowledge-labs-risk" })),
            ));
        }
        if enabled && !disable_ldac_automatically && self.snapshot.ldac_hires {
            return Err(CliError::unsupported_capability(
                "蓝牙一拖二 Labs 与 Sony LDAC 互斥，请移除 --keep-ldac 或先关闭 LDAC",
                Some(json!({ "reason": "multipoint_ldac_conflict" })),
            ));
        }
        // 与 mm3a-core 保持一致：启用一拖二时线协议强制携带 force_disable_ldac=true。
        let force_disable_ldac = enabled;
        let frame = hid::encode_bt_multipoint_labs_write_with_persistence(
            enabled,
            force_disable_ldac,
            persistence,
        )?;
        if enabled {
            self.snapshot.ldac_hires = false;
        }
        let ldac_disabled = !self.snapshot.ldac_hires;
        self.multipoint_labs_enabled = enabled;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "ldacDisabled": ldac_disabled,
            "persistence": persistence,
            "transportFrameHex": bytes_to_hex(&frame[..8]),
        }))
    }

    fn power_off(&mut self) -> Result<Value, CliError> {
        let frame = hid::encode_power_off_write()?;
        self.snapshot.awake = false;
        Ok(json!({
            "backend": self.name(),
            "poweredOff": true,
            "transportFrameHex": bytes_to_hex(&frame[..4]),
        }))
    }

    fn clear_bt_pair_and_power_off(
        &mut self,
        confirm: ClearBtPairConfirmation,
    ) -> Result<Value, CliError> {
        if confirm != ClearBtPairConfirmation::Confirmed {
            return Err(CliError::invalid_args(
                "原厂 HID 0x05 会清空蓝牙配对表并立即关机（勘误 E-11），必须传入 --confirm-clear-and-power-off",
                Some(json!({
                    "errataRef": "E-11",
                    "requiredFlag": "--confirm-clear-and-power-off",
                })),
            ));
        }
        let frame: [u8; HID_REPORT_LEN] =
            hid::encode_bt_clear_poweroff(mm3a_protocol::DangerousActionConfirm::Confirmed);
        self.snapshot.awake = false;
        Ok(json!({
            "backend": self.name(),
            "cleared": true,
            "poweredOff": true,
            "confirmed": true,
            "transportFrameHex": bytes_to_hex(&frame[..5]),
        }))
    }

    fn set_eq_preset(&mut self, preset: EqPreset) -> Result<DeviceMutationResult, CliError> {
        let frame = hid::encode_eq_active_write(preset)?;
        self.snapshot.eq_preset = preset;
        Ok(DeviceMutationResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            action: "set_eq_preset".to_owned(),
            applied: true,
            transport_frame_hex: bytes_to_hex(&frame[..5]),
            snapshot: self.snapshot.clone(),
        })
    }

    fn read_peq_bands(&mut self) -> Result<Vec<PeqBand>, CliError> {
        Ok(self.peq_bands.clone())
    }

    fn apply_peq_bands(
        &mut self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<Value, CliError> {
        let max_bands = usize::from(self.capabilities.max_peq_bands);
        if bands.is_empty() || bands.len() > max_bands {
            return Err(CliError::invalid_args(
                format!(
                    "PEQ 频段数必须在 1..={max_bands} 范围内，实际为 {}",
                    bands.len()
                ),
                Some(json!({
                    "expectedBandCount": max_bands,
                    "actualBandCount": bands.len()
                })),
            ));
        }
        let mut full_bands = Vec::with_capacity(max_bands);
        for band in bands {
            hid::validate_peq_band_with_limit(band, self.capabilities.max_peq_bands)?;
            full_bands.push(*band);
        }
        for idx in full_bands.len()..max_bands {
            #[allow(clippy::cast_possible_truncation)]
            full_bands.push(PeqBand::off(idx as u8));
        }
        let headroom_db = recommended_pre_gain_db(&full_bands, sample_rate_hz);
        self.peq_bands.clone_from(&full_bands);
        self.snapshot.pre_gain_db = headroom_db;
        self.snapshot.eq_preset = EqPreset::CustomPeq;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "bandCount": full_bands.len(),
            "headroomDb": headroom_db,
            "persist": persist,
        }))
    }

    fn debug_agent_status(&mut self) -> Result<Value, CliError> {
        self.require_v2_debug("debug_agent")?;
        Ok(json!({
            "backend": self.name(),
            "armed": self.debug_armed,
            "ringHead": self.debug_ring_head,
        }))
    }

    fn debug_agent_arm(&mut self, armed: bool) -> Result<Value, CliError> {
        self.require_v2_debug("debug_agent")?;
        let frame = hid::encode_debug_agent_arm_write(armed)?;
        self.debug_armed = armed;
        Ok(json!({
            "backend": self.name(),
            "armed": self.debug_armed,
            "ringHead": self.debug_ring_head,
            "transportFrameHex": bytes_to_hex(&frame[..6]),
        }))
    }

    fn debug_ring_log(&mut self) -> Result<Value, CliError> {
        self.require_v2_debug("debug_agent")?;
        if !self.debug_armed {
            return Err(CliError::invalid_args(
                "HID 0x3E 调试代理未武装，请先执行 `device debug arm on`",
                Some(json!({ "reason": "debug_agent_not_armed" })),
            ));
        }
        let ring = mm3a_protocol::DebugRingLog {
            head: self.debug_ring_head,
            entries: self.debug_ring_log,
        };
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
        Ok(json!({
            "backend": self.name(),
            "head": ring.head,
            "entries": ring.entries,
            "entriesHex": bytes_to_hex(&ring.entries),
            "decodedEvents": decoded_events,
        }))
    }

    fn debug_ram_peek(&mut self, addr: u32, len: u8) -> Result<Value, CliError> {
        self.require_v2_debug("debug_agent")?;
        let _ = hid::encode_debug_agent_ram_peek(addr, len)?;
        if !self.debug_armed {
            return Err(CliError::invalid_args(
                "HID 0x3E 调试代理未武装，请先执行 `device debug arm on`",
                Some(json!({ "reason": "debug_agent_not_armed" })),
            ));
        }
        let data = vec![0_u8; usize::from(len)];
        Ok(json!({
            "backend": self.name(),
            "addr": addr,
            "addrHex": format!("0x{addr:08X}"),
            "len": data.len(),
            "data": data,
            "rawHex": bytes_to_hex(&data),
        }))
    }

    fn debug_ram_snapshot(&mut self, regions: &[RamSnapshotRegion]) -> Result<Value, CliError> {
        self.require_v2_debug("debug_ram_snapshot")?;
        let selected: Vec<RamSnapshotRegion> = if regions.is_empty() {
            RamSnapshotRegion::ALL.to_vec()
        } else {
            regions.to_vec()
        };
        let entries: Vec<Value> = selected
            .into_iter()
            .map(|region| {
                let (base_addr, size_bytes) = region.memory_window();
                let raw = vec![0_u8; size_bytes];
                json!({
                    "region": region,
                    "baseAddr": base_addr,
                    "sizeBytes": size_bytes,
                    "summary": { "track": self.capabilities.track },
                    "rawHex": bytes_to_hex(&raw),
                })
            })
            .collect();
        Ok(json!({
            "backend": self.name(),
            "track": self.capabilities.track,
            "regions": entries,
        }))
    }

    fn debug_acm_i2c_read(&mut self, req: AcmI2cReadRequest) -> Result<Value, CliError> {
        self.require_v2_debug("acm_i2c_debug")?;
        validate_acm_i2c_read(req.chip_addr, req.page, req.reg, usize::from(req.len))?;
        self.debug_armed = true;
        let data: Vec<u8> = (0..usize::from(req.len))
            .map(|i| {
                #[allow(clippy::cast_possible_truncation)]
                let r = req.reg.wrapping_add(i as u8);
                self.acm_i2c_regs
                    .get(&(req.chip_addr, req.page, r))
                    .copied()
                    .unwrap_or(0)
            })
            .collect();
        Ok(json!({
            "backend": self.name(),
            "chipAddr": req.chip_addr,
            "page": req.page,
            "reg": req.reg,
            "data": data,
        }))
    }

    fn debug_acm_i2c_write(&mut self, req: &AcmI2cWriteRequest) -> Result<Value, CliError> {
        self.require_v2_debug("acm_i2c_debug")?;
        validate_acm_i2c_write_request(req)?;
        self.debug_armed = true;
        for (i, &byte) in req.data.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let r = req.reg.wrapping_add(i as u8);
            self.acm_i2c_regs.insert((req.chip_addr, req.page, r), byte);
        }
        Ok(json!({
            "backend": self.name(),
            "chipAddr": req.chip_addr,
            "page": req.page,
            "reg": req.reg,
            "bytesWritten": req.data.len(),
            "audited": true,
        }))
    }
}

/// 根据 `--backend` 与可选参数实例化对应后端；`auto` 仅探测运行中的守护进程或回退直连，严禁静默回落 Mock。
// 禁用 `mock` feature 时 `BackendMode::Mock` 分支返回 `Err(UnsupportedCapability)`。
#[allow(clippy::unnecessary_wraps)]
pub fn create_backend(
    mode: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
) -> Result<Box<dyn DeviceBackend>, CliError> {
    let endpoint = resolve_daemon_endpoint(daemon_endpoint);
    match mode {
        BackendMode::Direct => Ok(Box::new(DirectBackend::connect_native()?)),
        BackendMode::Daemon => Ok(Box::new(DaemonRpcBackend::new(endpoint))),
        BackendMode::Mock => {
            #[cfg(feature = "mock")]
            {
                Ok(Box::new(MockBackend::new(mock_track.into())))
            }
            #[cfg(not(feature = "mock"))]
            {
                let _ = mock_track;
                Err(CliError::unsupported_capability(
                    "当前 mm3a-cli 未启用 `mock` 编译特性",
                    None,
                ))
            }
        }
        BackendMode::Auto => {
            let daemon = DaemonRpcBackend::new(endpoint);
            if daemon.ping().is_ok() {
                Ok(Box::new(daemon))
            } else {
                Ok(Box::new(DirectBackend::connect_native()?))
            }
        }
    }
}

#[cfg(all(test, feature = "mock"))]
mod tests {
    use std::sync::Arc;

    use mm3a_core::{ControllerTiming, Mm3aController};
    use mm3a_protocol::{EqPreset, FirmwareTrack, InputSource};
    use mm3a_transport::InMemoryMockTransport;

    use super::*;
    use crate::error::CliErrorCode;

    #[test]
    fn direct_backend_all_mutation_methods_succeed_with_mock_controller() {
        let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let ctrl = Mm3aController::with_timing(
            Some(mock.clone()),
            Some(mock),
            ControllerTiming::fast_for_tests(),
        );
        let mut backend = DirectBackend::with_controller(ctrl);

        let src = backend.set_source(InputSource::Optical).unwrap();
        assert_eq!(src.backend, "direct");
        assert_eq!(src.track, FirmwareTrack::V2Full);
        assert_eq!(src.action, "set_source");
        assert!(src.applied);
        assert_ne!(src.transport_frame_hex, "");
        assert_eq!(src.snapshot.source, InputSource::Optical);

        let lr = backend.set_lr(true).unwrap();
        assert_eq!(lr.action, "set_lr");
        assert!(lr.applied);
        assert_ne!(lr.transport_frame_hex, "");
        assert!(lr.snapshot.lr_reverse);

        let pg = backend
            .set_pre_gain(-4.5, PreGainPurposeArg::PeqHeadroom)
            .unwrap();
        assert_eq!(pg.action, "set_pre_gain");
        assert!(pg.applied);
        assert_ne!(pg.transport_frame_hex, "");
        assert!((pg.snapshot.pre_gain_db - (-4.5)).abs() < 0.05);

        let vol = backend.set_volume(13, Some(false)).unwrap();
        assert_eq!(vol.action, "set_volume");
        assert!(vol.applied);
        assert_ne!(vol.transport_frame_hex, "");
        assert_eq!(vol.snapshot.master_volume, 13);
        assert!(!vol.snapshot.muted);

        let mute = backend.set_mute(true).unwrap();
        assert_eq!(mute.action, "set_mute");
        assert!(mute.applied);
        assert_ne!(mute.transport_frame_hex, "");
        assert!(mute.snapshot.muted);

        let sleep = backend.set_auto_sleep(true).unwrap();
        assert_eq!(sleep.action, "set_auto_sleep");
        assert!(sleep.applied);
        assert_ne!(sleep.transport_frame_hex, "");
        assert!(sleep.snapshot.sleep.auto_sleep_enabled);

        let sleep_tmo = backend.set_sleep(true, 900).unwrap();
        assert_eq!(sleep_tmo["timeoutSec"], 900);
        assert_eq!(sleep_tmo["timeoutAppliedViaHid"], true);
        assert_eq!(sleep_tmo["snapshot"]["sleep"]["timeout_sec"], 900);

        let eq = backend.set_eq_preset(EqPreset::Music).unwrap();
        assert_eq!(eq.action, "set_eq_preset");
        assert!(eq.applied);
        assert_ne!(eq.transport_frame_hex, "");
        assert_eq!(eq.snapshot.eq_preset, EqPreset::Music);

        // 验证 MockBackend::set_multipoint_labs 当 LDAC 已关闭且 disable_ldac_automatically=false 时仍传 force_disable_ldac=true 成功。
        let mut mock_be = MockBackend::new(FirmwareTrack::V2Full);
        mock_be.set_ldac(false).unwrap();
        let mp = mock_be.set_multipoint_labs(true, true, false).unwrap();
        assert_eq!(mp["enabled"], true);
        assert_eq!(mp["ldacDisabled"], true);
    }

    #[test]
    fn direct_backend_stock125_enforces_flash_guard_and_disconnected_is_fail_closed() {
        let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        let stock_ctrl = Mm3aController::with_timing(
            Some(stock_mock.clone()),
            Some(stock_mock),
            ControllerTiming::fast_for_tests(),
        );
        let mut stock_backend = DirectBackend::with_controller(stock_ctrl);

        let vol_err = stock_backend.set_volume(10, None).unwrap_err();
        assert_eq!(vol_err.code, CliErrorCode::FlashProtectionBlocked);

        let mute_err = stock_backend.set_mute(true).unwrap_err();
        assert_eq!(mute_err.code, CliErrorCode::FlashProtectionBlocked);

        let pg_err = stock_backend
            .set_pre_gain(-6.0, PreGainPurposeArg::Volume)
            .unwrap_err();
        assert_eq!(pg_err.code, CliErrorCode::FlashProtectionBlocked);

        // 原厂支持的 EQ 预设与 BLE F30 声道互换仍应返回 Ok(DeviceMutationResult)。
        let eq = stock_backend.set_eq_preset(EqPreset::Cinema).unwrap();
        assert!(eq.applied);
        let lr = stock_backend.set_lr(true).unwrap();
        assert!(lr.applied);

        // 无传输句柄时严格 Fail-Closed 返回 DEVICE_NOT_FOUND。
        let mut empty_backend = DirectBackend::with_controller(Mm3aController::new(None, None));
        let err = empty_backend.probe().unwrap_err();
        assert_eq!(err.code, CliErrorCode::DeviceNotFound);
    }

    #[test]
    fn direct_backend_ble_only_stock125_probe_and_snapshot_reuse_persistent_runtime() {
        let rt = build_persistent_runtime().unwrap();
        let stock_ble = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
        rt.block_on(async {
            let _ = stock_ble
                .write_gaia(&gaia::f5_set_eq_preset(EqPreset::CustomPeq))
                .await;
            let _ = stock_ble.read_gaia_notification(50).await;
            let _ = stock_ble.write_gaia(&gaia::f16_set_ldac(true)).await;
            let _ = stock_ble.read_gaia_notification(50).await;
        });

        let mut backend = DirectBackend {
            runtime: Some(rt),
            controller: Mm3aController::with_timing(
                None,
                Some(stock_ble),
                ControllerTiming::fast_for_tests(),
            ),
        };

        let probe = backend.probe().unwrap();
        assert_eq!(probe.backend, "direct");
        assert_eq!(probe.track, FirmwareTrack::Stock125);
        assert_eq!(probe.model_name.as_deref(), Some("MOONDROP MM3A"));
        assert_eq!(probe.firmware_version.as_deref(), Some("1.2.5"));
        assert!(probe.capabilities.has_stock_pre_gain_flash_wear_bug);

        let snap = backend.snapshot().unwrap();
        assert_eq!(snap.track, FirmwareTrack::Stock125);
        assert_eq!(snap.firmware_version, "1.2.5");
        assert_eq!(snap.source, InputSource::Bluetooth);
        assert_eq!(snap.eq_preset, EqPreset::CustomPeq);
        assert!(snap.ldac_hires);
        assert!(!snap.lr_reverse);
        assert!(!snap.prompt_tone_muted);
    }

    #[test]
    fn direct_backend_retry_settle_sleep_does_not_panic_outside_tokio_reactor() {
        let mut timing = ControllerTiming::fast_for_tests();
        timing.eq_preset_settle_ms = 5;

        // 1. 临时 runtime（runtime == None）路径：同步线程触发 needs_retry 等待绝不 Panic。
        let mock_ephemeral = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let backend_ephemeral = DirectBackend::with_controller(Mm3aController::with_timing(
            Some(mock_ephemeral.clone()),
            Some(mock_ephemeral),
            timing,
        ));
        let caps_ephemeral = backend_ephemeral.require_device_probe().unwrap();
        let res_ephemeral = backend_ephemeral.build_mutation_result_with_expected_preset(
            &caps_ephemeral,
            "set_eq_preset",
            "00".to_owned(),
            Some(EqPreset::Cinema),
        );
        assert!(res_ephemeral.applied);
        assert_eq!(res_ephemeral.snapshot.eq_preset, EqPreset::Cinema);

        // 2. 持久化 runtime（runtime == Some）路径：真实 CLI 切源/切 EQ 重试等待绝不 Panic。
        let rt = build_persistent_runtime().unwrap();
        let mock_persistent = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
        let backend_persistent = DirectBackend {
            runtime: Some(rt),
            controller: Mm3aController::with_timing(
                Some(mock_persistent.clone()),
                Some(mock_persistent),
                timing,
            ),
        };
        let caps_persistent = backend_persistent.require_device_probe().unwrap();
        let res_persistent = backend_persistent.build_mutation_result_with_expected_preset(
            &caps_persistent,
            "set_eq_preset",
            "00".to_owned(),
            Some(EqPreset::Music),
        );
        assert!(res_persistent.applied);
        assert_eq!(res_persistent.snapshot.eq_preset, EqPreset::Music);
    }
}
