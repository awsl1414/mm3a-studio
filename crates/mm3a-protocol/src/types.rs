//! 传输层、核心层、CLI 与界面共享的核心领域枚举和状态结构。

use serde::{Deserialize, Serialize};

use crate::constants::{
    HID_DEBUG_AGENT_RING_LOG_LEN, HID_MASTER_VOL_MUTE_TOGGLE, HID_MASTER_VOL_MUTE_UNCHANGED,
    INTERNAL_MODE_AUX, INTERNAL_MODE_BT, INTERNAL_MODE_COAX, INTERNAL_MODE_OPTICAL,
    INTERNAL_MODE_USB, INTERNAL_MODE_USB_WAIT_ENUM, LED_BRIGHTNESS_MAX, MASTER_VOL_DELTA_MAX,
    MASTER_VOL_DELTA_MIN, MASTER_VOL_MAX, SYS52_RATE_44K1, SYS52_RATE_48K, SYS52_RATE_88K2,
    SYS52_RATE_96K, V2_DBG_EVT_ARM, V2_DBG_EVT_DISARM, V2_DBG_EVT_EP0_GET_CUR,
    V2_DBG_EVT_EP0_GET_RANGE, V2_DBG_EVT_EP0_OTHER, V2_DBG_EVT_EP0_SET_MUTE,
    V2_DBG_EVT_EP0_SET_VOL, V2_DBG_EVT_I2C_BLOCK, V2_DBG_EVT_I2C_NACK, V2_DBG_EVT_I2C_READ,
    V2_DBG_EVT_I2C_WRITE, V2_DBG_EVT_PEEK, V2_NVRAM_DEFAULT_CUSTOM_RGB,
};
use crate::error::ProtocolError;
use crate::nvram::{
    V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LED_MODE_MASK,
    V2_FLAG_LED_VU_RHYTHM, V2_FLAG_USB_KEEPALIVE,
};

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
        // 左右声道互换：v2-lite `HID 0x30`（及原厂 F30）仅实现了恒定落盘；v2-full+ 支持双模式。
        SwitchFeature::LrReverse => match track {
            FirmwareTrack::Stock125 | FirmwareTrack::V2Lite => {
                SwitchPersistencePolicy::PersistentOnly
            }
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

/// 主音量静音控制强类型动作枚举（对齐 `HID 0x24` 与 `GAIA F31 op 0x04` 线协议字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum MuteAction {
    Unmute = 0,
    Mute = 1,
    Toggle = HID_MASTER_VOL_MUTE_TOGGLE,
    Unchanged = HID_MASTER_VOL_MUTE_UNCHANGED,
}

impl MuteAction {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn from_opt_bool(muted: Option<bool>) -> Self {
        match muted {
            Some(false) => Self::Unmute,
            Some(true) => Self::Mute,
            None => Self::Unchanged,
        }
    }
}

impl TryFrom<u8> for MuteAction {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Unmute),
            1 => Ok(Self::Mute),
            HID_MASTER_VOL_MUTE_TOGGLE => Ok(Self::Toggle),
            HID_MASTER_VOL_MUTE_UNCHANGED => Ok(Self::Unchanged),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "MuteAction",
                value,
            }),
        }
    }
}

/// 强类型硬件主音量控制命令（统一覆盖绝对设定、相对步进与仅静音翻转）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VolumeCommand {
    /// 设定绝对硬件主音量档位（`0..=16`）、静音动作与持久性模式。
    Absolute {
        level: u8,
        mute: MuteAction,
        persistence: PersistenceMode,
    },
    /// 相对步进硬件主音量（严格校验 `delta ∈ -16..=16`，零 Flash 磨损）。
    RelativeStep { delta: i8, unmute_on_up: bool },
    /// 仅变更静音态而不改变当前音量档位（线协议 `vol = 0xFF`）。
    MuteOnly(MuteAction),
}

impl VolumeCommand {
    pub const fn absolute(level: u8, mute: MuteAction, persistence: PersistenceMode) -> Self {
        Self::Absolute {
            level,
            mute,
            persistence,
        }
    }

    pub const fn relative_step(delta: i8, unmute_on_up: bool) -> Self {
        Self::RelativeStep {
            delta,
            unmute_on_up,
        }
    }

    pub const fn toggle_mute() -> Self {
        Self::MuteOnly(MuteAction::Toggle)
    }

    /// 校验命令参数边界（`level <= 16`、`delta ∈ -16..=16`）。
    pub fn validate(self) -> Result<(), ProtocolError> {
        match self {
            Self::Absolute { level, .. } => {
                if level > MASTER_VOL_MAX {
                    return Err(ProtocolError::InvalidParameter {
                        field: "volume",
                        reason: format!("期望范围 0..={MASTER_VOL_MAX}，实际为 {level}"),
                    });
                }
                Ok(())
            }
            Self::RelativeStep { delta, .. } => {
                if !(MASTER_VOL_DELTA_MIN..=MASTER_VOL_DELTA_MAX).contains(&delta) {
                    return Err(ProtocolError::InvalidParameter {
                        field: "delta",
                        reason: format!(
                            "期望相对步进范围 {MASTER_VOL_DELTA_MIN}..={MASTER_VOL_DELTA_MAX}，实际为 {delta}"
                        ),
                    });
                }
                Ok(())
            }
            Self::MuteOnly(MuteAction::Unchanged) => Err(ProtocolError::InvalidParameter {
                field: "mute",
                reason: "仅静音模式（0xFF）仅接受 unmute(0)、mute(1) 或 toggle(2)，固件拒绝 unchanged(0xFF)".to_owned(),
            }),
            Self::MuteOnly(_) => Ok(()),
        }
    }
}

/// `v2-debug` `HID 0x3E sub_op 0` 调试代理武装状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DebugAgentStatus {
    pub armed: bool,
    pub ring_head: u8,
}

/// `v2-debug` 5 字节自动诊断环形日志单条结构化事件（严格对齐 `v2_common.inc` 与 `module_debug.S`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DebugRingEvent {
    Empty,
    Ep0SetMute,
    Ep0SetVol,
    Ep0GetCur,
    Ep0GetRange,
    Ep0Other,
    I2cRead,
    I2cWrite,
    I2cNack,
    I2cBlock,
    Disarm,
    Arm,
    RamPeek,
    Custom { code: u8 },
}

impl DebugRingEvent {
    /// 将 1 字节固件环形日志事件码确定性解码为强类型枚举。
    pub const fn from_byte(byte: u8) -> Self {
        match byte {
            0x00 => Self::Empty,
            V2_DBG_EVT_EP0_SET_MUTE => Self::Ep0SetMute,
            V2_DBG_EVT_EP0_SET_VOL => Self::Ep0SetVol,
            V2_DBG_EVT_EP0_GET_CUR => Self::Ep0GetCur,
            V2_DBG_EVT_EP0_GET_RANGE => Self::Ep0GetRange,
            V2_DBG_EVT_EP0_OTHER => Self::Ep0Other,
            V2_DBG_EVT_I2C_READ => Self::I2cRead,
            V2_DBG_EVT_I2C_WRITE => Self::I2cWrite,
            V2_DBG_EVT_I2C_NACK => Self::I2cNack,
            V2_DBG_EVT_I2C_BLOCK => Self::I2cBlock,
            V2_DBG_EVT_DISARM => Self::Disarm,
            V2_DBG_EVT_ARM => Self::Arm,
            V2_DBG_EVT_PEEK => Self::RamPeek,
            code => Self::Custom { code },
        }
    }

    /// 反向编码为固件 1 字节事件码。
    pub const fn as_byte(self) -> u8 {
        match self {
            Self::Empty => 0x00,
            Self::Ep0SetMute => V2_DBG_EVT_EP0_SET_MUTE,
            Self::Ep0SetVol => V2_DBG_EVT_EP0_SET_VOL,
            Self::Ep0GetCur => V2_DBG_EVT_EP0_GET_CUR,
            Self::Ep0GetRange => V2_DBG_EVT_EP0_GET_RANGE,
            Self::Ep0Other => V2_DBG_EVT_EP0_OTHER,
            Self::I2cRead => V2_DBG_EVT_I2C_READ,
            Self::I2cWrite => V2_DBG_EVT_I2C_WRITE,
            Self::I2cNack => V2_DBG_EVT_I2C_NACK,
            Self::I2cBlock => V2_DBG_EVT_I2C_BLOCK,
            Self::Disarm => V2_DBG_EVT_DISARM,
            Self::Arm => V2_DBG_EVT_ARM,
            Self::RamPeek => V2_DBG_EVT_PEEK,
            Self::Custom { code } => code,
        }
    }

    /// 返回事件所属子系统分类标识（`ep0` / `i2c` / `agent` / `custom` / `empty`）。
    pub const fn category(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Ep0SetMute
            | Self::Ep0SetVol
            | Self::Ep0GetCur
            | Self::Ep0GetRange
            | Self::Ep0Other => "ep0",
            Self::I2cRead | Self::I2cWrite | Self::I2cNack | Self::I2cBlock => "i2c",
            Self::Disarm | Self::Arm | Self::RamPeek => "agent",
            Self::Custom { .. } => "custom",
        }
    }

    /// 返回稳定的事件短名称（用于 CLI / 诊断日志与结构化序列化）。
    pub const fn code_name(self) -> &'static str {
        match self {
            Self::Empty => "EMPTY",
            Self::Ep0SetMute => "EP0_SET_MUTE",
            Self::Ep0SetVol => "EP0_SET_VOL",
            Self::Ep0GetCur => "EP0_GET_CUR",
            Self::Ep0GetRange => "EP0_GET_RANGE",
            Self::Ep0Other => "EP0_OTHER",
            Self::I2cRead => "I2C_READ",
            Self::I2cWrite => "I2C_WRITE",
            Self::I2cNack => "I2C_NACK",
            Self::I2cBlock => "I2C_BLOCK",
            Self::Disarm => "DISARM",
            Self::Arm => "ARM",
            Self::RamPeek => "RAM_PEEK",
            Self::Custom { .. } => "CUSTOM",
        }
    }
}

/// `v2-debug` `HID 0x3E sub_op 1` 5 字节诊断环形日志快照。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DebugRingLog {
    pub head: u8,
    pub entries: [u8; HID_DEBUG_AGENT_RING_LOG_LEN],
}

impl DebugRingLog {
    /// 按槽位索引 `0..5` 解码全部 5 条环形日志事件。
    pub fn decoded_entries(&self) -> [DebugRingEvent; HID_DEBUG_AGENT_RING_LOG_LEN] {
        self.entries.map(DebugRingEvent::from_byte)
    }

    /// 按时间顺序（从最旧到最新，以 `head % 5` 为起点）返回 5 个槽位的 `(slot, raw_byte, event)`。
    pub fn chronological_entries(
        &self,
    ) -> [(usize, u8, DebugRingEvent); HID_DEBUG_AGENT_RING_LOG_LEN] {
        let start = usize::from(self.head) % HID_DEBUG_AGENT_RING_LOG_LEN;
        std::array::from_fn(|i| {
            let slot = (start + i) % HID_DEBUG_AGENT_RING_LOG_LEN;
            let raw = self.entries[slot];
            (slot, raw, DebugRingEvent::from_byte(raw))
        })
    }
}

/// `XCOD+0x97AFC` 固件滤波器编码查表：协议枚举 `0..=5` → 固件内部字节。
pub const FILTER_TYPE_TO_INTERNAL_LUT: [u8; 6] = [0xFF, 0x03, 0x00, 0x04, 0x01, 0x02];

/// 显式危险硬件操作确认凭证（用于防误触触发 `HID 0x05` 清配对并关机，勘误 E-11）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DangerousActionConfirm {
    Confirmed,
}

/// 硬件音频输入源（`*(u8*)0x4E557`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[repr(u8)]
pub enum InputSource {
    Bluetooth = 0,
    Usb = 1,
    Aux = 2,
    Optical = 3,
    Coax = 4,
}

impl InputSource {
    /// 返回该输入源对应的固件内部 `MODE`（`*(u8*)0x4E4C0`）。
    ///
    /// USB 在激活态为 `6`，等待枚举期间为 `19`。
    pub const fn internal_mode(self) -> u8 {
        match self {
            Self::Bluetooth => INTERNAL_MODE_BT,
            Self::Usb => INTERNAL_MODE_USB,
            Self::Aux => INTERNAL_MODE_AUX,
            Self::Optical => INTERNAL_MODE_OPTICAL,
            Self::Coax => INTERNAL_MODE_COAX,
        }
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_internal_mode(mode: u8) -> Option<Self> {
        match mode {
            INTERNAL_MODE_BT => Some(Self::Bluetooth),
            INTERNAL_MODE_USB | INTERNAL_MODE_USB_WAIT_ENUM => Some(Self::Usb),
            INTERNAL_MODE_AUX => Some(Self::Aux),
            INTERNAL_MODE_COAX => Some(Self::Coax),
            INTERNAL_MODE_OPTICAL => Some(Self::Optical),
            _ => None,
        }
    }
}

impl TryFrom<u8> for InputSource {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Bluetooth),
            1 => Ok(Self::Usb),
            2 => Ok(Self::Aux),
            3 => Ok(Self::Optical),
            4 => Ok(Self::Coax),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "InputSource",
                value,
            }),
        }
    }
}

/// `HiFi4` DSP 均衡器预设槽位（`*(u8*)0x4E4F4`，NVRAM 键 `0xF3`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[repr(u8)]
pub enum EqPreset {
    Monitor = 0,
    Music = 1,
    Cinema = 2,
    Game = 3,
    /// 原厂未公开的平直槽位（`eq_classic.eq`）。
    HiddenFlat4 = 4,
    /// 原厂未公开的平直槽位（`eq_country.eq`）。
    HiddenFlat5 = 5,
    /// 自定义 8 段参数均衡器（`0x3F`）。
    CustomPeq = 63,
}

impl EqPreset {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

impl TryFrom<u8> for EqPreset {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Monitor),
            1 => Ok(Self::Music),
            2 => Ok(Self::Cinema),
            3 => Ok(Self::Game),
            4 => Ok(Self::HiddenFlat4),
            5 => Ok(Self::HiddenFlat5),
            63 => Ok(Self::CustomPeq),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "EqPreset",
                value,
            }),
        }
    }
}

/// `USB HID 0x09` 线协议中的参数均衡器 Biquad 滤波器类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[repr(u8)]
pub enum FilterType {
    Off = 0,
    LowShelf = 1,
    Peaking = 2,
    HighShelf = 3,
    LowPass = 4,
    HighPass = 5,
}

impl FilterType {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// 查表 `XCOD+0x97AFC`：将协议枚举编码为 `RAM 0x24FF0` / `GAIA F5` 内部滤波器字节。
    pub const fn to_internal_byte(self) -> u8 {
        FILTER_TYPE_TO_INTERNAL_LUT[self as usize]
    }

    /// 反向查表 `XCOD+0x97AF4`：将固件内部滤波器字节解码为协议枚举。
    pub fn from_internal_byte(byte: u8) -> Result<Self, ProtocolError> {
        match byte {
            0xFF => Ok(Self::Off),
            0x03 => Ok(Self::LowShelf),
            0x00 => Ok(Self::Peaking),
            0x04 => Ok(Self::HighShelf),
            0x01 => Ok(Self::LowPass),
            0x02 => Ok(Self::HighPass),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "InternalFilterType",
                value: byte,
            }),
        }
    }
}

impl TryFrom<u8> for FilterType {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Off),
            1 => Ok(Self::LowShelf),
            2 => Ok(Self::Peaking),
            3 => Ok(Self::HighShelf),
            4 => Ok(Self::LowPass),
            5 => Ok(Self::HighPass),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "FilterType",
                value,
            }),
        }
    }
}

/// 单个参数均衡器频段（`0..=7` 或 18 段固件上的 `0..=17`）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PeqBand {
    pub index: u8,
    pub freq_hz: u16,
    pub q: f32,
    pub gain_db: f32,
    pub filter_type: FilterType,
}

impl PeqBand {
    /// 创建指定索引与中心频率的 0 dB 平直（旁路）`PEQ` 频段。
    pub const fn flat(index: u8, freq_hz: u16) -> Self {
        Self {
            index,
            freq_hz,
            q: 1.0,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        }
    }

    /// 创建指定索引的关闭（`FilterType::Off`）`PEQ` 占位频段。
    pub const fn off(index: u8) -> Self {
        Self {
            index,
            freq_hz: 1_000,
            q: 1.0,
            gain_db: 0.0,
            filter_type: FilterType::Off,
        }
    }
}

/// 探测到的固件能力轨道（ADR-001）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum FirmwareTrack {
    /// 官方原厂 `1.2.5`（及更早的 `1.2.3`/`1.2.4`）固件。
    Stock125,
    /// 统一自定义固件 `v2-lite`（UAC1 FU2 + Flash 磨损修复 + HID `0x30`/`0x2D` + OTA 保护）。
    V2Lite,
    /// 统一自定义固件 `v2-full`（动态自动休眠、LED RGB、原子快照、BLE F31）。
    V2Full,
    /// 统一自定义固件 `v2-debug`（`v2_profile_id == 3`，仅只读诊断扩展，永久禁用 `HID 0x3A`）。
    V2Debug,
}

/// 根据已连接 MM3A 设备探测结果派生的能力矩阵。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct DeviceCapabilities {
    pub track: FirmwareTrack,
    /// 设备当前固件实际支持的硬件 PEQ 频段上限（原厂/`v2-lite` 为 `8`，`v2-full`/`v2-debug` 为 `18`）。
    pub max_peq_bands: u8,
    pub supports_uac_master_vol: bool,
    pub supports_volatile_pre_gain: bool,
    pub supports_explicit_flash_save: bool,
    pub supports_hid_input_switch: bool,
    pub supports_hid_lr_reverse: bool,
    pub supports_hid_auto_sleep: bool,
    pub supports_hid_master_vol: bool,
    pub supports_hid_led_rgb: bool,
    pub supports_hid_snapshot: bool,
    pub supports_hid_boot_config: bool,
    pub supports_ble_gaia_f5: bool,
    pub supports_ble_gaia_f14: bool,
    pub supports_ble_gaia_f16: bool,
    pub supports_ble_gaia_f23: bool,
    pub supports_ble_gaia_f24: bool,
    pub supports_ble_gaia_f30: bool,
    pub supports_ble_gaia_f31: bool,
    pub supports_v2_ota_reboot_guard: bool,
    /// 在原厂 `1.2.5` 上为 `true`：每次数值变化的 `HID 0x23` 写入都会触发内部 SPI NOR Flash 擦写。
    pub has_stock_pre_gain_flash_wear_bug: bool,
    /// 在原厂 `1.2.5` 上为 `true`：禁用 `HID 0x2E` 时错误返回 `(1, 0x44)`（勘误 E-08）。
    pub has_stock_off_timer_readback_bug: bool,
}

impl DeviceCapabilities {
    pub const fn for_track(track: FirmwareTrack) -> Self {
        match track {
            FirmwareTrack::Stock125 => Self {
                track,
                max_peq_bands: 8,
                supports_uac_master_vol: false,
                supports_volatile_pre_gain: false,
                supports_explicit_flash_save: false,
                supports_hid_input_switch: false,
                supports_hid_lr_reverse: false,
                supports_hid_auto_sleep: false,
                supports_hid_master_vol: false,
                supports_hid_led_rgb: false,
                supports_hid_snapshot: false,
                supports_hid_boot_config: false,
                supports_ble_gaia_f5: true,
                supports_ble_gaia_f14: true,
                supports_ble_gaia_f16: true,
                supports_ble_gaia_f23: false,
                supports_ble_gaia_f24: true,
                supports_ble_gaia_f30: true,
                supports_ble_gaia_f31: false,
                supports_v2_ota_reboot_guard: false,
                has_stock_pre_gain_flash_wear_bug: true,
                has_stock_off_timer_readback_bug: true,
            },
            FirmwareTrack::V2Lite => Self {
                track,
                max_peq_bands: 8,
                supports_uac_master_vol: true,
                supports_volatile_pre_gain: true,
                supports_explicit_flash_save: true,
                supports_hid_input_switch: true,
                supports_hid_lr_reverse: true,
                supports_hid_auto_sleep: false,
                supports_hid_master_vol: false,
                supports_hid_led_rgb: false,
                supports_hid_snapshot: false,
                supports_hid_boot_config: false,
                supports_ble_gaia_f5: true,
                supports_ble_gaia_f14: true,
                supports_ble_gaia_f16: true,
                supports_ble_gaia_f23: true,
                supports_ble_gaia_f24: true,
                supports_ble_gaia_f30: true,
                supports_ble_gaia_f31: false,
                supports_v2_ota_reboot_guard: true,
                has_stock_pre_gain_flash_wear_bug: false,
                has_stock_off_timer_readback_bug: true,
            },
            FirmwareTrack::V2Full | FirmwareTrack::V2Debug => Self {
                track,
                max_peq_bands: 18,
                supports_uac_master_vol: true,
                supports_volatile_pre_gain: true,
                supports_explicit_flash_save: true,
                supports_hid_input_switch: true,
                supports_hid_lr_reverse: true,
                supports_hid_auto_sleep: true,
                supports_hid_master_vol: true,
                supports_hid_led_rgb: true,
                supports_hid_snapshot: true,
                supports_hid_boot_config: true,
                supports_ble_gaia_f5: true,
                supports_ble_gaia_f14: true,
                supports_ble_gaia_f16: true,
                supports_ble_gaia_f23: true,
                supports_ble_gaia_f24: true,
                supports_ble_gaia_f30: true,
                supports_ble_gaia_f31: true,
                supports_v2_ota_reboot_guard: true,
                has_stock_pre_gain_flash_wear_bug: false,
                has_stock_off_timer_readback_bug: false,
            },
        }
    }
}

/// 实时立体声硬件峰值 VU 遥测（`0x14366`/`0x1436A`/`0x14368`、`SYS+0x52` 与蓝牙状态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StereoVuTelemetry {
    pub left_peak: u16,
    pub right_peak: u16,
    pub average_peak: u16,
    pub sample_rate_hz: Option<u32>,
    pub clipping: bool,
    #[serde(default)]
    pub bt_state: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bt_codec: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bt_latency_ms: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bt_game_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bt_link_count: Option<u8>,
    /// `HID 0x26 page=1` `p[11]` 上报的硬件 PEQ 频段上限（旧固件全零时为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_peq_bands: Option<u8>,
    /// `HID 0x26 page=1` `p[12..14]` 上报的扩展能力位图（`bit0 = HID_CAP_PEQ_18BAND`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ext_cap_bits: Option<u16>,
}

/// 开机默认输入源与持久化标志位配置（`HID 0x29` / `BLE GAIA F31 op 0x08/0x09`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct BootConfig {
    /// 开机默认输入源；`None` 表示 `0xFF`（沿用关机前输入源）。
    pub boot_default_source: Option<InputSource>,
    /// `v2_cfg_ram.flags` 原始位图。
    pub v2_flags: u8,
    /// 开机提示音静音状态（`SYS+0x60` / `v2_flags bit 3`）。
    pub prompt_tone_muted: bool,
}

impl BootConfig {
    pub const fn boot_source_override_enabled(&self) -> bool {
        (self.v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0
    }

    pub const fn usb_keepalive_enabled(&self) -> bool {
        (self.v2_flags & V2_FLAG_USB_KEEPALIVE) != 0
    }
}

/// WS2812B 24-bit RGB 指示灯工作模式（`HID 0x25` / `BLE GAIA F31 op 0x05/0x06`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum LedMode {
    /// 原厂按输入源映射状态色 × 亮度（`mode = 0`，`bit2=0, bit6=0`）。
    #[default]
    Stock = 0,
    /// 自定义 24-bit RGB × 亮度（`mode = 1`，`bit2=1, bit6=0`）。
    CustomRgb = 1,
    /// `HiFi4` 音乐 VU 实时律动 × 亮度（`mode = 2`，`bit2=0, bit6=1`）。
    VuRhythm = 2,
}

impl LedMode {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// 按固件 `v2_cfg_t.flags` 确定性解码 LED 模式，遇互斥双置位 `(flags & 0x44) == 0x44` 强制拒绝。
    pub fn from_v2_flags(flags: u8) -> Result<Self, ProtocolError> {
        if (flags & V2_FLAG_LED_MODE_MASK) == V2_FLAG_LED_MODE_MASK {
            return Err(ProtocolError::InvalidParameter {
                field: "v2_flags",
                reason: format!(
                    "LED 模式标志位违反互斥不变式（CUSTOM_RGB 与 VU_RHYTHM 同时置位）：0x{flags:02X}"
                ),
            });
        }
        if (flags & V2_FLAG_LED_VU_RHYTHM) != 0 {
            Ok(Self::VuRhythm)
        } else if (flags & V2_FLAG_LED_CUSTOM_RGB) != 0 {
            Ok(Self::CustomRgb)
        } else {
            Ok(Self::Stock)
        }
    }

    /// 将当前 LED 模式写入目标 `flags`（先清除互斥掩码 `0x44` 再置位对应位）。
    pub const fn apply_to_v2_flags(self, flags: u8) -> u8 {
        let cleared = flags & !V2_FLAG_LED_MODE_MASK;
        match self {
            Self::Stock => cleared,
            Self::CustomRgb => cleared | V2_FLAG_LED_CUSTOM_RGB,
            Self::VuRhythm => cleared | V2_FLAG_LED_VU_RHYTHM,
        }
    }
}

impl TryFrom<u8> for LedMode {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Stock),
            1 => Ok(Self::CustomRgb),
            2 => Ok(Self::VuRhythm),
            _ => Err(ProtocolError::InvalidEnumValue {
                kind: "LedMode",
                value,
            }),
        }
    }
}

/// WS2812B 24-bit RGB LED 配置（`HID 0x25` / BLE GAIA F31 `op 0x05/0x06`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct LedConfig {
    /// WS2812B 工作模式（`stock` / `custom_rgb` / `vu_rhythm`）。
    #[serde(default)]
    pub mode: LedMode,
    /// 向后兼容镜像：`mode == LedMode::CustomRgb`（当外部旧 JSON 省略 `mode` 且传入 `custom_rgb_enabled: true` 时自动折算为 `LedMode::CustomRgb`）。
    #[serde(default)]
    pub custom_rgb_enabled: bool,
    /// 全局亮度缩放（`0` 为全输入源完全熄灯，`255` 为 100%）。
    pub brightness: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub persist: bool,
}

impl LedConfig {
    /// 以强类型 `LedMode` 构造内部字段完全一致的 `LedConfig`。
    pub const fn from_mode(mode: LedMode, brightness: u8, rgb: [u8; 3], persist: bool) -> Self {
        Self {
            mode,
            custom_rgb_enabled: matches!(mode, LedMode::CustomRgb),
            brightness,
            r: rgb[0],
            g: rgb[1],
            b: rgb[2],
            persist,
        }
    }

    /// 归一化有效模式：优先显式非默认 `mode`，兼容仅设 `custom_rgb_enabled: true` 的旧构造。
    pub const fn effective_mode(&self) -> LedMode {
        match self.mode {
            LedMode::VuRhythm => LedMode::VuRhythm,
            LedMode::CustomRgb => LedMode::CustomRgb,
            LedMode::Stock => {
                if self.custom_rgb_enabled {
                    LedMode::CustomRgb
                } else {
                    LedMode::Stock
                }
            }
        }
    }

    /// 返回 `mode` 与 `custom_rgb_enabled` 严格同步后的归一化副本。
    #[must_use]
    pub const fn normalized(self) -> Self {
        let mode = self.effective_mode();
        Self {
            mode,
            custom_rgb_enabled: matches!(mode, LedMode::CustomRgb),
            ..self
        }
    }
}

impl Default for LedConfig {
    fn default() -> Self {
        Self::from_mode(
            LedMode::Stock,
            LED_BRIGHTNESS_MAX,
            V2_NVRAM_DEFAULT_CUSTOM_RGB,
            true,
        )
    }
}

/// 自动休眠与定时关机倒计时配置（`HID 0x39`/`0x2A`/`0x2E`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct SleepConfig {
    pub auto_sleep_enabled: bool,
    /// 无信号待机超时秒数（`0` 表示原厂默认 `1,139` s，自定义范围为 `60..=65534`）。
    pub timeout_sec: u16,
    pub off_timer_enabled: bool,
    pub off_timer_minutes: u8,
}

/// 统一的 MM3A 设备状态原子快照（来自 `HID 0x26`、BLE F31 `op 0x07` 或原厂组合读取）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct DeviceSnapshot {
    pub track: FirmwareTrack,
    pub firmware_version: String,
    pub source: InputSource,
    pub internal_mode: u8,
    pub master_volume: u8,
    pub muted: bool,
    pub eq_preset: EqPreset,
    pub pre_gain_db: f32,
    pub lr_reverse: bool,
    pub led: LedConfig,
    /// `HID 0x26 page=0` 上报的固件实时灯态 `SYS+0x5B`（`0..=6`）。
    #[serde(default)]
    pub led_state: Option<u8>,
    pub sleep: SleepConfig,
    pub sample_rate_hz: Option<u32>,
    pub ldac_hires: bool,
    pub prompt_tone_muted: bool,
    pub boot_default_source: Option<InputSource>,
    pub usb_keepalive_enabled: bool,
    pub awake: bool,
    pub active_boot_slot: Option<u8>,
    /// 固件在原子快照中显式上报的硬件 PEQ 频段上限（如 BLE `F31 op 0x07` `bit4` 或 USB `HID 0x26 page=1`）。
    #[serde(default)]
    pub max_peq_bands: Option<u8>,
    pub vu: Option<StereoVuTelemetry>,
}

/// 面向工程诊断控制台的底层调试命令。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DebugCommand {
    /// 发送原始 `HID 0x4B` 帧（`op`、`cmd`、`payload`）；硬拒绝 `0x3A` 与 `0x05` 旁路。
    RawHid { op: u8, cmd: u8, payload: Vec<u8> },
    /// 发送原始 BLE GAIA PDU（入站 BLE RX 强制限制 `<= 20 B`）。
    RawGaia { pdu: Vec<u8> },
    /// 查询固件版本（`HID 0x0C` 或 GAIA `00 1D 00 05`）。
    ReadFirmwareVersion,
    /// 查询 `HID 0x26` 原子快照（`page = 0` 核心状态，`page = 1` VU 遥测）。
    ReadSnapshot { page: u8 },
    /// 查询 `HID 0x2E` 定时关机原始状态（用于验证勘误 E-08）。
    ReadOffTimer,
    /// 原厂 `HID 0x05`：清空蓝牙配对表并立即关机（`MODE = 12`）。
    /// 勘误 E-11：此命令不是 EQ 重置。
    ClearBtPairAndPowerOff { confirmed: bool },
}

/// 将 MM3A `SYS+0x52`（`*(u8*)0x4E53E`）采样率编码字节映射为 Hz。
pub const fn sample_rate_from_sys52(code: u8) -> Option<u32> {
    match code {
        SYS52_RATE_48K => Some(48_000),
        SYS52_RATE_44K1 => Some(44_100),
        SYS52_RATE_96K => Some(96_000),
        SYS52_RATE_88K2 => Some(88_200),
        _ => None,
    }
}
