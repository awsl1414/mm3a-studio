//! 传输层、核心层、CLI 与界面共享的核心音频、音量与诊断枚举及数据结构。
//!
//! 能力矩阵、持久化策略与原子快照已分别拆至 [`crate::capabilities`]、[`crate::policy`] 与 [`crate::snapshot`]，
//! 并在此模块保留完整重导出以维持所有既有路径零破坏。

use serde::{Deserialize, Serialize};

pub use crate::capabilities::{DeviceCapabilities, FirmwareBuildInfo, FirmwareTrack};
use crate::constants::{
    HID_DEBUG_AGENT_RING_LOG_LEN, HID_MASTER_VOL_MUTE_TOGGLE, HID_MASTER_VOL_MUTE_UNCHANGED,
    INTERNAL_MODE_AUX, INTERNAL_MODE_BT, INTERNAL_MODE_COAX, INTERNAL_MODE_OPTICAL,
    INTERNAL_MODE_USB, INTERNAL_MODE_USB_WAIT_ENUM, MASTER_VOL_DELTA_MAX, MASTER_VOL_MAX_FINE,
    V2_DBG_EVT_ARM, V2_DBG_EVT_DISARM, V2_DBG_EVT_EP0_GET_CUR, V2_DBG_EVT_EP0_GET_RANGE,
    V2_DBG_EVT_EP0_OTHER, V2_DBG_EVT_EP0_SET_MUTE, V2_DBG_EVT_EP0_SET_VOL, V2_DBG_EVT_I2C_BLOCK,
    V2_DBG_EVT_I2C_NACK, V2_DBG_EVT_I2C_READ, V2_DBG_EVT_I2C_WRITE, V2_DBG_EVT_PEEK,
};
use crate::error::ProtocolError;
pub use crate::policy::{
    PersistenceMode, SwitchFeature, SwitchPersistencePolicy, switch_persistence_policy,
    switch_persistence_policy_for_track,
};
pub use crate::snapshot::{
    BootConfig, DeviceSnapshot, LedConfig, LedMode, SleepConfig, StereoVuTelemetry,
    sample_rate_from_sys52,
};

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
    /// 设定绝对硬件主音量档位（线协议允许 `0..=100`，运行时受设备真实 `max_vol` 约束）、静音动作与持久性模式。
    Absolute {
        level: u8,
        mute: MuteAction,
        persistence: PersistenceMode,
    },
    /// 相对步进硬件主音量（线协议允许 `delta ∈ -100..=100`，运行时受 `-max_vol..=+max_vol` 约束，零 Flash 磨损）。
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

    /// 线协议边界校验（`level <= 100`、`delta ∈ -100..=100`，防止与 `0xFE`/`0xFF` 哨兵冲突）。
    ///
    /// 控制器在面向具体已连接设备下发前必须调用 [`Self::validate_for_max`] 按真实 `max_vol`（`16` 或 `100`）复检。
    pub fn validate(self) -> Result<(), ProtocolError> {
        self.validate_for_max(MASTER_VOL_MAX_FINE)
    }

    /// 按目标设备实测主音量上限 `max_vol`（`1..=100`，通常为 `16` 或 `100`）执行严格边界校验。
    pub fn validate_for_max(self, max_vol: u8) -> Result<(), ProtocolError> {
        if !(1..=MASTER_VOL_MAX_FINE).contains(&max_vol) {
            return Err(ProtocolError::InvalidParameter {
                field: "master_vol_max",
                reason: format!("期望范围 1..={MASTER_VOL_MAX_FINE}，实际为 {max_vol}"),
            });
        }
        match self {
            Self::Absolute { level, .. } => {
                if level > max_vol {
                    return Err(ProtocolError::InvalidParameter {
                        field: "volume",
                        reason: format!("期望范围 0..={max_vol}，实际为 {level}"),
                    });
                }
                Ok(())
            }
            Self::RelativeStep { delta, .. } => {
                let max_delta = i8::try_from(max_vol).unwrap_or(MASTER_VOL_DELTA_MAX);
                let min_delta = -max_delta;
                if !(min_delta..=max_delta).contains(&delta) {
                    return Err(ProtocolError::InvalidParameter {
                        field: "delta",
                        reason: format!(
                            "期望相对步进范围 {min_delta}..={max_delta}，实际为 {delta}"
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

/// 原厂 `1.2.5` 与旧 `v2-lite` 共享槽位（段 `0..7`）禁用态的安全直通中心频率（Hz）。
///
/// 勘误 E-20：`stock_peq_calc_biquad` 遇到 `FilterType::Off (0xFF)` 会执行 `0.0 / 0.0 = NaN`
/// 并输出饱和字 `[0x7FFFFFFF; 5]`，0.1 ms 内打满直流轨触发爆音。
pub const STOCK_SAFE_BYPASS_FREQ_HZ: u16 = 1_000;
/// 原厂 `1.2.5` 与旧 `v2-lite` 共享槽位（段 `0..7`）禁用态的安全直通 Q 值。
pub const STOCK_SAFE_BYPASS_Q: f32 = 0.75;

/// 将共享槽位（段 `0..7`）中的 `FilterType::Off` 转换为三轨稳定且精确 `0.0 dB` 的单位直通频段。
///
/// 仅允许扩展槽位（`index >= 8`，官方 `1.2.5` 永不读取 `Page 8 0x840`）保留 `FilterType::Off`。
pub const fn sanitize_band_for_stock_shared_slot(band: &PeqBand) -> PeqBand {
    if (band.index as usize) < crate::constants::PEQ_BAND_COUNT
        && matches!(band.filter_type, FilterType::Off)
    {
        PeqBand {
            index: band.index,
            freq_hz: STOCK_SAFE_BYPASS_FREQ_HZ,
            q: STOCK_SAFE_BYPASS_Q,
            gain_db: 0.0,
            filter_type: FilterType::Peaking,
        }
    } else {
        *band
    }
}

/// 为 `HID 0x09` 与 `GAIA F5` 线协议编码规范化单个频段：
/// 共享槽位（`0..7`）的 `Off` 按勘误 E-20 转为单位直通 `Peaking`，
/// 扩展槽位（`8..17`）的 `Off` 统一规范化为 `PeqBand::off(index)`，避免任意 `q`/`gain_db` 编码饱和。
pub(crate) const fn canonicalize_band_for_wire(band: &PeqBand) -> PeqBand {
    let safe = sanitize_band_for_stock_shared_slot(band);
    if matches!(safe.filter_type, FilterType::Off) {
        PeqBand::off(safe.index)
    } else {
        safe
    }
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
