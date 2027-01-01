//! 配置项持久性模式与能力轨道感知的全局开关持久化策略表（单一真相源）。

use serde::{Deserialize, Serialize};

use crate::capabilities::FirmwareTrack;
use crate::error::ProtocolError;

/// 配置项写入持久性模式（强类型枚举，杜绝跨层裸布尔 `persist` 歧义）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum PersistenceMode {
    /// 仅修改设备 RAM，零 SPI NOR Flash 擦写（断电后恢复 NVRAM 默认值）。
    Temporary = 0,
    /// 修改 RAM 并同步落盘至 NVRAM（断电重启后保留）。
    Persistent = 1,
}

impl PersistenceMode {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn as_bool(self) -> bool {
        matches!(self, Self::Persistent)
    }

    pub const fn from_bool(persist: bool) -> Self {
        if persist {
            Self::Persistent
        } else {
            Self::Temporary
        }
    }
}

impl TryFrom<u8> for PersistenceMode {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Temporary),
            1 => Ok(Self::Persistent),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "PersistenceMode",
                value,
            }),
        }
    }
}

/// 统一设备功能开关标识（作为 [`switch_persistence_policy`] 全局策略表的索引键）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SwitchFeature {
    MasterVolume,
    LrReverse,
    AutoSleep,
    SleepTimeout,
    LedConfig,
    BootConfig,
    PeqBands,
    BtGameMode,
    MultipointLabs,
    LrBalance,
    MonoDownmix,
    OffTimer,
    DebugAgentArm,
    InputSource,
    EqPreset,
    Ldac,
    /// `v2-full+` 经 `boot_config` (`V2_FLAG_PROMPT_TONE_MUTED`) + 运行时 `HID 0x2B` / BLE `F14` 提供的提示音静音控制。
    PromptToneMuted,
    PromptToneGaia,
}

/// 开关类配置项的持久/临时策略声明（单一真相源，消除 Core/Daemon/CLI/UI 各自硬编码）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SwitchPersistencePolicy {
    /// 同时支持临时（RAM）与持久（NVRAM），未显式指定时采用 `default_mode`。
    DualMode { default_mode: PersistenceMode },
    /// 仅允许 RAM 临时态，严禁落盘。
    TemporaryOnly,
    /// 仅支持持久落盘态（固件硬件机制总是落盘）。
    PersistentOnly,
}

impl SwitchPersistencePolicy {
    /// 返回未显式指定模式时该功能应使用的默认持久性模式。
    pub const fn default_mode(self) -> PersistenceMode {
        match self {
            Self::DualMode { default_mode } => default_mode,
            Self::TemporaryOnly => PersistenceMode::Temporary,
            Self::PersistentOnly => PersistenceMode::Persistent,
        }
    }

    /// 判断该策略是否允许调用方请求指定的 [`PersistenceMode`]。
    pub const fn supports(self, mode: PersistenceMode) -> bool {
        match self {
            Self::DualMode { .. } => true,
            Self::TemporaryOnly => matches!(mode, PersistenceMode::Temporary),
            Self::PersistentOnly => matches!(mode, PersistenceMode::Persistent),
        }
    }

    /// 按策略解析并校验可选的调用方持久性请求；不兼容时 Fail-Closed 返回错误。
    pub fn resolve(
        self,
        requested: Option<PersistenceMode>,
    ) -> Result<PersistenceMode, ProtocolError> {
        match requested {
            None => Ok(self.default_mode()),
            Some(mode) if self.supports(mode) => Ok(mode),
            Some(mode) => Err(ProtocolError::InvalidParameter {
                field: "persistence",
                reason: format!("当前功能策略 {self:?} 不支持持久性模式 {mode:?}"),
            }),
        }
    }
}

/// 能力感知的全局开关持久/临时策略表唯一真相源（以各固件轨道真实实现为唯一基础）。
pub const fn switch_persistence_policy_for_track(
    feature: SwitchFeature,
    track: FirmwareTrack,
) -> SwitchPersistencePolicy {
    match feature {
        // 主音量与游戏模式默认临时（零 Flash 磨损），按需可显式持久。
        SwitchFeature::MasterVolume | SwitchFeature::BtGameMode => {
            SwitchPersistencePolicy::DualMode {
                default_mode: PersistenceMode::Temporary,
            }
        }
        // 左右声道互换：原厂 1.2.5 的 BLE GAIA F30 仅写 RAM 0x4E551（断电不保存，RAM-only）；
        // v2-lite `HID 0x30`（及 v2 F30 hook）恒定落盘；v2-full+ 支持双模式（纯 BLE 仍受限于 F30 恒定落盘）。
        SwitchFeature::LrReverse => match track {
            FirmwareTrack::Stock125 => SwitchPersistencePolicy::TemporaryOnly,
            FirmwareTrack::V2Lite => SwitchPersistencePolicy::PersistentOnly,
            FirmwareTrack::V2Full | FirmwareTrack::V2Debug => SwitchPersistencePolicy::DualMode {
                default_mode: PersistenceMode::Persistent,
            },
        },
        // 提示音静音：v2-full+ 经 `boot_config` (`V2_FLAG_PROMPT_TONE_MUTED`, persist=0/1) + 运行时 `HID 0x2B`/BLE `F14`
        // 原生支持双模式；原厂/v2-lite 无 `boot_config` 仅支持原厂持久通道。
        SwitchFeature::PromptToneMuted => match track {
            FirmwareTrack::Stock125 | FirmwareTrack::V2Lite => {
                SwitchPersistencePolicy::PersistentOnly
            }
            FirmwareTrack::V2Full | FirmwareTrack::V2Debug => SwitchPersistencePolicy::DualMode {
                default_mode: PersistenceMode::Persistent,
            },
        },
        // 配置类双模式开关默认持久，按需可显式设为临时（仅 RAM 试听/自动化场景）。
        SwitchFeature::AutoSleep
        | SwitchFeature::SleepTimeout
        | SwitchFeature::LedConfig
        | SwitchFeature::BootConfig
        | SwitchFeature::PeqBands
        | SwitchFeature::MultipointLabs
        | SwitchFeature::LrBalance => SwitchPersistencePolicy::DualMode {
            default_mode: PersistenceMode::Persistent,
        },
        // 仅 RAM 易失态（不落盘 NVRAM）。
        SwitchFeature::MonoDownmix | SwitchFeature::OffTimer | SwitchFeature::DebugAgentArm => {
            SwitchPersistencePolicy::TemporaryOnly
        }
        // 原厂/底层机制恒定落盘 NVRAM 的功能。
        SwitchFeature::InputSource
        | SwitchFeature::EqPreset
        | SwitchFeature::Ldac
        | SwitchFeature::PromptToneGaia => SwitchPersistencePolicy::PersistentOnly,
    }
}

/// 全局开关持久/临时策略表（`v2-full` 完整能力视图；按轨道查询请调用 [`switch_persistence_policy_for_track`]）。
pub const fn switch_persistence_policy(feature: SwitchFeature) -> SwitchPersistencePolicy {
    switch_persistence_policy_for_track(feature, FirmwareTrack::V2Full)
}
