//! 严格对齐 `api/daemon-rpc/rpc.schema.json`（`schemaVersion: "1.0.0"`）与
//! `api/cli-json/error-codes.schema.json` 的 NDJSON JSON-RPC 2.0 线协议类型定义。

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use mm3a_core::{OtaProgress, OtaReport};
use mm3a_protocol::{FirmwareTrack, MuteAction, PersistenceMode, VolumeCommand};
use mm3a_storage::{StorageError, StoragePaths};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// 与 `api/daemon-rpc/rpc.schema.json` 对齐的契约版本号。
pub const DAEMON_RPC_SCHEMA_VERSION: &str = "1.0.0";

/// 守护进程名称标识。
pub const DAEMON_NAME: &str = "mm3a-daemon";

/// 守护进程构建版本（来自 Cargo workspace）。
pub const DAEMON_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 单行 NDJSON 帧上限（256 KiB，防止恶意或异常超长行触发 OOM）。
pub const MAX_NDJSON_LINE_BYTES: usize = 256 * 1024;

/// 默认事件广播通道容量。
pub const DEFAULT_EVENT_CHANNEL_CAPACITY: usize = 256;

/// 当入站请求帧无法解析或未提供合法 `RequestId` 时，错误响应使用的合规哨兵 ID
/// （严格对齐 `api/daemon-rpc/rpc.schema.json#/$defs/RequestId` 的 1..=128 字符字符串约束）。
pub const UNATTRIBUTED_ERROR_REQUEST_ID: &str = "_error";

/// `RequestId` 字符串最大字符长度（对齐 `rpc.schema.json`）。
pub const MAX_REQUEST_ID_CHARS: usize = 128;

/// `clientName` 字符串最大字符长度（对齐 `rpc.schema.json`）。
pub const MAX_CLIENT_NAME_CHARS: usize = 64;

/// 解析与 Studio / `mm3a-cli` 共享的跨进程存储目录集合。
pub fn resolve_shared_storage_paths() -> Result<StoragePaths, StorageError> {
    StoragePaths::resolve_shared()
}

/// 返回平台默认的单拥有者守护进程跨进程通信端点路径。
///
/// 与 `mm3a-cli` / Studio 的 `default_daemon_endpoint` 保持唯一约定：
/// - Unix（Linux / macOS）：优先 `$XDG_RUNTIME_DIR/mm3a-daemon.sock`；
///   无 `XDG_RUNTIME_DIR` 时通过 `mm3a_storage::StoragePaths::resolve_shared()` 落于共享 `cache_dir/mm3a-daemon.sock`
///   （若环境变量亦缺失则回退至用户专属 `/tmp/mm3a-studio-<uid>/mm3a-daemon.sock`），
///   避免多用户共享 `/tmp` 目录预占风险并统一 macOS / Linux 多进程路径；
/// - Windows：`\\.\pipe\mm3a-daemon`。
pub fn default_daemon_endpoint() -> PathBuf {
    #[cfg(unix)]
    {
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
            && !dir.is_empty()
        {
            return PathBuf::from(dir).join("mm3a-daemon.sock");
        }
        if let Ok(paths) = StoragePaths::resolve_shared() {
            return paths.cache_dir.join("mm3a-daemon.sock");
        }
        PathBuf::from("/tmp")
            .join(format!("mm3a-studio-{}", fallback_unix_user_tag()))
            .join("mm3a-daemon.sock")
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(r"\\.\pipe\mm3a-daemon")
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
pub(crate) fn current_effective_uid() -> u32 {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: POSIX `geteuid()` 无参数、线程安全且恒返回当前进程的有效用户 ID。
    unsafe { geteuid() }
}

#[cfg(unix)]
fn fallback_unix_user_tag() -> String {
    current_effective_uid().to_string()
}

/// 守护进程启动配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonConfig {
    /// 监听端点路径（Unix Domain Socket 路径或 Windows Named Pipe 名称）。
    pub endpoint: PathBuf,
    /// 最大并发客户端连接数（请求在控制器层依然严格串行化）。
    pub max_clients: usize,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            endpoint: default_daemon_endpoint(),
            max_clients: 16,
        }
    }
}

/// 与 `api/cli-json/error-codes.schema.json` 对齐的稳定错误码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RpcErrorCode {
    InvalidArgs,
    DeviceNotFound,
    IdentityRejected,
    FlashProtectionBlocked,
    UnsupportedCapability,
    ProtocolError,
    FotValidationFailed,
    OtaPreflightFailed,
    TransportIo,
    DaemonUnavailable,
    InternalError,
}

/// 结构化 RPC 错误体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcErrorObject {
    pub code: RpcErrorCode,
    pub message: String,
    pub recoverable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

/// 与 `api/daemon-rpc/rpc.schema.json#/$defs/RequestId` 对齐的请求 ID。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RequestId {
    Integer(u64),
    String(String),
}

impl RequestId {
    /// 当入站请求帧畸形或缺少合法 ID 时用于错误响应的合规哨兵 ID。
    pub fn unattributed_error() -> Self {
        Self::String(UNATTRIBUTED_ERROR_REQUEST_ID.to_owned())
    }

    /// 判定是否为服务端生成的未归属错误哨兵 ID。
    pub fn is_unattributed_error(&self) -> bool {
        matches!(self, Self::String(s) if s == UNATTRIBUTED_ERROR_REQUEST_ID)
    }

    /// 按 `rpc.schema.json#/$defs/RequestId` 校验：`integer >= 1` 或 `string (1..=128)`。
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Integer(n) => *n >= 1,
            Self::String(s) => {
                let count = s.chars().count();
                (1..=MAX_REQUEST_ID_CHARS).contains(&count)
            }
        }
    }
}

/// 严格对齐 `api/daemon-rpc/rpc.schema.json#/$defs/VolumeCommandParams` 的线协议参数 DTO。
///
/// 避免 `mm3a_protocol::VolumeCommand::MuteOnly(MuteAction)` 在 `#[serde(tag = "kind")]` 下
/// 序列化为 `{"kind":"mute_only","toggle":null}`，确保双端严格收发 `{"kind":"mute_only","action":"toggle"}`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VolumeCommandRpcParams {
    Absolute {
        level: u8,
        mute: MuteAction,
        persistence: PersistenceMode,
    },
    RelativeStep {
        delta: i8,
        unmute_on_up: bool,
    },
    MuteOnly {
        action: MuteAction,
    },
}

impl From<VolumeCommand> for VolumeCommandRpcParams {
    fn from(cmd: VolumeCommand) -> Self {
        match cmd {
            VolumeCommand::Absolute {
                level,
                mute,
                persistence,
            } => Self::Absolute {
                level,
                mute,
                persistence,
            },
            VolumeCommand::RelativeStep {
                delta,
                unmute_on_up,
            } => Self::RelativeStep {
                delta,
                unmute_on_up,
            },
            VolumeCommand::MuteOnly(action) => Self::MuteOnly { action },
        }
    }
}

impl TryFrom<VolumeCommandRpcParams> for VolumeCommand {
    type Error = RpcErrorObject;

    fn try_from(params: VolumeCommandRpcParams) -> Result<Self, Self::Error> {
        match params {
            VolumeCommandRpcParams::Absolute {
                level,
                mute,
                persistence,
            } => Ok(Self::Absolute {
                level,
                mute,
                persistence,
            }),
            VolumeCommandRpcParams::RelativeStep {
                delta,
                unmute_on_up,
            } => Ok(Self::RelativeStep {
                delta,
                unmute_on_up,
            }),
            VolumeCommandRpcParams::MuteOnly { action } => {
                if action == MuteAction::Unchanged {
                    return Err(RpcErrorObject {
                        code: RpcErrorCode::InvalidArgs,
                        message:
                            "mute_only.action 仅允许 `unmute`、`mute` 或 `toggle`，不允许 `unchanged`"
                                .to_owned(),
                        recoverable: true,
                        details: None,
                    });
                }
                Ok(Self::MuteOnly(action))
            }
        }
    }
}

/// 与 `api/daemon-rpc/rpc.schema.json#/$defs/RpcMethod` 完全一致的方法枚举。
///
/// 永久不包含有线 USB 刷机（`HID 0x3A` / `MSC 0xF0`，勘误 E-15）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RpcMethod {
    #[serde(rename = "daemon.ping")]
    DaemonPing,
    #[serde(rename = "daemon.health")]
    DaemonHealth,
    #[serde(rename = "daemon.status")]
    DaemonStatus,
    #[serde(rename = "device.list")]
    DeviceList,
    #[serde(rename = "device.probe")]
    DeviceProbe,
    #[serde(rename = "device.snapshot")]
    DeviceSnapshot,
    #[serde(rename = "device.read_vu_telemetry")]
    DeviceReadVuTelemetry,
    #[serde(rename = "device.read_peq_bands")]
    DeviceReadPeqBands,
    #[serde(rename = "device.set_input_source")]
    DeviceSetInputSource,
    #[serde(rename = "device.set_master_volume")]
    DeviceSetMasterVolume,
    #[serde(rename = "device.apply_volume_command")]
    DeviceApplyVolumeCommand,
    #[serde(rename = "device.set_mute")]
    DeviceSetMute,
    #[serde(rename = "device.set_eq_preset")]
    DeviceSetEqPreset,
    #[serde(rename = "device.apply_peq_bands")]
    DeviceApplyPeqBands,
    #[serde(rename = "device.set_pre_gain")]
    DeviceSetPreGain,
    #[serde(rename = "device.step_pre_gain")]
    DeviceStepPreGain,
    #[serde(rename = "device.set_lr_reverse")]
    DeviceSetLrReverse,
    #[serde(rename = "device.set_lr_balance")]
    DeviceSetLrBalance,
    #[serde(rename = "device.set_mono_downmix")]
    DeviceSetMonoDownmix,
    #[serde(rename = "device.set_auto_sleep")]
    DeviceSetAutoSleep,
    #[serde(rename = "device.set_off_timer")]
    DeviceSetOffTimer,
    #[serde(rename = "device.set_led_config")]
    DeviceSetLedConfig,
    #[serde(rename = "device.set_boot_config")]
    DeviceSetBootConfig,
    #[serde(rename = "device.set_prompt_tone")]
    DeviceSetPromptTone,
    #[serde(rename = "device.set_ldac")]
    DeviceSetLdac,
    #[serde(rename = "device.set_bt_game_mode")]
    DeviceSetBtGameMode,
    #[serde(rename = "device.bt_enter_pairing")]
    DeviceBtEnterPairing,
    #[serde(rename = "device.bt_clear_pdl")]
    DeviceBtClearPdl,
    #[serde(rename = "device.set_multipoint_labs")]
    DeviceSetMultipointLabs,
    #[serde(rename = "device.power_off")]
    DevicePowerOff,
    #[serde(rename = "device.clear_bt_pair_and_power_off")]
    DeviceClearBtPairAndPowerOff,
    #[serde(rename = "peq.apply_bands")]
    PeqApplyBands,
    #[serde(rename = "peq.solve_autoeq")]
    PeqSolveAutoEq,
    #[serde(rename = "peq.import_apo")]
    PeqImportApo,
    #[serde(rename = "peq.export_apo")]
    PeqExportApo,
    #[serde(rename = "ota.preflight")]
    OtaPreflight,
    #[serde(rename = "ota.start")]
    OtaStart,
    #[serde(rename = "ota.status")]
    OtaStatus,
    #[serde(rename = "debug.agent_status")]
    DebugAgentStatus,
    #[serde(rename = "debug.agent_arm")]
    DebugAgentArm,
    #[serde(rename = "debug.ring_log")]
    DebugRingLog,
    #[serde(rename = "debug.ram_peek")]
    DebugRamPeek,
    #[serde(rename = "debug.acm_i2c_read")]
    DebugAcmI2cRead,
    #[serde(rename = "debug.acm_i2c_write")]
    DebugAcmI2cWrite,
    #[serde(rename = "debug.ram_snapshot")]
    DebugRamSnapshot,
    #[serde(rename = "events.subscribe")]
    EventsSubscribe,
    #[serde(rename = "events.unsubscribe")]
    EventsUnsubscribe,
}

impl RpcMethod {
    /// 返回契约定义的方法全名。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DaemonPing => "daemon.ping",
            Self::DaemonHealth => "daemon.health",
            Self::DaemonStatus => "daemon.status",
            Self::DeviceList => "device.list",
            Self::DeviceProbe => "device.probe",
            Self::DeviceSnapshot => "device.snapshot",
            Self::DeviceReadVuTelemetry => "device.read_vu_telemetry",
            Self::DeviceReadPeqBands => "device.read_peq_bands",
            Self::DeviceSetInputSource => "device.set_input_source",
            Self::DeviceSetMasterVolume => "device.set_master_volume",
            Self::DeviceApplyVolumeCommand => "device.apply_volume_command",
            Self::DeviceSetMute => "device.set_mute",
            Self::DeviceSetEqPreset => "device.set_eq_preset",
            Self::DeviceApplyPeqBands => "device.apply_peq_bands",
            Self::DeviceSetPreGain => "device.set_pre_gain",
            Self::DeviceStepPreGain => "device.step_pre_gain",
            Self::DeviceSetLrReverse => "device.set_lr_reverse",
            Self::DeviceSetLrBalance => "device.set_lr_balance",
            Self::DeviceSetMonoDownmix => "device.set_mono_downmix",
            Self::DeviceSetAutoSleep => "device.set_auto_sleep",
            Self::DeviceSetOffTimer => "device.set_off_timer",
            Self::DeviceSetLedConfig => "device.set_led_config",
            Self::DeviceSetBootConfig => "device.set_boot_config",
            Self::DeviceSetPromptTone => "device.set_prompt_tone",
            Self::DeviceSetLdac => "device.set_ldac",
            Self::DeviceSetBtGameMode => "device.set_bt_game_mode",
            Self::DeviceBtEnterPairing => "device.bt_enter_pairing",
            Self::DeviceBtClearPdl => "device.bt_clear_pdl",
            Self::DeviceSetMultipointLabs => "device.set_multipoint_labs",
            Self::DevicePowerOff => "device.power_off",
            Self::DeviceClearBtPairAndPowerOff => "device.clear_bt_pair_and_power_off",
            Self::PeqApplyBands => "peq.apply_bands",
            Self::PeqSolveAutoEq => "peq.solve_autoeq",
            Self::PeqImportApo => "peq.import_apo",
            Self::PeqExportApo => "peq.export_apo",
            Self::OtaPreflight => "ota.preflight",
            Self::OtaStart => "ota.start",
            Self::OtaStatus => "ota.status",
            Self::DebugAgentStatus => "debug.agent_status",
            Self::DebugAgentArm => "debug.agent_arm",
            Self::DebugRingLog => "debug.ring_log",
            Self::DebugRamPeek => "debug.ram_peek",
            Self::DebugAcmI2cRead => "debug.acm_i2c_read",
            Self::DebugAcmI2cWrite => "debug.acm_i2c_write",
            Self::DebugRamSnapshot => "debug.ram_snapshot",
            Self::EventsSubscribe => "events.subscribe",
            Self::EventsUnsubscribe => "events.unsubscribe",
        }
    }
}

/// 与 `api/daemon-rpc/rpc.schema.json#/$defs/EventTopic` 完全一致的实时广播主题枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EventTopic {
    #[serde(rename = "device.snapshot_updated")]
    DeviceSnapshotUpdated,
    #[serde(rename = "device.connection_changed")]
    DeviceConnectionChanged,
    #[serde(rename = "device.vu_telemetry")]
    DeviceVuTelemetry,
    #[serde(rename = "ota.progress")]
    OtaProgress,
    #[serde(rename = "automation.rule_triggered")]
    AutomationRuleTriggered,
    #[serde(rename = "daemon.warning")]
    DaemonWarning,
}

impl EventTopic {
    /// 全部受支持事件主题（用于未指定 `topics` 时的全量订阅）。
    pub const ALL: [Self; 6] = [
        Self::DeviceSnapshotUpdated,
        Self::DeviceConnectionChanged,
        Self::DeviceVuTelemetry,
        Self::OtaProgress,
        Self::AutomationRuleTriggered,
        Self::DaemonWarning,
    ];
}

/// 跨进程 JSON-RPC 请求帧。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcRequest {
    pub schema_version: String,
    pub kind: String,
    pub id: RequestId,
    pub method: RpcMethod,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    pub params: Value,
}

impl RpcRequest {
    /// 构造标准 `schemaVersion: "1.0.0"` 请求帧。
    pub fn new(
        id: RequestId,
        method: RpcMethod,
        params: Value,
        client_name: Option<String>,
        expected_revision: Option<u64>,
    ) -> Self {
        Self {
            schema_version: DAEMON_RPC_SCHEMA_VERSION.to_owned(),
            kind: "request".to_owned(),
            id,
            method,
            client_name,
            expected_revision,
            params,
        }
    }
}

/// 跨进程 JSON-RPC 响应帧。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcResponse {
    pub schema_version: String,
    pub kind: String,
    pub id: RequestId,
    pub ok: bool,
    pub revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcErrorObject>,
}

impl RpcResponse {
    pub fn ok(id: RequestId, revision: u64, result: Value) -> Self {
        Self {
            schema_version: DAEMON_RPC_SCHEMA_VERSION.to_owned(),
            kind: "response".to_owned(),
            id,
            ok: true,
            revision,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: RequestId, revision: u64, error: RpcErrorObject) -> Self {
        Self {
            schema_version: DAEMON_RPC_SCHEMA_VERSION.to_owned(),
            kind: "response".to_owned(),
            id,
            ok: false,
            revision,
            result: None,
            error: Some(error),
        }
    }
}

/// 跨进程 JSON-RPC 实时推送事件帧（严格对齐 `RpcEvent`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcEvent {
    pub schema_version: String,
    pub kind: String,
    pub topic: EventTopic,
    pub revision: u64,
    pub timestamp_ms: u64,
    pub payload: Value,
}

impl RpcEvent {
    pub fn new(topic: EventTopic, revision: u64, payload: Value) -> Self {
        Self {
            schema_version: DAEMON_RPC_SCHEMA_VERSION.to_owned(),
            kind: "event".to_owned(),
            topic,
            revision,
            timestamp_ms: current_unix_ms(),
            payload,
        }
    }
}

/// 下行 NDJSON 帧（客户端在订阅事件后可能交替收到响应帧与事件帧）。
#[derive(Debug, Clone, PartialEq)]
pub enum ServerFrame {
    Response(RpcResponse),
    Event(RpcEvent),
}

impl ServerFrame {
    pub fn parse_ndjson_line(line: &str) -> Result<Self, DaemonError> {
        let raw: Value = serde_json::from_str(line)?;
        let kind = raw
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        match kind.as_str() {
            "response" => Ok(Self::Response(serde_json::from_value(raw)?)),
            "event" => Ok(Self::Event(serde_json::from_value(raw)?)),
            _ => Err(DaemonError::InvalidFrameKind(kind)),
        }
    }
}

/// 守护进程健康检查结果（供 `daemon.health` 与 CLI 诊断使用）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonHealth {
    pub name: String,
    pub version: String,
    pub schema_version: String,
    pub ready: bool,
    pub revision: u64,
    pub endpoint: String,
}

/// 守护进程运行状态摘要（供 `daemon.status` 使用）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonStatus {
    pub name: String,
    pub version: String,
    pub schema_version: String,
    pub revision: u64,
    pub uptime_ms: u64,
    pub active_track: FirmwareTrack,
    pub endpoint: String,
}

/// 守护进程内部维护的最新 OTA 刷机任务状态（供 `ota.status` 查询）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaSessionStatus {
    pub in_progress: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<OtaProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_report: Option<OtaReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<RpcErrorObject>,
}

/// 守护进程运行时与跨进程通信错误。
#[derive(Debug, Error)]
pub enum DaemonError {
    #[error("无效的 JSON-RPC 帧：{0}")]
    InvalidFrame(#[from] serde_json::Error),
    #[error("不支持的契约版本 `{actual}`，仅支持 `{expected}`")]
    UnsupportedSchemaVersion { expected: String, actual: String },
    #[error("非法帧类型 `{0}`，预期 `request` / `response` / `event`")]
    InvalidFrameKind(String),
    #[error("NDJSON 单行长度超出上限 {max_bytes} 字节")]
    LineTooLarge { max_bytes: usize },
    #[error("守护进程端点 `{endpoint}` 已被另一个运行中的实例占用")]
    EndpointInUse { endpoint: String },
    #[error("跨进程 I/O 错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("守护进程已关闭连接")]
    ConnectionClosed,
    #[error("守护进程返回 RPC 错误（{code:?}）：{message}")]
    Rpc {
        code: RpcErrorCode,
        message: String,
        recoverable: bool,
        details: Option<Value>,
    },
}

impl From<RpcErrorObject> for DaemonError {
    fn from(err: RpcErrorObject) -> Self {
        Self::Rpc {
            code: err.code,
            message: err.message,
            recoverable: err.recoverable,
            details: err.details,
        }
    }
}

pub(crate) fn current_unix_ms() -> u64 {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
