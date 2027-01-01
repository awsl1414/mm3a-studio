//! `DeviceBackend` 异步设备后端抽象与三种实现：
//! `DirectBackend`、`DaemonRpcBackend`（复用 `mm3a-daemon` 跨平台客户端）与 `MockBackend`。

pub mod auto;
pub mod daemon;
pub mod direct;
#[cfg(feature = "mock")]
pub mod mock;
#[cfg(feature = "mock")]
mod mock_extended;
#[cfg(all(test, feature = "mock"))]
mod tests;
pub mod transport_helpers;

use clap::ValueEnum;
use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, ClearBtPairConfirmation, PreGainWritePurpose,
    RamSnapshotRegion,
};
use mm3a_protocol::{
    BootConfig, DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, InputSource,
    LedConfig, MuteAction, PeqBand, PersistenceMode, StereoVuTelemetry, VolumeCommand,
};
#[cfg(all(test, feature = "mock"))]
use mm3a_protocol::{SwitchFeature, switch_persistence_policy};
pub use mm3a_transport::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use self::auto::{create_backend, resolve_daemon_endpoint};
pub use self::daemon::DaemonRpcBackend;
pub use self::direct::DirectBackend;
#[cfg(all(test, feature = "mock"))]
pub use self::mock::MockBackend;
use crate::error::CliError;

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

/// 面向 CLI 与本地守护进程的统一异步设备访问后端抽象（对象安全，支持 `Box<dyn DeviceBackend>`）。
pub trait DeviceBackend: Send {
    fn name(&self) -> &'static str;

    /// 命令收尾时优雅释放异步传输资源（例如直连 BLE GATT 断开）。
    fn shutdown(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }

    fn probe(&mut self) -> BoxFuture<'_, Result<DeviceProbeResult, CliError>>;

    fn status(&mut self) -> BoxFuture<'_, Result<DeviceStatusResult, CliError>> {
        Box::pin(async move {
            let probe = self.probe().await?;
            let snapshot = self.snapshot().await?;
            Ok(DeviceStatusResult {
                backend: probe.backend,
                track: probe.track,
                connected: true,
                capabilities: probe.capabilities,
                snapshot,
            })
        })
    }

    fn snapshot(&mut self) -> BoxFuture<'_, Result<DeviceSnapshot, CliError>>;

    fn read_vu_telemetry(&mut self) -> BoxFuture<'_, Result<StereoVuTelemetry, CliError>>;

    fn set_source(
        &mut self,
        source: InputSource,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>>;

    #[cfg(all(test, feature = "mock"))]
    fn set_lr(&mut self, reversed: bool) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        self.set_lr_with_persistence(
            reversed,
            switch_persistence_policy(SwitchFeature::LrReverse).default_mode(),
        )
    }

    fn set_lr_with_persistence(
        &mut self,
        reversed: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>>;

    fn set_lr_balance(
        &mut self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> BoxFuture<'_, Result<Value, CliError>>;

    fn set_mono_downmix(&mut self, enabled: bool) -> BoxFuture<'_, Result<Value, CliError>>;

    fn set_pre_gain(
        &mut self,
        db: f32,
        purpose: PreGainPurposeArg,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>>;

    fn apply_volume_command(
        &mut self,
        cmd: VolumeCommand,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>>;

    #[cfg(all(test, feature = "mock"))]
    fn set_volume(
        &mut self,
        volume: u8,
        mute: Option<bool>,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        self.apply_volume_command(VolumeCommand::Absolute {
            level: volume,
            mute: MuteAction::from_opt_bool(mute),
            persistence: switch_persistence_policy(SwitchFeature::MasterVolume).default_mode(),
        })
    }

    #[cfg(all(test, feature = "mock"))]
    fn set_mute(&mut self, muted: bool) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        self.apply_volume_command(VolumeCommand::MuteOnly(MuteAction::from_opt_bool(Some(
            muted,
        ))))
    }

    #[cfg(all(test, feature = "mock"))]
    fn set_auto_sleep(
        &mut self,
        enabled: bool,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        self.set_auto_sleep_with_persistence(
            enabled,
            switch_persistence_policy(SwitchFeature::AutoSleep).default_mode(),
        )
    }

    fn set_auto_sleep_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>>;

    #[cfg(all(test, feature = "mock"))]
    fn set_sleep(
        &mut self,
        enabled: bool,
        timeout_sec: u16,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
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
    ) -> BoxFuture<'_, Result<Value, CliError>>;

    fn set_led_config(&mut self, cfg: LedConfig) -> BoxFuture<'_, Result<Value, CliError>>;

    fn set_boot_config_with_persistence(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<BootConfig, CliError>>;

    fn set_ldac(&mut self, enabled: bool) -> BoxFuture<'_, Result<Value, CliError>>;

    fn set_bt_game_mode_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<Value, CliError>>;

    fn bt_enter_pairing(&mut self) -> BoxFuture<'_, Result<Value, CliError>>;

    fn bt_clear_pdl(&mut self) -> BoxFuture<'_, Result<Value, CliError>>;

    #[cfg(all(test, feature = "mock"))]
    fn set_multipoint_labs(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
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
    ) -> BoxFuture<'_, Result<Value, CliError>>;

    fn power_off(&mut self) -> BoxFuture<'_, Result<Value, CliError>>;

    fn clear_bt_pair_and_power_off(
        &mut self,
        confirm: ClearBtPairConfirmation,
    ) -> BoxFuture<'_, Result<Value, CliError>>;

    fn set_eq_preset(
        &mut self,
        preset: EqPreset,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>>;

    fn read_peq_bands(&mut self) -> BoxFuture<'_, Result<Vec<PeqBand>, CliError>>;

    fn apply_peq_bands<'a>(
        &'a mut self,
        bands: &'a [PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> BoxFuture<'a, Result<Value, CliError>> {
        self.apply_peq_bands_with_pre_gain(bands, sample_rate_hz, None, persist)
    }

    fn apply_peq_bands_with_pre_gain<'a>(
        &'a mut self,
        bands: &'a [PeqBand],
        sample_rate_hz: f64,
        override_pre_gain_db: Option<f32>,
        persist: bool,
    ) -> BoxFuture<'a, Result<Value, CliError>>;

    fn debug_agent_status(&mut self) -> BoxFuture<'_, Result<Value, CliError>>;

    fn debug_agent_arm(&mut self, armed: bool) -> BoxFuture<'_, Result<Value, CliError>>;

    fn debug_ring_log(&mut self) -> BoxFuture<'_, Result<Value, CliError>>;

    fn debug_ram_peek(&mut self, addr: u32, len: u8) -> BoxFuture<'_, Result<Value, CliError>>;

    fn debug_ram_snapshot<'a>(
        &'a mut self,
        regions: &'a [RamSnapshotRegion],
    ) -> BoxFuture<'a, Result<Value, CliError>>;

    fn debug_acm_i2c_read(
        &mut self,
        req: AcmI2cReadRequest,
    ) -> BoxFuture<'_, Result<Value, CliError>>;

    fn debug_acm_i2c_write<'a>(
        &'a mut self,
        req: &'a AcmI2cWriteRequest,
    ) -> BoxFuture<'a, Result<Value, CliError>>;
}
