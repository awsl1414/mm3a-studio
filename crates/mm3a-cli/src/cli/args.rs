//! `clap` 命令行参数、子命令树与值解析器定义。

use std::path::PathBuf;

use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use mm3a_core::RamSnapshotRegion;
use mm3a_protocol::constants::{
    AUTOEQ_DEFAULT_MAX_BOOST_DB, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, LED_BRIGHTNESS_MAX,
    MASTER_VOL_MAX_FINE,
};
use mm3a_protocol::{
    InputSource, LedMode, PersistenceMode, SwitchFeature, TargetCurveProfile,
    switch_persistence_policy,
};

use crate::backend::{
    BackendMode, EqPresetArg, MockTrackArg, MuteArg, PreGainPurposeArg, SourceArg, ToggleArg,
};
use crate::community_cmd::RegionArg;
use crate::error::CliError;

/// `fot build-synthetic-test` 默认 `XCOD` 明文填充字节。
pub const DEFAULT_SYNTHETIC_XCOD_FILL: u8 = 0xA5;

/// 复用的双模式开关持久性命令行参数（`--persist` 与 `--temporary` 互斥，未指定时按全局策略表取默认值）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Args)]
pub struct PersistenceFlags {
    /// 写入并同步落盘至设备 NVRAM（断电重启保留）
    #[arg(long, conflicts_with = "temporary")]
    pub persist: bool,
    /// 仅写入设备 RAM（零 Flash 磨损，断电重启恢复）
    #[arg(long, conflicts_with = "persist")]
    pub temporary: bool,
}

impl PersistenceFlags {
    pub const fn requested(self) -> Option<PersistenceMode> {
        if self.persist {
            Some(PersistenceMode::Persistent)
        } else if self.temporary {
            Some(PersistenceMode::Temporary)
        } else {
            None
        }
    }

    pub fn resolve(self, feature: SwitchFeature) -> Result<PersistenceMode, CliError> {
        switch_persistence_policy(feature)
            .resolve(self.requested())
            .map_err(CliError::from)
    }
}

/// `device led --mode` 允许的 WS2812B 指示灯模式选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LedModeArg {
    #[value(name = "stock")]
    Stock,
    #[value(name = "custom-rgb", alias = "custom_rgb")]
    CustomRgb,
    #[value(name = "vu-rhythm", alias = "vu_rhythm")]
    VuRhythm,
}

impl LedModeArg {
    pub const fn to_led_mode(self) -> LedMode {
        match self {
            Self::Stock => LedMode::Stock,
            Self::CustomRgb => LedMode::CustomRgb,
            Self::VuRhythm => LedMode::VuRhythm,
        }
    }
}

/// `device debug ram-snapshot --regions` 允许的只读白名单 RAM 区域选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RamRegionArg {
    #[value(name = "v2_cfg_ram", alias = "v2-cfg-ram")]
    V2CfgRam,
    #[value(name = "sys_state", alias = "sys-state")]
    SysState,
    #[value(name = "vu_meters", alias = "vu-meters")]
    VuMeters,
    #[value(name = "bt_telemetry", alias = "bt-telemetry")]
    BtTelemetry,
    #[value(name = "ring_log", alias = "ring-log")]
    RingLog,
}

impl From<RamRegionArg> for RamSnapshotRegion {
    fn from(value: RamRegionArg) -> Self {
        match value {
            RamRegionArg::V2CfgRam => Self::V2CfgRam,
            RamRegionArg::SysState => Self::SysState,
            RamRegionArg::VuMeters => Self::VuMeters,
            RamRegionArg::BtTelemetry => Self::BtTelemetry,
            RamRegionArg::RingLog => Self::RingLog,
        }
    }
}

/// `device debug` 受控免拆机诊断子命令（要求 `v2-debug` 轨道并遵守分频/白名单护栏）。
#[derive(Debug, Subcommand)]
pub enum DeviceDebugCommands {
    /// 查询 `HID 0x3E sub 0` 调试代理武装状态
    Status,
    /// 显式武装或解除 `HID 0x3E sub 0` 调试代理
    Arm {
        #[arg(value_enum)]
        state: ToggleArg,
    },
    /// 读取 `HID 0x3E sub 1` 5 字节诊断环形日志
    RingLog,
    /// 通过 `HID 0x3E sub 2` 读取只读白名单 RAM 窗口（1..=16 B）
    RamPeek {
        /// BT8961B RAM 基址（支持 `0x` 十六进制或十进制）
        #[arg(long, value_parser = parse_hex_or_dec_u32)]
        addr: u32,
        /// 读取长度（1..=16 字节）
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=16))]
        len: u8,
    },
    /// 读取全部或指定只读白名单 RAM 诊断快照（附硬件 `rawHex`）
    RamSnapshot {
        /// 逗号分隔或重复传入的区域列表（省略时读取全部 5 个区域）
        #[arg(long, value_enum, value_delimiter = ',')]
        regions: Vec<RamRegionArg>,
    },
    /// 受控 `ACM8625S` I2C 只读查询（仅限 `0x58` / `0x5C`）
    AcmRead {
        /// 芯片 8 位写地址（`0x58` 主右箱或 `0x5C` 副左箱）
        #[arg(long, value_parser = parse_hex_or_dec_u8)]
        chip: u8,
        #[arg(long, value_parser = parse_hex_or_dec_u8)]
        page: u8,
        #[arg(long, value_parser = parse_hex_or_dec_u8)]
        reg: u8,
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=16))]
        len: u8,
    },
    /// 受控 `ACM8625S` I2C 写入（强制通过分频/相位/DRC 安全护栏并显式确认）
    AcmWrite {
        /// 芯片 8 位写地址（`0x58` 主右箱或 `0x5C` 副左箱）
        #[arg(long, value_parser = parse_hex_or_dec_u8)]
        chip: u8,
        #[arg(long, value_parser = parse_hex_or_dec_u8)]
        page: u8,
        #[arg(long, value_parser = parse_hex_or_dec_u8)]
        reg: u8,
        /// 写入字节的十六进制串（1..=16 字节）
        #[arg(long)]
        data: String,
        /// 显式确认接受 2.5 kHz 分频相位与 DRC 保护护栏
        #[arg(long)]
        acknowledge_crossover_guard: bool,
    },
}

/// `device boot-config --default-input` 选项（含 `none` 表示沿用关机前输入源）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DefaultInputArg {
    #[value(alias = "bt")]
    Bluetooth,
    Usb,
    Aux,
    Optical,
    Coax,
    None,
}

impl DefaultInputArg {
    pub const fn to_source(self) -> Option<InputSource> {
        match self {
            Self::Bluetooth => Some(InputSource::Bluetooth),
            Self::Usb => Some(InputSource::Usb),
            Self::Aux => Some(InputSource::Aux),
            Self::Optical => Some(InputSource::Optical),
            Self::Coax => Some(InputSource::Coax),
            Self::None => None,
        }
    }
}

/// `peq autoeq --target` 官方目标曲线档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TargetProfileArg {
    Hifi,
    Monitor,
    Movie,
    Vocal,
}

impl From<TargetProfileArg> for TargetCurveProfile {
    fn from(value: TargetProfileArg) -> Self {
        match value {
            TargetProfileArg::Hifi => Self::Hifi,
            TargetProfileArg::Monitor => Self::Monitor,
            TargetProfileArg::Movie => Self::Movie,
            TargetProfileArg::Vocal => Self::Vocal,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "mm3a-cli",
    version,
    about = "MOONDROP MM3A 固件容器检查、协议工具、Schema 导出、社区与设备控制命令行工具"
)]
pub struct Cli {
    /// 全局开关：输出严格符合 `api/cli-json/envelope.schema.json` 的 JSON 信封至 stdout
    #[arg(long, global = true)]
    pub json: bool,

    /// 后端模式：`auto`（优先探测运行中的 `mm3a-daemon`，否则回退直连）、`direct`、`daemon` 或 `mock`
    #[arg(long, value_enum, default_value_t = BackendMode::Auto, global = true)]
    pub backend: BackendMode,

    /// 本地单拥有者守护进程 IPC 端点（Unix Domain Socket / Windows Named Pipe）
    #[arg(long, global = true)]
    pub daemon_endpoint: Option<PathBuf>,

    /// `mock` 后端模拟的固件能力轨道（传入该参数且 `--backend` 为 `auto` 时自动启用 `mock` 后端）
    #[arg(long, value_enum, global = true)]
    pub mock_track: Option<MockTrackArg>,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Bluetrum .fot 固件容器检查、离线补丁构建、台账校验与合成夹具生成
    #[command(
        long_about = "Bluetrum .fot 固件容器检查、离线补丁构建、台账校验与合成夹具生成。\n\n风险提示：自定义 v2 固件为社区开源非官方修改版，与水月雨（MOONDROP）官方无关；不刷机亦可直接使用原厂 1.2.5。固件刷写存在固有硬件风险（断电、蓝牙中断、中途关闭应用或个体差异可能导致无法开机并可能影响官方保修），请保持稳定交流供电并先拔除 USB-C 数据线，风险由使用者自行承担。设备可开机且蓝牙可达时可刷回官方原厂 1.2.5。"
    )]
    Fot {
        #[command(subcommand)]
        action: FotCommands,
    },
    /// 导出核心设备与 MOONDROP Hub 社区 DTO 的 API-First JSON Schema
    Schema {
        #[command(subcommand)]
        action: SchemaCommands,
    },
    /// MM3A USB HID、BLE GAIA 与 `v2_cfg_t` NVRAM 协议工具
    Protocol {
        #[command(subcommand)]
        action: ProtocolCommands,
    },
    /// 设备探测、原子快照、实时遥测与安全控制指令（经 `DeviceBackend` 抽象）
    Device {
        #[command(subcommand)]
        action: DeviceCommands,
    },
    /// 参数均衡器预设、`PRE_GAIN` 安全余量、AutoEQ 与 Equalizer APO/REW 导入导出
    Peq {
        #[command(subcommand)]
        action: PeqCommands,
    },
    /// 水月雨官方社区（`mitsukiai`）账号与 PEQ 配置互动
    #[command(
        long_about = "水月雨官方社区（mitsukiai）账号登录、状态查询与 PEQ 配置互动。\n\n注意：mm3a-cli 仅读写用户隔离配置目录中的本地凭据文件，不与桌面端 Studio 的系统 Keyring 共享会话。"
    )]
    Community {
        #[command(subcommand)]
        action: CommunityCommands,
    },
    /// 本地单拥有者守护进程（`mm3a-daemon`）连通性与状态诊断
    Daemon {
        #[command(subcommand)]
        action: DaemonCommands,
    },
}

#[derive(Debug, Subcommand)]
pub enum FotCommands {
    /// 检查并校验 .fot 文件中的全部 CRC、LFSR 扇区与 ROM Product ID
    Inspect {
        /// .fot 固件镜像路径
        path: PathBuf,
    },
    /// 离线应用声明式补丁包并经 6 重安全门禁与可选 XRES 静音包生成新 `.fot`
    #[command(
        long_about = "离线应用声明式补丁包并经 6 重安全门禁与可选 XRES 静音包生成新 `.fot`。\n\n风险与免责提示：自定义 v2（v2-lite / v2-full / v2-debug）为社区开源非官方固件，与水月雨（MOONDROP）官方无关；Studio 在原厂 1.2.5 下免刷机即可使用。刷写固件涉及覆写设备存储，途中突然断电、蓝牙断开、关闭或切后台应用以及硬件个体差异均可能导致无法正常启动，并可能影响官方厂商保修，请自行评估并承担风险。刷写前请保持稳定交流供电、先拔除 USB-C 数据线并维持近距离蓝牙连接；设备可正常开机且蓝牙可达时可刷回官方原厂 1.2.5。"
    )]
    Build {
        /// 官方基线 `MM3A-1.2.5.fot` 路径
        #[arg(long)]
        baseline: PathBuf,
        /// 补丁规格 JSON（`PatchBundleSpec`）路径
        #[arg(long)]
        bundle: PathBuf,
        /// 输出 `.fot` 路径
        #[arg(long)]
        output: PathBuf,
        /// 启用可选 `XRES` 静音提示音包（仅原地重定向 7 项提示音，HiFi4 零位移）
        #[arg(long)]
        xres_silent_pack: bool,
    },
    /// 校验内嵌的 `firmware/baselines/manifest.json` 唯一真相源
    VerifyManifest,
    /// 生成不含任何官方专有字节的合成测试用 `.fot` 容器（供跨语言互验与 CI 使用）
    BuildSyntheticTest {
        /// 输出 `.fot` 文件路径
        out_path: PathBuf,
        /// `XCOD` 明文填充字节（默认 `0xA5`）
        #[arg(long, default_value_t = DEFAULT_SYNTHETIC_XCOD_FILL, value_parser = parse_hex_or_dec_u8)]
        xcod_fill: u8,
    },
}

#[derive(Debug, Subcommand)]
pub enum SchemaCommands {
    /// 导出 `DeviceSnapshot`、`DeviceCapabilities`、`FotInspection` 与社区 DTO 的 JSON Schema
    Export {
        /// 目标输出目录（不存在时自动创建）
        out_dir: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum ProtocolCommands {
    /// 打印已验证的 MM3A 协议常量与硬件基准参数
    Info,
    /// 将参数编码为 16 字节 `v2_cfg_t` NVRAM 记录（含 CRC-8/SMBUS `poly 0x07`）
    NvramEncode {
        #[arg(long, default_value_t = 0, value_parser = parse_hex_or_dec_u8)]
        flags: u8,
        #[arg(long, default_value_t = 0)]
        sleep_timeout_sec: u16,
        #[arg(long, default_value_t = LED_BRIGHTNESS_MAX)]
        led_brightness: u8,
        /// 自定义 RGB，格式 `R,G,B`
        #[arg(long, default_value = "10,10,10")]
        rgb: String,
        /// 开机默认输入源（省略则为 `0xFF` 沿用上次）
        #[arg(long, value_enum)]
        boot_source: Option<SourceArg>,
    },
    /// 解码并校验 16 字节（32 位十六进制字符）`v2_cfg_t` NVRAM 记录
    NvramDecode {
        /// 16 字节十六进制字符串（可带 `0x` 前缀或空白分隔）
        hex: String,
    },
    /// 将参数编码为 16 字节 `v2_cfg_ext` 扩展 NVRAM 记录（Page 0 `0xD0..0xDF`，含 CRC-8/SMBUS `poly 0x07`）
    NvramExtEncode {
        /// 扩展标志位（`bit0=multipoint_labs_en`, `bit1=bt_game_mode_en`，仅允许 `0x00..=0x03`）
        #[arg(long, default_value_t = 0, value_parser = parse_hex_or_dec_u8)]
        ext_flags: u8,
        /// 左箱衰减步数（`0..=480`，每步 `0.05 dB`）
        #[arg(long, default_value_t = 0)]
        left_trim_steps: u16,
        /// 右箱衰减步数（`0..=480`，每步 `0.05 dB`）
        #[arg(long, default_value_t = 0)]
        right_trim_steps: u16,
    },
    /// 解码并校验 16 字节（32 位十六进制字符）`v2_cfg_ext` 扩展 NVRAM 记录
    NvramExtDecode {
        /// 16 字节十六进制字符串（可带 `0x` 前缀或空白分隔）
        hex: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum DeviceCommands {
    /// 探测设备固件轨道与能力位图
    Probe,
    /// 读取设备状态综合视图（能力位图 + 原子快照）
    Status,
    /// 读取设备原子状态快照
    Snapshot,
    /// 读取实时立体声 VU 遥测（`v2.1` 含蓝牙编解码/延迟/游戏模式）
    Vu,
    /// 切换音频输入源（`bluetooth`/`bt`/`usb`/`aux`/`optical`/`coax`）
    Input {
        #[arg(value_enum)]
        source: SourceArg,
    },
    /// 切换音频输入源（兼容历史别名）
    SetSource {
        #[arg(value_enum)]
        source: SourceArg,
    },
    /// 调节硬件主音量（支持位置参数或 `--set <0..100>` / `--delta <-100..100>` / `--mute on|off|toggle` + `--persist|--temporary`，旧版 16 档固件按实测上限拦截）
    Volume {
        /// 兼容位置参数：直接设定绝对主音量档位（`0..=100`，旧版固件 `0..=16`）
        #[arg(value_parser = clap::value_parser!(u8).range(0..=i64::from(MASTER_VOL_MAX_FINE)))]
        volume: Option<u8>,
        /// 设定绝对主音量档位（`0..=100`，旧版固件 `0..=16`）
        #[arg(long, conflicts_with_all = ["volume", "delta"], value_parser = clap::value_parser!(u8).range(0..=i64::from(MASTER_VOL_MAX_FINE)))]
        set: Option<u8>,
        /// 相对步进主音量（`-100..=100`，旧版固件 `-16..=16`，零 Flash 磨损）
        #[arg(long, allow_hyphen_values = true, conflicts_with_all = ["volume", "set", "mute", "persist"])]
        delta: Option<i8>,
        /// 步进调大音量时保持静音（默认调大自动取消静音）
        #[arg(long)]
        keep_muted_on_up: bool,
        /// 静音动作（`on` / `off` / `toggle`）
        #[arg(long, value_enum)]
        mute: Option<MuteArg>,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 切换静音状态（支持 `on` / `off` / `toggle`；原厂 `1.2.5` 受 Flash 保护拦截）
    Mute {
        #[arg(value_enum)]
        state: MuteArg,
    },
    /// 调节 `v2-full` 易失硬件主音量（`0..=100` / 旧版 `0..=16`，兼容历史别名）
    SetVolume {
        volume: u8,
        #[arg(long)]
        mute: Option<bool>,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 切换硬件安全左右声道互换
    LrReverse {
        #[arg(value_enum)]
        state: ToggleArg,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 切换硬件安全左右声道互换（兼容历史别名）
    SetLr {
        #[arg(value_enum)]
        state: ToggleArg,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 设置 `v2.1` 0.05 dB 左右声道衰减平衡（严格 `[-24.0, 0.0] dB`）
    LrBalance {
        #[arg(long, allow_hyphen_values = true)]
        left_db: f32,
        #[arg(long, allow_hyphen_values = true)]
        right_db: f32,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 开关 `v2.1` 一键单声道 `-3 dB` 下混
    MonoDownmix {
        #[arg(value_enum)]
        state: ToggleArg,
    },
    /// 写入 `HID 0x23 PRE_GAIN`（原厂 `1.2.5` 上严格拦截音量用途写入）
    SetPreGain {
        /// 增益 dB 值（严格钳位至 `[-128.0, 0.0]` dB，严禁正值）
        #[arg(long, allow_hyphen_values = true)]
        db: f32,
        /// 写入意图：`volume`（原厂阻断）或 `peq-headroom`
        #[arg(long, value_enum, default_value_t = PreGainPurposeArg::Volume)]
        purpose: PreGainPurposeArg,
    },
    /// 配置动态自动休眠与超时时长
    Sleep {
        #[arg(long, action = ArgAction::Set)]
        enabled: bool,
        #[arg(long)]
        timeout_sec: u16,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 开关 `v2-full` 动态自动休眠（兼容历史别名）
    SetAutoSleep {
        #[arg(value_enum)]
        state: ToggleArg,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 配置 WS2812B 调光、自定义 24-bit RGB 与音乐 VU 律动模式（`mode = stock | custom-rgb | vu-rhythm`）
    Led {
        /// 灯效模式：`stock`（原厂状态色）/ `custom-rgb`（自定义 24-bit RGB）/ `vu-rhythm`（音乐 VU 律动）
        #[arg(long, value_enum, conflicts_with = "custom_rgb")]
        mode: Option<LedModeArg>,
        /// 兼容旧参数：`true` 等价于 `--mode custom-rgb`，`false` 等价于 `--mode stock`
        #[arg(long, action = ArgAction::Set)]
        custom_rgb: Option<bool>,
        #[arg(long)]
        brightness: u8,
        /// 自定义/律动 RGB，格式 `R,G,B`
        #[arg(long, default_value = "10,10,10")]
        rgb: String,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 配置开机默认输入源与提示音静音标志
    BootConfig {
        /// 开机默认输入源（`bluetooth`/`usb`/`aux`/`optical`/`coax`/`none`）
        #[arg(long, value_enum)]
        default_input: Option<DefaultInputArg>,
        #[arg(long, action = ArgAction::Set)]
        prompt_tone_muted: Option<bool>,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 开关 Sony LDAC 96 kHz（受一拖二 Labs 互斥保护）
    Ldac {
        #[arg(value_enum)]
        state: ToggleArg,
    },
    /// 开关 `v2.1` 蓝牙低延迟游戏模式
    BtGameMode {
        #[arg(value_enum)]
        state: ToggleArg,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 触发远程进入蓝牙配对模式
    BtPair,
    /// 不关机清除蓝牙配对表 PDL（非 `HID 0x05`）
    BtClearPdl,
    /// 开关 `v2.1` 蓝牙一拖二 Labs 实验模式（强制校验 Sony LDAC 互斥）
    MultipointLabs {
        #[arg(value_enum)]
        state: ToggleArg,
        /// 显式确认已知晓实验模式内存限制与风险
        #[arg(long)]
        acknowledge_labs_risk: bool,
        /// 保持 LDAC 开启（启用一拖二时将被互斥护栏拒绝）
        #[arg(long)]
        keep_ldac: bool,
        #[command(flatten)]
        persistence: PersistenceFlags,
    },
    /// 立即关机
    PowerOff,
    /// 原厂 `HID 0x05`：清空蓝牙配对表并立即关机（勘误 E-11，必须显式确认）
    ClearBtPair {
        /// 显式确认清空全部蓝牙配对记录并立即关机
        #[arg(long)]
        confirm_clear_and_power_off: bool,
    },
    /// `v2-debug` 只读与受控硬件诊断代理子命令
    Debug {
        #[command(subcommand)]
        action: DeviceDebugCommands,
    },
}

#[derive(Debug, Subcommand)]
pub enum PeqCommands {
    /// 从硬件回读当前全部 PEQ 频段参数（8 或 18 段）与 `PRE_GAIN`
    Get,
    /// 切换 DSP 均衡器预设槽位
    Preset {
        #[arg(value_enum)]
        preset: EqPresetArg,
    },
    /// 写入安全 `PRE_GAIN` 余量（严格 `<= 0.0 dB`，勘误 E-07）
    PreGain {
        #[arg(allow_hyphen_values = true)]
        db: f32,
    },
    /// 从 JSON 文件下发 `1..=18` 段 PEQ 参数（支持 `[PeqBand, ...]` 或 `{"bands": [...]}`）
    Apply {
        /// PEQ 频段 JSON 文件路径
        #[arg(long)]
        input: PathBuf,
        /// 采样率（Hz，用于计算 RBJ 防削波余量）
        #[arg(long, default_value_t = AUTOEQ_DEFAULT_SAMPLE_RATE_HZ)]
        sample_rate_hz: f64,
        /// 仅写入 RAM 试听，不刷入 NVRAM
        #[arg(long)]
        temporary: bool,
    },
    /// 基于实测频响文本求解 `1..=18` 段安全 AutoEQ（保证 `PRE_GAIN <= 0.0 dB`）
    Autoeq {
        /// 实测频响文本文件（支持 TSV/CSV/空白分隔 `freq_hz spl_db`）
        #[arg(long)]
        input: PathBuf,
        /// 目标参考曲线档位
        #[arg(long, value_enum)]
        target: TargetProfileArg,
        /// 目标求解频段数（`1..=18`，未传时按设备能力或默认 8 段）
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=18))]
        bands: Option<u8>,
        /// 单段最大正向增益上限（dB）
        #[arg(long, default_value_t = AUTOEQ_DEFAULT_MAX_BOOST_DB, allow_hyphen_values = true)]
        max_boost_db: f32,
        /// 采样率（Hz）
        #[arg(long, default_value_t = AUTOEQ_DEFAULT_SAMPLE_RATE_HZ)]
        sample_rate_hz: f64,
        /// 求解后立即安全下发至设备
        #[arg(long)]
        apply: bool,
    },
    /// 导入 Equalizer APO / REW 文本并安全钳位正值 `Preamp`（`<= 0.0 dB`）
    ImportApo {
        /// Equalizer APO / REW 文本文件路径
        #[arg(long)]
        input: PathBuf,
        /// 可选最大频段上限（`1..=18`，未传时自动探测当前设备能力，离线无设备时默认 8 段）
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=18))]
        max_bands: Option<u8>,
        /// 导入校验后立即安全下发至设备
        #[arg(long)]
        apply: bool,
    },
    /// 导出 Equalizer APO / REW 兼容文本
    ExportApo {
        /// 可选输出文件路径（未指定时仅在输出内容中返回文本）
        #[arg(long)]
        output: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum CommunityCommands {
    /// 查看指定区域的社区登录状态（脱敏账号提示，不回显 Token）
    Status {
        #[arg(long, value_enum, default_value_t = RegionArg::Cn)]
        region: RegionArg,
    },
    /// 从环境变量读取密码并登录水月雨社区（严禁回显密码或 Token）
    Login {
        #[arg(long, value_enum)]
        region: RegionArg,
        #[arg(long)]
        account: String,
        /// 保存密码的环境变量名（默认 `MM3A_COMMUNITY_PASSWORD`）
        #[arg(long)]
        password_env: Option<String>,
    },
    /// 退出社区登录并删除本地隔离凭据
    Logout {
        #[arg(long, value_enum, default_value_t = RegionArg::Cn)]
        region: RegionArg,
    },
    /// 浏览或搜索社区 PEQ 配置
    List {
        #[arg(long, value_enum, default_value_t = RegionArg::Cn)]
        region: RegionArg,
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        page: Option<u32>,
        #[arg(long)]
        page_size: Option<u32>,
    },
    /// 为社区 PEQ 配置点赞
    Like {
        id: String,
        #[arg(long, value_enum, default_value_t = RegionArg::Cn)]
        region: RegionArg,
    },
}

#[derive(Debug, Subcommand)]
pub enum DaemonCommands {
    /// 探测本地 `mm3a-daemon` 存活与当前状态版本号
    Ping,
    /// 读取本地 `mm3a-daemon` 健康状态
    Health,
    /// 读取本地 `mm3a-daemon` 运行时摘要
    Status,
}

pub fn parse_hex_or_dec_u8(raw: &str) -> Result<u8, String> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u8::from_str_radix(hex, 16).map_err(|err| format!("无效的十六进制字节 `{raw}`：{err}"))
    } else {
        trimmed
            .parse::<u8>()
            .map_err(|err| format!("无效的字节数值 `{raw}`：{err}"))
    }
}

pub fn parse_hex_or_dec_u32(raw: &str) -> Result<u32, String> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16).map_err(|err| format!("无效的十六进制地址 `{raw}`：{err}"))
    } else {
        trimmed
            .parse::<u32>()
            .map_err(|err| format!("无效的无符号整数 `{raw}`：{err}"))
    }
}
