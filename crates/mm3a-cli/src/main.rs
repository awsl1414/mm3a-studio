//! MOONDROP MM3A 命令行工具（对齐 `api/cli-json/` 与 `api/daemon-rpc/` 契约）。

mod backend;
mod community_cmd;
mod envelope;
mod error;
mod synthetic_fot;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{ArgAction, Parser, Subcommand, ValueEnum};
use mm3a_core::{ClearBtPairConfirmation, OtaConfig, OtaReport};
use mm3a_fot::patcher::{PatchBundleSpec, apply_patch_bundle};
use mm3a_fot::{FotInspection, baseline_manifest, inspect_fot};
use mm3a_protocol::constants::{
    AUTOEQ_DEFAULT_MAX_BOOST_DB, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, LED_BRIGHTNESS_MAX, MASTER_VOL_MAX,
    PEQ_BAND_COUNT, V2_NVRAM_SCHEMA_VER,
};
use mm3a_protocol::{
    ApoPeqDocument, AutoEqOptions, DeviceCapabilities, DeviceSnapshot, FilterType, FrPoint,
    InputSource, LedConfig, PeqBand, ProtocolInfo, TargetCurveProfile,
    V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_PROMPT_TONE_MUTED, V2_NVRAM_CRC_OFFSET, V2NvramConfig,
    crc8_smbus, format_apo_text, parse_apo_text, solve_autoeq,
};
use schemars::schema_for;
use serde::Serialize;
use serde_json::{Value, json};

use crate::backend::{
    BackendMode, DaemonRpcBackend, EqPresetArg, MockTrackArg, PreGainPurposeArg, SourceArg,
    ToggleArg, create_backend, resolve_daemon_endpoint,
};
use crate::community_cmd::RegionArg;
use crate::envelope::{print_json_err, print_json_ok};
use crate::error::{CliError, CliErrorCode};

/// `fot build-synthetic-test` 默认 `XCOD` 明文填充字节。
const DEFAULT_SYNTHETIC_XCOD_FILL: u8 = 0xA5;

/// `device boot-config --default-input` 选项（含 `none` 表示沿用关机前输入源）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum DefaultInputArg {
    #[value(alias = "bt")]
    Bluetooth,
    Usb,
    Aux,
    Optical,
    Coax,
    None,
}

impl DefaultInputArg {
    const fn to_source(self) -> Option<InputSource> {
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
enum TargetProfileArg {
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
struct Cli {
    /// 全局开关：输出严格符合 `api/cli-json/envelope.schema.json` 的 JSON 信封至 stdout
    #[arg(long, global = true)]
    json: bool,

    /// 后端模式：`auto`（优先探测运行中的 `mm3a-daemon`，否则回退直连）、`direct`、`daemon` 或 `mock`
    #[arg(long, value_enum, default_value_t = BackendMode::Auto, global = true)]
    backend: BackendMode,

    /// 本地单拥有者守护进程 IPC 端点（Unix Domain Socket / Windows Named Pipe）
    #[arg(long, global = true)]
    daemon_endpoint: Option<PathBuf>,

    /// `mock` 后端模拟的固件能力轨道（仅显式 `--backend mock` 生效）
    #[arg(long, value_enum, default_value_t = MockTrackArg::V2full, global = true)]
    mock_track: MockTrackArg,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Bluetrum .fot 固件容器检查、离线补丁构建、台账校验与合成夹具生成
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
enum FotCommands {
    /// 检查并校验 .fot 文件中的全部 CRC、LFSR 扇区与 ROM Product ID
    Inspect {
        /// .fot 固件镜像路径
        path: PathBuf,
    },
    /// 离线应用声明式补丁包并经 6 重安全门禁与可选 XRES 静音包生成新 `.fot`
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
enum SchemaCommands {
    /// 导出 `DeviceSnapshot`、`DeviceCapabilities`、`FotInspection` 与社区 DTO 的 JSON Schema
    Export {
        /// 目标输出目录（不存在时自动创建）
        out_dir: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum ProtocolCommands {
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
}

#[derive(Debug, Subcommand)]
enum DeviceCommands {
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
    /// 调节易失硬件主音量（`0..=16`；原厂 `1.2.5` 受 Flash 保护拦截）
    Volume {
        #[arg(value_parser = clap::value_parser!(u8).range(0..=i64::from(MASTER_VOL_MAX)))]
        volume: u8,
    },
    /// 切换静音状态（原厂 `1.2.5` 受 Flash 保护拦截）
    Mute {
        #[arg(value_enum)]
        state: ToggleArg,
    },
    /// 调节 `v2-full` 易失硬件主音量（`0..=16`，兼容历史别名）
    SetVolume {
        volume: u8,
        #[arg(long)]
        mute: Option<bool>,
    },
    /// 切换硬件安全左右声道互换
    LrReverse {
        #[arg(value_enum)]
        state: ToggleArg,
    },
    /// 切换硬件安全左右声道互换（兼容历史别名）
    SetLr {
        #[arg(value_enum)]
        state: ToggleArg,
    },
    /// 设置 `v2.1` 0.05 dB 左右声道衰减平衡（严格 `[-24.0, 0.0] dB`）
    LrBalance {
        #[arg(long, allow_hyphen_values = true)]
        left_db: f32,
        #[arg(long, allow_hyphen_values = true)]
        right_db: f32,
        /// 持久化至设备 NVRAM
        #[arg(long)]
        persist: bool,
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
    },
    /// 开关 `v2-full` 动态自动休眠（兼容历史别名）
    SetAutoSleep {
        #[arg(value_enum)]
        state: ToggleArg,
    },
    /// 配置 WS2812B 调光与自定义 24-bit RGB
    Led {
        #[arg(long, action = ArgAction::Set)]
        custom_rgb: bool,
        #[arg(long)]
        brightness: u8,
        /// 自定义 RGB，格式 `R,G,B`
        #[arg(long)]
        rgb: String,
        /// 持久化至设备 NVRAM
        #[arg(long)]
        persist: bool,
    },
    /// 配置开机默认输入源与提示音静音标志
    BootConfig {
        /// 开机默认输入源（`bluetooth`/`usb`/`aux`/`optical`/`coax`/`none`）
        #[arg(long, value_enum)]
        default_input: Option<DefaultInputArg>,
        #[arg(long, action = ArgAction::Set)]
        prompt_tone_muted: Option<bool>,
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
    },
    /// 立即关机
    PowerOff,
    /// 原厂 `HID 0x05`：清空蓝牙配对表并立即关机（勘误 E-11，必须显式确认）
    ClearBtPair {
        /// 显式确认清空全部蓝牙配对记录并立即关机
        #[arg(long)]
        confirm_clear_and_power_off: bool,
    },
}

#[derive(Debug, Subcommand)]
enum PeqCommands {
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
    /// 基于实测频响文本求解 8 段安全 AutoEQ（保证 `PRE_GAIN <= 0.0 dB`）
    Autoeq {
        /// 实测频响文本文件（支持 TSV/CSV/空白分隔 `freq_hz spl_db`）
        #[arg(long)]
        input: PathBuf,
        /// 目标参考曲线档位
        #[arg(long, value_enum)]
        target: TargetProfileArg,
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
enum CommunityCommands {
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
enum DaemonCommands {
    /// 探测本地 `mm3a-daemon` 存活与当前状态版本号
    Ping,
    /// 读取本地 `mm3a-daemon` 健康状态
    Health,
    /// 读取本地 `mm3a-daemon` 运行时摘要
    Status,
}

#[derive(Debug, Serialize)]
struct SchemaIndex {
    schema_count: usize,
    files: BTreeMap<String, String>,
}

fn parse_hex_or_dec_u8(raw: &str) -> Result<u8, String> {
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

fn parse_rgb(raw: &str) -> Result<[u8; 3], CliError> {
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return Err(CliError::invalid_args(
            format!("RGB 参数 `{raw}` 格式无效，期望 `R,G,B`"),
            None,
        ));
    }
    let r = parse_hex_or_dec_u8(parts[0]).map_err(|msg| CliError::invalid_args(msg, None))?;
    let g = parse_hex_or_dec_u8(parts[1]).map_err(|msg| CliError::invalid_args(msg, None))?;
    let b = parse_hex_or_dec_u8(parts[2]).map_err(|msg| CliError::invalid_args(msg, None))?;
    Ok([r, g, b])
}

fn parse_hex_bytes(raw: &str) -> Result<Vec<u8>, CliError> {
    let cleaned: String = raw
        .trim()
        .strip_prefix("0x")
        .or_else(|| raw.trim().strip_prefix("0X"))
        .unwrap_or(raw.trim())
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':' && *c != '-')
        .collect();
    if !cleaned.len().is_multiple_of(2) {
        return Err(CliError::invalid_args(
            format!(
                "十六进制字符串长度必须为偶数（实际 {} 字符）",
                cleaned.len()
            ),
            None,
        ));
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for i in (0..cleaned.len()).step_by(2) {
        let byte = u8::from_str_radix(&cleaned[i..i + 2], 16).map_err(|err| {
            CliError::invalid_args(
                format!("无效的十六进制片段 `{}`：{err}", &cleaned[i..i + 2]),
                None,
            )
        })?;
        out.push(byte);
    }
    Ok(out)
}

fn parse_fr_curve_text(raw: &str) -> Result<Vec<FrPoint>, CliError> {
    let mut points = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with('*')
            || trimmed.starts_with("//")
        {
            continue;
        }
        let tokens: Vec<&str> = trimmed
            .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .filter(|s| !s.is_empty())
            .collect();
        if tokens.len() < 2 {
            return Err(CliError::invalid_args(
                format!("频响文件第 {} 行字段不足 2 列：`{trimmed}`", idx + 1),
                Some(json!({ "line": idx + 1 })),
            ));
        }
        let Ok(freq_hz) = tokens[0].parse::<f64>() else {
            // 仅在尚未读取到任何数据点时允许跳过表头行（如 `Freq SPL`）。
            if points.is_empty() {
                continue;
            }
            return Err(CliError::invalid_args(
                format!("频响文件第 {} 行频率无效：`{}`", idx + 1, tokens[0]),
                Some(json!({ "line": idx + 1 })),
            ));
        };
        let spl_db = tokens[1].parse::<f64>().map_err(|_| {
            CliError::invalid_args(
                format!("频响文件第 {} 行声压级无效：`{}`", idx + 1, tokens[1]),
                Some(json!({ "line": idx + 1 })),
            )
        })?;
        if !freq_hz.is_finite() || freq_hz <= 0.0 || !spl_db.is_finite() {
            return Err(CliError::invalid_args(
                format!("频响文件第 {} 行包含非有限或非正频率值", idx + 1),
                Some(json!({ "line": idx + 1 })),
            ));
        }
        points.push(FrPoint { freq_hz, spl_db });
    }
    if points.len() < 2 {
        return Err(CliError::invalid_args(
            format!(
                "频响曲线至少需要 2 个有效采样点（实际 {} 点）",
                points.len()
            ),
            None,
        ));
    }
    Ok(points)
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn command_name(cmd: &Commands) -> &'static str {
    match cmd {
        Commands::Fot { action } => match action {
            FotCommands::Inspect { .. } => "fot.inspect",
            FotCommands::Build { .. } => "fot.build",
            FotCommands::VerifyManifest => "fot.verify-manifest",
            FotCommands::BuildSyntheticTest { .. } => "fot.build-synthetic-test",
        },
        Commands::Schema { action } => match action {
            SchemaCommands::Export { .. } => "schema.export",
        },
        Commands::Protocol { action } => match action {
            ProtocolCommands::Info => "protocol.info",
            ProtocolCommands::NvramEncode { .. } => "protocol.nvram-encode",
            ProtocolCommands::NvramDecode { .. } => "protocol.nvram-decode",
        },
        Commands::Device { action } => device_command_name(action),
        Commands::Peq { action } => match action {
            PeqCommands::Preset { .. } => "peq.preset",
            PeqCommands::PreGain { .. } => "peq.pre-gain",
            PeqCommands::Autoeq { .. } => "peq.autoeq",
            PeqCommands::ImportApo { .. } => "peq.import-apo",
            PeqCommands::ExportApo { .. } => "peq.export-apo",
        },
        Commands::Community { action } => match action {
            CommunityCommands::Status { .. } => "community.status",
            CommunityCommands::Login { .. } => "community.login",
            CommunityCommands::Logout { .. } => "community.logout",
            CommunityCommands::List { .. } => "community.list",
            CommunityCommands::Like { .. } => "community.like",
        },
        Commands::Daemon { action } => match action {
            DaemonCommands::Ping => "daemon.ping",
            DaemonCommands::Health => "daemon.health",
            DaemonCommands::Status => "daemon.status",
        },
    }
}

const fn device_command_name(action: &DeviceCommands) -> &'static str {
    match action {
        DeviceCommands::Probe => "device.probe",
        DeviceCommands::Status => "device.status",
        DeviceCommands::Snapshot => "device.snapshot",
        DeviceCommands::Vu => "device.vu",
        DeviceCommands::Input { .. } => "device.input",
        DeviceCommands::SetSource { .. } => "device.set-source",
        DeviceCommands::Volume { .. } => "device.volume",
        DeviceCommands::Mute { .. } => "device.mute",
        DeviceCommands::SetVolume { .. } => "device.set-volume",
        DeviceCommands::LrReverse { .. } => "device.lr-reverse",
        DeviceCommands::SetLr { .. } => "device.set-lr",
        DeviceCommands::LrBalance { .. } => "device.lr-balance",
        DeviceCommands::MonoDownmix { .. } => "device.mono-downmix",
        DeviceCommands::SetPreGain { .. } => "device.set-pre-gain",
        DeviceCommands::Sleep { .. } => "device.sleep",
        DeviceCommands::SetAutoSleep { .. } => "device.set-auto-sleep",
        DeviceCommands::Led { .. } => "device.led",
        DeviceCommands::BootConfig { .. } => "device.boot-config",
        DeviceCommands::Ldac { .. } => "device.ldac",
        DeviceCommands::BtGameMode { .. } => "device.bt-game-mode",
        DeviceCommands::BtPair => "device.bt-pair",
        DeviceCommands::BtClearPdl => "device.bt-clear-pdl",
        DeviceCommands::MultipointLabs { .. } => "device.multipoint-labs",
        DeviceCommands::PowerOff => "device.power-off",
        DeviceCommands::ClearBtPair { .. } => "device.clear-bt-pair",
    }
}

/// 将原厂 `1.2.5` 上对 `device volume` / `device mute` 的不支持错误升级为 ADR-002 Flash 磨损硬拦截。
fn map_stock_volume_flash_guard(err: CliError) -> CliError {
    if err.code != CliErrorCode::UnsupportedCapability {
        return err;
    }
    let is_stock125 = err
        .details
        .as_ref()
        .and_then(|d| d.get("currentTrack"))
        .and_then(Value::as_str)
        .is_some_and(|t| matches!(t, "Stock125" | "stock_125"));
    if is_stock125 {
        return CliError::flash_protection_blocked(
            "原厂 1.2.5 无易失硬件主音量（HID 0x24），经 HID 0x23 调音会立即擦写内置 SPI NOR Flash（ADR-002 / E-06）",
            Some(json!({
                "currentTrack": "stock_125",
                "recommendedTrack": "custom_v2_lite",
                "errataRef": "E-06",
            })),
        );
    }
    err
}

fn cmd_fot_inspect(path: &Path) -> Result<(Value, String), CliError> {
    let bytes = fs::read(path).map_err(|err| {
        CliError::fot_validation_failed(
            format!("读取 `{}` 失败：{err}", path.display()),
            Some(json!({ "path": path.display().to_string() })),
        )
    })?;
    let report = inspect_fot(&bytes)?;
    let ver = report
        .known_official_version
        .as_deref()
        .unwrap_or("自定义/未知版本");
    let mut text = String::new();
    let _ = writeln!(text, "文件:           {}", path.display());
    let _ = writeln!(
        text,
        "大小:           {} 字节 (0x{:x}, {} x 512B 块)",
        report.size_bytes, report.size_bytes, report.block_count
    );
    let _ = writeln!(text, "FOT SHA-256:    {}  ({ver})", report.fot_sha256);
    let _ = writeln!(text, "ROM Product ID: 0x{:08x}", report.rom_product_id);
    let _ = writeln!(text, "Boot Tag:       {}", report.boot_tag);
    text.push_str("完整性校验:     通过\n");
    if let Some(count) = report.xres_entry_count {
        let _ = writeln!(text, "XRES 条目数:    {count}");
    }
    text.push_str("\n分区信息:");
    for r in &report.regions {
        let _ = write!(
            text,
            "\n  [{}] {:<4}  flash=0x{:08x}  size={:>7} (0x{:05x})  agg_crc=0x{:04x}  sha256={}",
            r.index, r.name, r.flash_addr, r.size, r.size, r.agg_crc, r.sha256
        );
    }
    let val = serde_json::to_value(&report)
        .map_err(|err| CliError::internal_error(format!("JSON 序列化失败：{err}")))?;
    Ok((val, text))
}

fn cmd_fot_build(
    baseline_path: &Path,
    bundle_path: &Path,
    output_path: &Path,
    xres_silent_pack: bool,
) -> Result<(Value, String), CliError> {
    let baseline_bytes = fs::read(baseline_path).map_err(|err| {
        CliError::fot_validation_failed(
            format!("读取基线镜像 `{}` 失败：{err}", baseline_path.display()),
            Some(json!({ "baseline": baseline_path.display().to_string() })),
        )
    })?;
    let bundle_raw = fs::read_to_string(bundle_path).map_err(|err| {
        CliError::invalid_args(
            format!("读取补丁规格 `{}` 失败：{err}", bundle_path.display()),
            Some(json!({ "bundle": bundle_path.display().to_string() })),
        )
    })?;
    let mut spec: PatchBundleSpec = serde_json::from_str(&bundle_raw).map_err(|err| {
        CliError::invalid_args(
            format!("解析补丁规格 JSON `{}` 失败：{err}", bundle_path.display()),
            None,
        )
    })?;
    if xres_silent_pack {
        spec.enable_xres_silent_pack = true;
    }

    let artifact = apply_patch_bundle(&baseline_bytes, &spec)?;
    let inspected = inspect_fot(&artifact.fot_bytes)?;

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| {
            CliError::internal_error(format!("创建输出目录 `{}` 失败：{err}", parent.display()))
        })?;
    }
    fs::write(output_path, &artifact.fot_bytes).map_err(|err| {
        CliError::internal_error(format!("写入 `{}` 失败：{err}", output_path.display()))
    })?;

    let data = json!({
        "outputPath": output_path.display().to_string(),
        "profileId": artifact.profile_id,
        "baselineSha256": artifact.baseline_sha256,
        "outputSha256": artifact.output_sha256,
        "sizeBytes": inspected.size_bytes,
        "romProductId": format!("0x{:08X}", inspected.rom_product_id),
        "modifiedXcodBytes": artifact.modified_xcod_bytes,
        "xresSilentPackApplied": artifact.xres_silent_pack_applied,
        "xresEntryCount": inspected.xres_entry_count,
        "integrityOk": inspected.integrity_ok,
    });
    let text = format!(
        "已构建并通过 6 重安全门禁：{}（profile={}，改动 XCOD {} B，静音包={}，sha256={}）",
        output_path.display(),
        artifact.profile_id,
        artifact.modified_xcod_bytes,
        artifact.xres_silent_pack_applied,
        artifact.output_sha256
    );
    Ok((data, text))
}

fn cmd_fot_verify_manifest() -> Result<(Value, String), CliError> {
    let manifest = baseline_manifest()?;
    let data = json!({
        "schemaVersion": manifest.schema_version,
        "currentPatchBaseline": manifest.current_patch_baseline,
        "expectedFotSizeBytes": manifest.product.expected_fot_size_bytes,
        "romProductId": manifest.product.rom_product_id,
        "codeCaveCount": manifest.code_caves.len(),
        "firmwareVersionCount": manifest.firmware_versions.len(),
        "rejectedEntryCount": manifest.rejected_firmware_entries.len(),
        "forbiddenCommandCount": manifest.forbidden_commands.len(),
    });
    let text = format!(
        "manifest.json 校验通过：基线 {}，{} 个代码洞，{} 个已收录版本，{} 个拒收黑名单条目，{} 条永久禁用指令",
        manifest.current_patch_baseline,
        manifest.code_caves.len(),
        manifest.firmware_versions.len(),
        manifest.rejected_firmware_entries.len(),
        manifest.forbidden_commands.len(),
    );
    Ok((data, text))
}

fn cmd_fot_build_synthetic_test(
    out_path: &Path,
    xcod_fill: u8,
) -> Result<(Value, String), CliError> {
    let bytes = synthetic_fot::build_synthetic_fot(xcod_fill);
    let report = inspect_fot(&bytes)?;
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| {
            CliError::internal_error(format!("创建输出目录 `{}` 失败：{err}", parent.display()))
        })?;
    }
    fs::write(out_path, &bytes).map_err(|err| {
        CliError::internal_error(format!("写入 `{}` 失败：{err}", out_path.display()))
    })?;
    let data = json!({
        "path": out_path.display().to_string(),
        "sizeBytes": report.size_bytes,
        "xcodFillHex": format!("0x{xcod_fill:02X}"),
        "fotSha256": report.fot_sha256,
        "romProductId": format!("0x{:08X}", report.rom_product_id),
        "integrityOk": report.integrity_ok,
    });
    let text = format!(
        "已生成合成测试 .fot：{}（{} B，sha256={}）",
        out_path.display(),
        report.size_bytes,
        report.fot_sha256
    );
    Ok((data, text))
}

fn cmd_schema_export(out_dir: &Path) -> Result<(Value, String), CliError> {
    fs::create_dir_all(out_dir).map_err(|err| {
        CliError::internal_error(format!("创建目录 `{}` 失败：{err}", out_dir.display()))
    })?;

    let mut all_schemas: BTreeMap<String, Value> = BTreeMap::new();
    let core_entries = [
        (
            "DeviceSnapshot",
            serde_json::to_value(schema_for!(DeviceSnapshot)),
        ),
        (
            "DeviceCapabilities",
            serde_json::to_value(schema_for!(DeviceCapabilities)),
        ),
        (
            "ProtocolInfo",
            serde_json::to_value(schema_for!(ProtocolInfo)),
        ),
        (
            "FotInspection",
            serde_json::to_value(schema_for!(FotInspection)),
        ),
        (
            "V2NvramConfig",
            serde_json::to_value(schema_for!(V2NvramConfig)),
        ),
        ("OtaConfig", serde_json::to_value(schema_for!(OtaConfig))),
        ("OtaReport", serde_json::to_value(schema_for!(OtaReport))),
    ];
    for (name, res) in core_entries {
        let val =
            res.map_err(|err| CliError::internal_error(format!("{name} Schema 生成失败：{err}")))?;
        all_schemas.insert(name.to_owned(), val);
    }
    for (name, schema) in mm3a_community::export_schemas() {
        all_schemas.insert(name, schema);
    }

    let mut files = BTreeMap::new();
    for (name, schema) in &all_schemas {
        let filename = format!("{name}.schema.json");
        let path = out_dir.join(&filename);
        let content = serde_json::to_string_pretty(schema)
            .map_err(|err| CliError::internal_error(format!("{name} 的 JSON 序列化失败：{err}")))?;
        fs::write(&path, format!("{content}\n")).map_err(|err| {
            CliError::internal_error(format!("写入 `{}` 失败：{err}", path.display()))
        })?;
        files.insert(name.clone(), filename);
    }

    let index = SchemaIndex {
        schema_count: files.len(),
        files,
    };
    let index_json = serde_json::to_string_pretty(&index)
        .map_err(|err| CliError::internal_error(format!("序列化 index.json 失败：{err}")))?;
    fs::write(out_dir.join("index.json"), format!("{index_json}\n"))
        .map_err(|err| CliError::internal_error(format!("写入 index.json 失败：{err}")))?;

    let data = json!({
        "outDir": out_dir.display().to_string(),
        "schemaCount": index.schema_count,
        "files": index.files,
    });
    let text = format!(
        "已导出 {} 个 JSON Schema 至 {}",
        index.schema_count,
        out_dir.display()
    );
    Ok((data, text))
}

fn cmd_protocol_info() -> Result<(Value, String), CliError> {
    let info = ProtocolInfo::default();
    let val = serde_json::to_value(&info)
        .map_err(|err| CliError::internal_error(format!("JSON 序列化失败：{err}")))?;
    let mut text = String::new();
    let _ = writeln!(text, "型号:                {}", info.model);
    let _ = writeln!(text, "产品 UUID:           {}", info.product_uuid);
    let _ = writeln!(
        text,
        "USB VID:PID:         0x{:04X}:0x{:04X}",
        info.usb_vid, info.usb_pid
    );
    let _ = writeln!(
        text,
        "USB HID 报告:        ID=0x{:02X}, len={} B, usage_page=0x{:04X}",
        info.hid_report_id, info.hid_report_len, info.hid_usage_page
    );
    let _ = writeln!(text, "USB 音频类别:        {}", info.audio_usb_class);
    let _ = writeln!(text, "蓝牙高清编解码:      {}", info.bluetooth_hi_res_codec);
    let _ = writeln!(
        text,
        "BLE GAIA 服务:       {} (RX {}, TX {}, 上限 {} B)",
        info.gaia_service_uuid,
        info.gaia_rx_char_uuid,
        info.gaia_tx_char_uuid,
        info.ble_gaia_max_rx_len
    );
    let _ = writeln!(
        text,
        "BLE OTA 服务:        {} (RX {}, TX {}, 握手 {}, 提交保持 >= {} ms)",
        info.ota_service_uuid,
        info.ota_rx_char_uuid,
        info.ota_tx_char_uuid,
        info.ota_auth_handshake_hex,
        info.ota_min_post_commit_hold_ms
    );
    let _ = writeln!(
        text,
        "FOT 容器规格:        {} B, ROM Product ID 0x{:08X}",
        info.fot_container_size, info.fot_rom_product_id
    );
    let _ = write!(
        text,
        "PRE_GAIN 范围:       [{:.1}, {:.1}] dB（严禁正值）",
        info.pre_gain_min_db, info.pre_gain_max_db
    );
    Ok((val, text))
}

fn cmd_protocol_nvram_encode(
    flags: u8,
    sleep_timeout_sec: u16,
    led_brightness: u8,
    rgb_raw: &str,
    boot_source: Option<SourceArg>,
) -> Result<(Value, String), CliError> {
    let custom_rgb = parse_rgb(rgb_raw)?;
    let cfg = V2NvramConfig {
        schema_ver: V2_NVRAM_SCHEMA_VER,
        flags,
        sleep_timeout_sec,
        led_brightness,
        custom_rgb,
        boot_default_source: boot_source.map(InputSource::from),
        reserved: [0; 4],
    };
    let encoded = cfg.encode()?;
    let hex = bytes_to_hex(&encoded);
    let data = json!({
        "hex": hex,
        "sizeBytes": encoded.len(),
        "crc8SmbusHex": format!("0x{:02X}", encoded[V2_NVRAM_CRC_OFFSET]),
        "crc8Verify": crc8_smbus(&encoded[..V2_NVRAM_CRC_OFFSET]) == encoded[V2_NVRAM_CRC_OFFSET],
        "config": cfg,
    });
    let text = format!("{hex}  (crc8=0x{:02X})", encoded[V2_NVRAM_CRC_OFFSET]);
    Ok((data, text))
}

fn cmd_protocol_nvram_decode(raw_hex: &str) -> Result<(Value, String), CliError> {
    let bytes = parse_hex_bytes(raw_hex)?;
    let cfg = V2NvramConfig::decode(&bytes)?;
    let data = json!({
        "hex": bytes_to_hex(&bytes),
        "sizeBytes": bytes.len(),
        "crc8SmbusHex": format!("0x{:02X}", bytes[V2_NVRAM_CRC_OFFSET]),
        "integrityOk": true,
        "config": cfg,
    });
    let text = format!(
        "v2_cfg_t 有效：schema={} flags=0x{:02X} sleep={}s bri={} rgb={:?} boot={:?} crc8=0x{:02X}",
        cfg.schema_ver,
        cfg.flags,
        cfg.sleep_timeout_sec,
        cfg.led_brightness,
        cfg.custom_rgb,
        cfg.boot_default_source,
        bytes[V2_NVRAM_CRC_OFFSET],
    );
    Ok((data, text))
}

#[allow(clippy::too_many_lines)]
fn run_device_command(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    action: &DeviceCommands,
) -> Result<(Value, String), CliError> {
    if matches!(
        action,
        DeviceCommands::ClearBtPair {
            confirm_clear_and_power_off: false
        }
    ) {
        return Err(CliError::invalid_args(
            "原厂 HID 0x05 会清空蓝牙配对表并立即关机（勘误 E-11），必须显式传入 --confirm-clear-and-power-off",
            Some(json!({
                "errataRef": "E-11",
                "requiredFlag": "--confirm-clear-and-power-off",
            })),
        ));
    }

    let mut dev = create_backend(backend, daemon_endpoint, mock_track)?;
    match action {
        DeviceCommands::Probe => {
            let res = dev.probe()?;
            let text = format!(
                "后端: {}  轨道: {:?}  flashWearBug: {}",
                res.backend, res.track, res.capabilities.has_stock_pre_gain_flash_wear_bug
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Status => {
            let st = dev.status()?;
            let text = format!(
                "后端: {}  轨道: {:?} ({})  输入源: {:?}  主音量: {}/{MASTER_VOL_MAX}  静音: {}",
                st.backend,
                st.track,
                st.snapshot.firmware_version,
                st.snapshot.source,
                st.snapshot.master_volume,
                st.snapshot.muted,
            );
            let val = serde_json::to_value(st)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Snapshot => {
            let snap = dev.snapshot()?;
            let text = format!(
                "轨道: {:?} ({})  输入源: {:?}  主音量: {}/{MASTER_VOL_MAX}  静音: {}  L/R 互换: {}  PRE_GAIN: {:.2} dB",
                snap.track,
                snap.firmware_version,
                snap.source,
                snap.master_volume,
                snap.muted,
                snap.lr_reverse,
                snap.pre_gain_db,
            );
            let val = serde_json::to_value(snap)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Vu => {
            let vu = dev.read_vu_telemetry()?;
            let text = format!(
                "VU L={} R={} AVG={} clip={} sr={:?} bt_codec={:?} latency_ms={:?} game_mode={:?}",
                vu.left_peak,
                vu.right_peak,
                vu.average_peak,
                vu.clipping,
                vu.sample_rate_hz,
                vu.bt_codec,
                vu.bt_latency_ms,
                vu.bt_game_mode,
            );
            let val = serde_json::to_value(vu)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Input { source } | DeviceCommands::SetSource { source } => {
            let res = dev.set_source((*source).into())?;
            let text = format!(
                "已切换输入源：{:?}（帧 {}）",
                res.snapshot.source, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Volume { volume } => {
            let res = dev
                .set_volume(*volume, None)
                .map_err(map_stock_volume_flash_guard)?;
            let text = format!(
                "已设置主音量：{}/{MASTER_VOL_MAX}（帧 {}）",
                res.snapshot.master_volume, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Mute { state } => {
            let res = dev
                .set_mute(state.as_bool())
                .map_err(map_stock_volume_flash_guard)?;
            let text = format!(
                "已设置静音：{}（帧 {}）",
                res.snapshot.muted, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::SetVolume { volume, mute } => {
            let res = dev.set_volume(*volume, *mute)?;
            let text = format!(
                "已设置主音量：{}/{MASTER_VOL_MAX} 静音={}（帧 {}）",
                res.snapshot.master_volume, res.snapshot.muted, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::LrReverse { state } | DeviceCommands::SetLr { state } => {
            let res = dev.set_lr(state.as_bool())?;
            let text = format!(
                "已设置 L/R 互换：{}（帧 {}）",
                res.snapshot.lr_reverse, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::LrBalance {
            left_db,
            right_db,
            persist,
        } => {
            let val = dev.set_lr_balance(*left_db, *right_db, *persist)?;
            let text = format!(
                "已设置 L/R 平衡衰减：L={left_db:.2} dB R={right_db:.2} dB persist={persist}"
            );
            Ok((val, text))
        }
        DeviceCommands::MonoDownmix { state } => {
            let val = dev.set_mono_downmix(state.as_bool())?;
            let text = format!("已设置单声道 -3 dB 下混：{}", state.as_bool());
            Ok((val, text))
        }
        DeviceCommands::SetPreGain { db, purpose } => {
            let res = dev.set_pre_gain(*db, *purpose)?;
            let text = format!(
                "已设置 PRE_GAIN：{:.2} dB（帧 {}）",
                res.snapshot.pre_gain_db, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Sleep {
            enabled,
            timeout_sec,
        } => {
            let val = dev.set_sleep(*enabled, *timeout_sec)?;
            let text = format!("已设置自动休眠：enabled={enabled} timeout={timeout_sec}s");
            Ok((val, text))
        }
        DeviceCommands::SetAutoSleep { state } => {
            let res = dev.set_auto_sleep(state.as_bool())?;
            let text = format!(
                "已设置动态自动休眠：{}（帧 {}）",
                res.snapshot.sleep.auto_sleep_enabled, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Led {
            custom_rgb,
            brightness,
            rgb,
            persist,
        } => {
            let [r, g, b] = parse_rgb(rgb)?;
            let cfg = LedConfig {
                custom_rgb_enabled: *custom_rgb,
                brightness: *brightness,
                r,
                g,
                b,
                persist: *persist,
            };
            let val = dev.set_led_config(cfg)?;
            let text = format!(
                "已设置 LED：custom_rgb={custom_rgb} brightness={brightness} rgb=({r},{g},{b}) persist={persist}"
            );
            Ok((val, text))
        }
        DeviceCommands::BootConfig {
            default_input,
            prompt_tone_muted,
        } => {
            let mut flags_mask = 0_u8;
            let mut flags_val = 0_u8;
            let mut boot_source = None;
            if let Some(src_arg) = default_input {
                flags_mask |= V2_FLAG_BOOT_SOURCE_OVERRIDE;
                if let Some(src) = src_arg.to_source() {
                    flags_val |= V2_FLAG_BOOT_SOURCE_OVERRIDE;
                    boot_source = Some(src);
                }
            }
            if let Some(muted) = prompt_tone_muted {
                flags_mask |= V2_FLAG_PROMPT_TONE_MUTED;
                if *muted {
                    flags_val |= V2_FLAG_PROMPT_TONE_MUTED;
                }
            }
            if flags_mask == 0 {
                return Err(CliError::invalid_args(
                    "至少需要指定 --default-input 或 --prompt-tone-muted 之一",
                    None,
                ));
            }
            let cfg = dev.set_boot_config(boot_source, flags_mask, flags_val)?;
            let text = format!(
                "已更新开机配置：boot_default_source={:?} prompt_tone_muted={} flags=0x{:02X}",
                cfg.boot_default_source, cfg.prompt_tone_muted, cfg.v2_flags
            );
            let val = serde_json::to_value(cfg)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Ldac { state } => {
            let val = dev.set_ldac(state.as_bool())?;
            let text = format!("已设置 Sony LDAC：{}", state.as_bool());
            Ok((val, text))
        }
        DeviceCommands::BtGameMode { state } => {
            let val = dev.set_bt_game_mode(state.as_bool())?;
            let text = format!("已设置蓝牙低延迟游戏模式：{}", state.as_bool());
            Ok((val, text))
        }
        DeviceCommands::BtPair => {
            let val = dev.bt_enter_pairing()?;
            Ok((val, "已触发蓝牙进入配对模式".to_owned()))
        }
        DeviceCommands::BtClearPdl => {
            let val = dev.bt_clear_pdl()?;
            Ok((val, "已清除蓝牙配对表 PDL（不关机）".to_owned()))
        }
        DeviceCommands::MultipointLabs {
            state,
            acknowledge_labs_risk,
            keep_ldac,
        } => {
            let val =
                dev.set_multipoint_labs(state.as_bool(), *acknowledge_labs_risk, !keep_ldac)?;
            let text = format!(
                "已设置蓝牙一拖二 Labs：{}（keep_ldac={keep_ldac}）",
                state.as_bool()
            );
            Ok((val, text))
        }
        DeviceCommands::PowerOff => {
            let val = dev.power_off()?;
            Ok((val, "已发送立即关机指令".to_owned()))
        }
        DeviceCommands::ClearBtPair {
            confirm_clear_and_power_off,
        } => {
            let confirm = ClearBtPairConfirmation::from_bool(*confirm_clear_and_power_off);
            let val = dev.clear_bt_pair_and_power_off(confirm)?;
            Ok((val, "已执行清空蓝牙配对表并关机（HID 0x05）".to_owned()))
        }
    }
}

#[allow(clippy::too_many_lines)]
fn run_peq_command(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    action: &PeqCommands,
) -> Result<(Value, String), CliError> {
    match action {
        PeqCommands::Preset { preset } => {
            let mut dev = create_backend(backend, daemon_endpoint, mock_track)?;
            let res = dev.set_eq_preset((*preset).into())?;
            let text = format!(
                "已切换 EQ 预设：{:?}（帧 {}）",
                res.snapshot.eq_preset, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        PeqCommands::PreGain { db } => {
            let _ = mm3a_protocol::encode_pre_gain_q88_strict(*db)?;
            let mut dev = create_backend(backend, daemon_endpoint, mock_track)?;
            let res = dev.set_pre_gain(*db, PreGainPurposeArg::PeqHeadroom)?;
            let text = format!(
                "已设置 PEQ 安全 PRE_GAIN：{:.2} dB（帧 {}）",
                res.snapshot.pre_gain_db, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        PeqCommands::Autoeq {
            input,
            target,
            max_boost_db,
            sample_rate_hz,
            apply,
        } => {
            let raw = fs::read_to_string(input).map_err(|err| {
                CliError::invalid_args(
                    format!("读取频响文件 `{}` 失败：{err}", input.display()),
                    Some(json!({ "input": input.display().to_string() })),
                )
            })?;
            let curve = parse_fr_curve_text(&raw)?;
            let options = AutoEqOptions {
                sample_rate_hz: *sample_rate_hz,
                max_boost_db: *max_boost_db,
                band_count: PEQ_BAND_COUNT,
            };
            let target_profile: TargetCurveProfile = (*target).into();
            let solution = solve_autoeq(&curve, target_profile, &options)?;
            let apply_result = if *apply {
                let mut dev = create_backend(backend, daemon_endpoint, mock_track)?;
                Some(dev.apply_peq_bands(&solution.bands, *sample_rate_hz, true)?)
            } else {
                None
            };
            let data = json!({
                "target": target_profile,
                "pointCount": curve.len(),
                "bands": solution.bands,
                "recommendedPreGainDb": solution.recommended_pre_gain_db,
                "rmsErrorBeforeDb": solution.rms_error_before_db,
                "rmsErrorAfterDb": solution.rms_error_after_db,
                "applied": *apply,
                "applyResult": apply_result,
            });
            let text = format!(
                "AutoEQ 求解完成（目标 {:?}，{} 段）：RMS {:.2} -> {:.2} dB，推荐 PRE_GAIN {:.2} dB，applied={apply}",
                target_profile,
                solution.bands.len(),
                solution.rms_error_before_db,
                solution.rms_error_after_db,
                solution.recommended_pre_gain_db
            );
            Ok((data, text))
        }
        PeqCommands::ImportApo { input, apply } => {
            let raw = fs::read_to_string(input).map_err(|err| {
                CliError::invalid_args(
                    format!("读取 APO 文件 `{}` 失败：{err}", input.display()),
                    Some(json!({ "input": input.display().to_string() })),
                )
            })?;
            let doc = parse_apo_text(&raw)?;
            let (bands, safe_pre_gain_db) = doc.to_safe_mm3a_peq()?;
            let preamp_clamped = doc.preamp_db.is_some_and(|raw_p| raw_p > safe_pre_gain_db);
            let apply_result = if *apply {
                let mut dev = create_backend(backend, daemon_endpoint, mock_track)?;
                Some(dev.apply_peq_bands(&bands, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, true)?)
            } else {
                None
            };
            let data = json!({
                "originalPreampDb": doc.preamp_db,
                "safePreGainDb": safe_pre_gain_db,
                "preampClamped": preamp_clamped,
                "enabledBandCount": bands.iter().filter(|b| b.filter_type != FilterType::Off).count(),
                "bands": bands,
                "applied": *apply,
                "applyResult": apply_result,
            });
            let text = format!(
                "APO 导入完成：原始 Preamp={:?} dB -> 安全 PRE_GAIN={safe_pre_gain_db:.2} dB（钳位={preamp_clamped}，applied={apply}）",
                doc.preamp_db
            );
            Ok((data, text))
        }
        PeqCommands::ExportApo { output } => {
            let mut dev = create_backend(backend, daemon_endpoint, mock_track)?;
            let snap = dev.snapshot()?;
            let safe_preamp = snap.pre_gain_db.min(0.0);
            let bands: Vec<PeqBand> = (0..PEQ_BAND_COUNT)
                .map(|idx| PeqBand {
                    index: u8::try_from(idx).unwrap_or(0),
                    freq_hz: 1_000,
                    q: 1.0,
                    gain_db: 0.0,
                    filter_type: FilterType::Off,
                })
                .collect();
            let doc = ApoPeqDocument {
                preamp_db: Some(safe_preamp),
                bands,
            };
            let text_content = format_apo_text(&doc);
            if let Some(out_path) = output {
                if let Some(parent) = out_path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent).map_err(|err| {
                        CliError::internal_error(format!(
                            "创建输出目录 `{}` 失败：{err}",
                            parent.display()
                        ))
                    })?;
                }
                fs::write(out_path, &text_content).map_err(|err| {
                    CliError::internal_error(format!("写入 `{}` 失败：{err}", out_path.display()))
                })?;
            }
            let data = json!({
                "preampDb": safe_preamp,
                "preset": snap.eq_preset,
                "bandCount": PEQ_BAND_COUNT,
                "bandSource": "flat_placeholder",
                "outputPath": output.as_ref().map(|p| p.display().to_string()),
                "text": text_content,
            });
            Ok((data, text_content))
        }
    }
}

fn run_daemon_command(
    daemon_endpoint: Option<PathBuf>,
    action: &DaemonCommands,
) -> Result<(Value, String), CliError> {
    let endpoint = resolve_daemon_endpoint(daemon_endpoint);
    let client = DaemonRpcBackend::new(endpoint);
    match action {
        DaemonCommands::Ping => {
            let val = client.ping()?;
            let text = format!("守护进程响应正常：{val}");
            Ok((val, text))
        }
        DaemonCommands::Health => {
            let val = client.health()?;
            let text = format!("守护进程健康：{val}");
            Ok((val, text))
        }
        DaemonCommands::Status => {
            let val = client.daemon_status()?;
            let text = format!("守护进程状态：{val}");
            Ok((val, text))
        }
    }
}

fn run_command(cli: &Cli) -> Result<(Value, String), CliError> {
    match &cli.command {
        Commands::Fot { action } => match action {
            FotCommands::Inspect { path } => cmd_fot_inspect(path),
            FotCommands::Build {
                baseline,
                bundle,
                output,
                xres_silent_pack,
            } => cmd_fot_build(baseline, bundle, output, *xres_silent_pack),
            FotCommands::VerifyManifest => cmd_fot_verify_manifest(),
            FotCommands::BuildSyntheticTest {
                out_path,
                xcod_fill,
            } => cmd_fot_build_synthetic_test(out_path, *xcod_fill),
        },
        Commands::Schema { action } => match action {
            SchemaCommands::Export { out_dir } => cmd_schema_export(out_dir),
        },
        Commands::Protocol { action } => match action {
            ProtocolCommands::Info => cmd_protocol_info(),
            ProtocolCommands::NvramEncode {
                flags,
                sleep_timeout_sec,
                led_brightness,
                rgb,
                boot_source,
            } => cmd_protocol_nvram_encode(
                *flags,
                *sleep_timeout_sec,
                *led_brightness,
                rgb,
                *boot_source,
            ),
            ProtocolCommands::NvramDecode { hex } => cmd_protocol_nvram_decode(hex),
        },
        Commands::Device { action } => run_device_command(
            cli.backend,
            cli.daemon_endpoint.clone(),
            cli.mock_track,
            action,
        ),
        Commands::Peq { action } => run_peq_command(
            cli.backend,
            cli.daemon_endpoint.clone(),
            cli.mock_track,
            action,
        ),
        Commands::Community { action } => match action {
            CommunityCommands::Status { region } => community_cmd::cmd_status(*region),
            CommunityCommands::Login {
                region,
                account,
                password_env,
            } => community_cmd::cmd_login(*region, account, password_env.as_deref()),
            CommunityCommands::Logout { region } => community_cmd::cmd_logout(*region),
            CommunityCommands::List {
                region,
                query,
                page,
                page_size,
            } => community_cmd::cmd_list(*region, query.clone(), *page, *page_size),
            CommunityCommands::Like { id, region } => community_cmd::cmd_like(*region, id),
        },
        Commands::Daemon { action } => run_daemon_command(cli.daemon_endpoint.clone(), action),
    }
}

fn raw_args_request_json() -> bool {
    std::env::args_os().skip(1).any(|arg| arg == "--json")
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(parsed) => parsed,
        Err(err) => {
            if matches!(
                err.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) {
                let _ = err.print();
                return ExitCode::SUCCESS;
            }
            if raw_args_request_json() {
                let cli_err = CliError::invalid_args(
                    err.to_string().trim().to_owned(),
                    Some(json!({ "clapKind": format!("{:?}", err.kind()) })),
                );
                print_json_err("cli.parse", &cli_err);
                return cli_err.exit_code();
            }
            let _ = err.print();
            return CliError::invalid_args("", None).exit_code();
        }
    };

    let cmd = command_name(&cli.command);
    match run_command(&cli) {
        Ok((data, text)) => {
            if cli.json {
                if let Err(err) = print_json_ok(cmd, data) {
                    print_json_err(cmd, &err);
                    return err.exit_code();
                }
            } else {
                println!("{text}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            if cli.json {
                print_json_err(cmd, &err);
            } else {
                eprintln!("错误 [{}]：{}", err.code.as_str(), err.message);
            }
            err.exit_code()
        }
    }
}
