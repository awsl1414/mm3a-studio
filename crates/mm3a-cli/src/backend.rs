//! `DeviceBackend` 抽象与三种实现：`DirectBackend`、`DaemonRpcBackend`（复用 `mm3a-daemon` 跨平台客户端）与 `MockBackend`。

use std::fmt::Write as _;
use std::future::Future;
use std::path::PathBuf;

use clap::ValueEnum;
use mm3a_core::{ClearBtPairConfirmation, Mm3aController, PreGainWritePurpose};
use mm3a_daemon::{DaemonRpcBackend as InnerDaemonRpcBackend, default_daemon_endpoint};
#[cfg(feature = "mock")]
use mm3a_protocol::constants::{HID_REPORT_LEN, MASTER_VOL_MAX, PEQ_BAND_COUNT};
use mm3a_protocol::hid;
use mm3a_protocol::{
    BootConfig, DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, InputSource,
    LedConfig, PeqBand, StereoVuTelemetry,
};
#[cfg(feature = "mock")]
use mm3a_protocol::{
    SleepConfig, V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_PROMPT_TONE_MUTED,
    encode_pre_gain_q88_strict, gaia, recommended_pre_gain_db,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::CliError;

// 避免未在常量模块中公开的字面量魔数重复书写。
#[allow(dead_code)]
mod local_consts {
    pub const BT_GAME_MODE_LATENCY_MS: u16 = 60;
    pub const BT_NORMAL_MODE_LATENCY_MS: u16 = 180;
    pub const DEFAULT_PROMPT_VOLUME: u8 = 50;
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceProbeResult {
    pub backend: String,
    pub track: FirmwareTrack,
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
    fn set_lr(&mut self, reversed: bool) -> Result<DeviceMutationResult, CliError>;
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
    fn set_volume(
        &mut self,
        volume: u8,
        mute: Option<bool>,
    ) -> Result<DeviceMutationResult, CliError>;
    fn set_mute(&mut self, muted: bool) -> Result<DeviceMutationResult, CliError>;
    fn set_auto_sleep(&mut self, enabled: bool) -> Result<DeviceMutationResult, CliError>;
    fn set_sleep(&mut self, enabled: bool, timeout_sec: u16) -> Result<Value, CliError>;
    fn set_led_config(&mut self, cfg: LedConfig) -> Result<Value, CliError>;
    fn set_boot_config(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
    ) -> Result<BootConfig, CliError>;
    fn set_ldac(&mut self, enabled: bool) -> Result<Value, CliError>;
    fn set_bt_game_mode(&mut self, enabled: bool) -> Result<Value, CliError>;
    fn bt_enter_pairing(&mut self) -> Result<Value, CliError>;
    fn bt_clear_pdl(&mut self) -> Result<Value, CliError>;
    fn set_multipoint_labs(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<Value, CliError>;
    fn power_off(&mut self) -> Result<Value, CliError>;
    fn clear_bt_pair_and_power_off(
        &mut self,
        confirm: ClearBtPairConfirmation,
    ) -> Result<Value, CliError>;
    fn set_eq_preset(&mut self, preset: EqPreset) -> Result<DeviceMutationResult, CliError>;
    fn apply_peq_bands(
        &mut self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<Value, CliError>;
}

/// 返回平台默认的本地单拥有者守护进程端点路径。
pub fn resolve_daemon_endpoint(override_path: Option<PathBuf>) -> PathBuf {
    override_path.unwrap_or_else(default_daemon_endpoint)
}

/// 直接调用 `mm3a-core::Mm3aController` 的本地后端实现。
///
/// 未挂载原生设备句柄时严格按 Fail-Closed 返回 `DEVICE_NOT_FOUND`（退出码 `3`），绝不静默回落 Mock。
pub struct DirectBackend {
    controller: Mm3aController,
}

impl DirectBackend {
    pub fn new() -> Self {
        Self {
            controller: Mm3aController::new(None, None),
        }
    }

    fn require_device_probe(&self) -> Result<DeviceCapabilities, CliError> {
        run_async(self.controller.probe_capabilities())?.map_err(CliError::from)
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
            capabilities,
        })
    }

    fn snapshot(&mut self) -> Result<DeviceSnapshot, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.read_v2_snapshot("unknown"))?.map_err(CliError::from)
    }

    fn read_vu_telemetry(&mut self) -> Result<StereoVuTelemetry, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.read_vu_telemetry())?.map_err(CliError::from)
    }

    fn set_source(&mut self, source: InputSource) -> Result<DeviceMutationResult, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.set_input_source(source))?.map_err(CliError::from)?;
        Err(CliError::internal_error("未预期的直连写入完成态"))
    }

    fn set_lr(&mut self, reversed: bool) -> Result<DeviceMutationResult, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.set_lr_reverse(reversed))?.map_err(CliError::from)?;
        Err(CliError::internal_error("未预期的直连写入完成态"))
    }

    fn set_lr_balance(
        &mut self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let (l, r) = run_async(self.controller.set_lr_balance(left_db, right_db, persist))?
            .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "leftAttenuationDb": l,
            "rightAttenuationDb": r,
            "persist": persist,
        }))
    }

    fn set_mono_downmix(&mut self, enabled: bool) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let actual =
            run_async(self.controller.set_mono_downmix(enabled))?.map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "applied": true, "enabled": actual }))
    }

    fn set_pre_gain(
        &mut self,
        db: f32,
        purpose: PreGainPurposeArg,
    ) -> Result<DeviceMutationResult, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.set_pre_gain_db(db, purpose.into()))?.map_err(CliError::from)?;
        Err(CliError::internal_error("未预期的直连写入完成态"))
    }

    fn set_volume(
        &mut self,
        volume: u8,
        mute: Option<bool>,
    ) -> Result<DeviceMutationResult, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.set_master_volume(volume, mute))?.map_err(CliError::from)?;
        Err(CliError::internal_error("未预期的直连写入完成态"))
    }

    fn set_mute(&mut self, muted: bool) -> Result<DeviceMutationResult, CliError> {
        let snap = self.snapshot()?;
        self.set_volume(snap.master_volume, Some(muted))
    }

    fn set_auto_sleep(&mut self, enabled: bool) -> Result<DeviceMutationResult, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.set_auto_sleep(enabled))?.map_err(CliError::from)?;
        Err(CliError::internal_error("未预期的直连写入完成态"))
    }

    fn set_sleep(&mut self, enabled: bool, timeout_sec: u16) -> Result<Value, CliError> {
        let frame = hid::encode_sleep_timeout_write(timeout_sec)?;
        let _ = self.require_device_probe()?;
        run_async(self.controller.set_auto_sleep(enabled))?.map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "timeoutSec": timeout_sec,
            "timeoutFrameHex": bytes_to_hex(&frame[..6]),
        }))
    }

    fn set_led_config(&mut self, cfg: LedConfig) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.set_led_config(&cfg))?.map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "applied": true, "led": cfg }))
    }

    fn set_boot_config(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
    ) -> Result<BootConfig, CliError> {
        let _ = self.require_device_probe()?;
        run_async(
            self.controller
                .set_boot_config(boot_default_source, flags_mask, flags_val),
        )?
        .map_err(CliError::from)
    }

    fn set_ldac(&mut self, enabled: bool) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.set_ldac(enabled))?.map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "applied": true, "enabled": enabled }))
    }

    fn set_bt_game_mode(&mut self, enabled: bool) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let (actual, latency_ms) =
            run_async(self.controller.set_bt_game_mode(enabled))?.map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": actual,
            "latencyMs": latency_ms,
        }))
    }

    fn bt_enter_pairing(&mut self) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.bt_enter_pairing())?.map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "triggered": true }))
    }

    fn bt_clear_pdl(&mut self) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.bt_clear_pdl())?.map_err(CliError::from)?;
        Ok(json!({ "backend": self.name(), "cleared": true }))
    }

    fn set_multipoint_labs(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let (actual, ldac_disabled) = run_async(self.controller.set_multipoint_labs(
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
        ))?
        .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": actual,
            "ldacDisabled": ldac_disabled,
        }))
    }

    fn power_off(&mut self) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.power_off())?.map_err(CliError::from)?;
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
        run_async(self.controller.clear_bt_pair_and_power_off(confirm))?.map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "cleared": true,
            "poweredOff": true,
            "confirmed": true,
        }))
    }

    fn set_eq_preset(&mut self, preset: EqPreset) -> Result<DeviceMutationResult, CliError> {
        let _ = self.require_device_probe()?;
        run_async(self.controller.set_eq_preset(preset))?.map_err(CliError::from)?;
        Err(CliError::internal_error("未预期的直连写入完成态"))
    }

    fn apply_peq_bands(
        &mut self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<Value, CliError> {
        let _ = self.require_device_probe()?;
        let headroom_db = run_async(self.controller.apply_peq_bands(
            bands,
            sample_rate_hz,
            persist,
        ))?
        .map_err(CliError::from)?;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "headroomDb": headroom_db,
            "persist": persist,
        }))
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
        let (_, track, capabilities) = run_async(self.inner.probe())?.map_err(CliError::from)?;
        Ok(DeviceProbeResult {
            backend: self.name().to_owned(),
            track,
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

    fn set_lr(&mut self, reversed: bool) -> Result<DeviceMutationResult, CliError> {
        let (_, val) =
            run_async(self.inner.set_lr_reverse(reversed, None))?.map_err(CliError::from)?;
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

    fn set_volume(
        &mut self,
        volume: u8,
        mute: Option<bool>,
    ) -> Result<DeviceMutationResult, CliError> {
        let (_, val) =
            run_async(self.inner.set_master_volume(volume, mute, None))?.map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(
                format!("解析 device.set_master_volume 结果失败：{err}"),
                None,
            )
        })
    }

    fn set_mute(&mut self, muted: bool) -> Result<DeviceMutationResult, CliError> {
        let (_, val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DeviceSetMute,
            json!({ "muted": muted }),
            None,
        ))?
        .map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(format!("解析 device.set_mute 结果失败：{err}"), None)
        })
    }

    fn set_auto_sleep(&mut self, enabled: bool) -> Result<DeviceMutationResult, CliError> {
        let (_, val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DeviceSetAutoSleep,
            json!({ "enabled": enabled }),
            None,
        ))?
        .map_err(CliError::from)?;
        serde_json::from_value(val).map_err(|err| {
            CliError::protocol_error(format!("解析 device.set_auto_sleep 结果失败：{err}"), None)
        })
    }

    fn set_sleep(&mut self, enabled: bool, timeout_sec: u16) -> Result<Value, CliError> {
        let frame = hid::encode_sleep_timeout_write(timeout_sec)?;
        let (revision, mut val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DeviceSetAutoSleep,
            json!({ "enabled": enabled }),
            None,
        ))?
        .map_err(CliError::from)?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("revision".to_owned(), json!(revision));
            obj.insert("timeoutSec".to_owned(), json!(timeout_sec));
            obj.insert(
                "timeoutFrameHex".to_owned(),
                json!(bytes_to_hex(&frame[..6])),
            );
            obj.insert("timeoutAppliedViaHid".to_owned(), json!(false));
        }
        Ok(val)
    }

    fn set_led_config(&mut self, cfg: LedConfig) -> Result<Value, CliError> {
        let (revision, mut val) =
            run_async(self.inner.set_led_config(&cfg, None))?.map_err(CliError::from)?;
        attach_backend_rev(&mut val, self.name(), revision);
        Ok(val)
    }

    fn set_boot_config(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
    ) -> Result<BootConfig, CliError> {
        let (_, val) = run_async(self.inner.call_value(
            mm3a_daemon::RpcMethod::DeviceSetBootConfig,
            json!({
                "bootDefaultSource": boot_default_source,
                "flagsMask": flags_mask,
                "flagsVal": flags_val,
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

    fn set_bt_game_mode(&mut self, enabled: bool) -> Result<Value, CliError> {
        let (revision, mut val) =
            run_async(self.inner.set_bt_game_mode(enabled, None))?.map_err(CliError::from)?;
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

    fn set_multipoint_labs(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<Value, CliError> {
        let (revision, mut val) = run_async(self.inner.set_multipoint_labs(
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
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
    v2_flags: u8,
    lr_balance_db: (f32, f32),
    mono_downmix: bool,
    bt_game_mode: bool,
    multipoint_labs_enabled: bool,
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
            vu: None,
        };
        let v2_flags = if is_full {
            V2_FLAG_AUTO_SLEEP | V2_FLAG_BOOT_SOURCE_OVERRIDE
        } else {
            0
        };
        Self {
            capabilities,
            snapshot,
            v2_flags,
            lr_balance_db: (0.0, 0.0),
            mono_downmix: false,
            bt_game_mode: false,
            multipoint_labs_enabled: false,
        }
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

    fn set_lr(&mut self, reversed: bool) -> Result<DeviceMutationResult, CliError> {
        let frame_hex = if self.capabilities.supports_hid_lr_reverse {
            let frame = hid::encode_lr_reverse_write(reversed)?;
            bytes_to_hex(&frame[..5])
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
        let frame = hid::encode_lr_balance_write(left_db, right_db, persist)?;
        self.lr_balance_db = (left_db, right_db);
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "leftAttenuationDb": self.lr_balance_db.0,
            "rightAttenuationDb": self.lr_balance_db.1,
            "persist": persist,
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

    fn set_volume(
        &mut self,
        volume: u8,
        mute: Option<bool>,
    ) -> Result<DeviceMutationResult, CliError> {
        if !self.capabilities.supports_hid_master_vol && !self.capabilities.supports_ble_gaia_f31 {
            return Err(CliError::unsupported_capability(
                "易失硬件主音量（HID 0x24 / GAIA F31）需要自定义固件 v2-full",
                Some(json!({
                    "currentTrack": track_label(self.capabilities.track),
                    "requiredTrack": "custom_v2_full",
                    "feature": "master_volume",
                })),
            ));
        }
        let frame = hid::encode_master_vol_write(volume, mute)?;
        self.snapshot.master_volume = volume.min(MASTER_VOL_MAX);
        if let Some(m) = mute {
            self.snapshot.muted = m;
        }
        Ok(DeviceMutationResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            action: "set_volume".to_owned(),
            applied: true,
            transport_frame_hex: bytes_to_hex(&frame[..6]),
            snapshot: self.snapshot.clone(),
        })
    }

    fn set_mute(&mut self, muted: bool) -> Result<DeviceMutationResult, CliError> {
        self.set_volume(self.snapshot.master_volume, Some(muted))
    }

    fn set_auto_sleep(&mut self, enabled: bool) -> Result<DeviceMutationResult, CliError> {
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
        let frame = hid::encode_auto_sleep_write(enabled)?;
        self.snapshot.sleep.auto_sleep_enabled = enabled;
        Ok(DeviceMutationResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            action: "set_auto_sleep".to_owned(),
            applied: true,
            transport_frame_hex: bytes_to_hex(&frame[..5]),
            snapshot: self.snapshot.clone(),
        })
    }

    fn set_sleep(&mut self, enabled: bool, timeout_sec: u16) -> Result<Value, CliError> {
        let frame = hid::encode_sleep_timeout_write(timeout_sec)?;
        let res = self.set_auto_sleep(enabled)?;
        self.snapshot.sleep.timeout_sec = timeout_sec;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "timeoutSec": timeout_sec,
            "transportFrameHex": res.transport_frame_hex,
            "timeoutFrameHex": bytes_to_hex(&frame[..6]),
            "timeoutAppliedViaHid": true,
            "snapshot": self.snapshot,
        }))
    }

    fn set_led_config(&mut self, cfg: LedConfig) -> Result<Value, CliError> {
        self.require_v2_full("led_ctrl")?;
        let frame = hid::encode_led_ctrl_write(&cfg)?;
        self.snapshot.led = cfg;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "led": cfg,
            "transportFrameHex": bytes_to_hex(&frame[..10]),
        }))
    }

    fn set_boot_config(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
    ) -> Result<BootConfig, CliError> {
        self.require_v2_full("boot_config")?;
        let _ = hid::encode_boot_config_write(boot_default_source, flags_mask, flags_val)?;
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

    fn set_bt_game_mode(&mut self, enabled: bool) -> Result<Value, CliError> {
        self.require_v2_full("bt_game_mode")?;
        let frame = hid::encode_bt_game_mode_write(enabled)?;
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
            "transportFrameHex": bytes_to_hex(&frame[..6]),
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

    fn set_multipoint_labs(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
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
        let frame =
            hid::encode_bt_multipoint_labs_write(enabled, enabled && disable_ldac_automatically)?;
        let ldac_disabled = enabled && disable_ldac_automatically && self.snapshot.ldac_hires;
        if ldac_disabled {
            self.snapshot.ldac_hires = false;
        }
        self.multipoint_labs_enabled = enabled;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "ldacDisabled": ldac_disabled,
            "transportFrameHex": bytes_to_hex(&frame[..7]),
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

    fn apply_peq_bands(
        &mut self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<Value, CliError> {
        if bands.len() != PEQ_BAND_COUNT {
            return Err(CliError::invalid_args(
                format!("PEQ 频段数必须为 {PEQ_BAND_COUNT}，实际为 {}", bands.len()),
                Some(json!({ "actualBandCount": bands.len() })),
            ));
        }
        for band in bands {
            hid::validate_peq_band(band)?;
        }
        let headroom_db = recommended_pre_gain_db(bands, sample_rate_hz);
        self.snapshot.pre_gain_db = headroom_db;
        self.snapshot.eq_preset = EqPreset::CustomPeq;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "headroomDb": headroom_db,
            "persist": persist,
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
        BackendMode::Direct => Ok(Box::new(DirectBackend::new())),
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
                Ok(Box::new(DirectBackend::new()))
            }
        }
    }
}
